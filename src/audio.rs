//! Audio I/O for VoIP calls.
//!
//! Phase 1 (this file): device enumeration + mic->speaker pass-through on a
//! dedicated thread (Send-safe handle).
//! Phase 2 (planned): Opus encode/decode + RTP packetization over the call's UDP socket.
//! Phase 3 (planned): jitter buffer, echo cancellation, mixing, device selection.

use anyhow::Result;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::collections::VecDeque;
use std::io::Read;
use std::sync::{
    atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::thread::{self, JoinHandle};

/// Send-safe handle to a running audio session. Dropping it stops the thread.
pub struct AudioHandle {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl AudioHandle {
    /// Start mic->speaker pass-through on a dedicated thread.
    pub fn start() -> Result<Self> {
        let stop = Arc::new(AtomicBool::new(false));
        let stop_thread = stop.clone();
        let thread = thread::spawn(move || {
            if let Err(e) = run_pass_through(stop_thread.clone()) {
                eprintln!("audio thread error: {e}");
            }
        });
        Ok(Self {
            stop,
            thread: Some(thread),
        })
    }
}

impl Drop for AudioHandle {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}
/// Kết quả một lần thu tin nhắn thoại: file audio đã encode + thời lượng (giây).
/// `dir` (khi có) là thư mục tạm owner-only chứa `path`; caller nên gọi
/// [`VoiceRecord::cleanup`] sau khi upload xong (cả khi gửi thất bại).
pub struct VoiceRecord {
    /// Đường dẫn file audio tạm trong thư mục riêng (xem [`voice_temp_dir`]).
    pub path: std::path::PathBuf,
    /// MIME để upload (`audio/aac` cho AAC, `audio/mpeg` cho MP3 fallback).
    pub mime: String,
    /// Thời lượng thu, làm tròn lên giây.
    pub duration_secs: u64,
    /// Số mẫu PCM 16 kHz đã thu (để test/unit tính duration).
    pub samples: u64,
    /// Thư mục tạm owner-only chứa `path` (xoá cùng file khi cleanup).
    pub dir: Option<std::path::PathBuf>,
}

impl VoiceRecord {
    /// Xoá file audio tạm và thư mục chứa nó (nếu còn). Không bao giờ panic.
    pub fn cleanup(&self) {
        let _ = std::fs::remove_file(&self.path);
        if let Some(d) = self.dir.as_ref() {
            let _ = std::fs::remove_dir(d);
        }
    }
}

/// Tạo thư mục tạm owner-only `ctdozlite-voice-<pid>-<tag>[-n]/` dưới `temp_dir()`.
///
/// `create_dir` là atomic (fail nếu đã tồn tại) nên chống TOCTOU; từ chối
/// symlink gài sẵn; trên Unix đặt mode `0o700` ngay sau khi tạo để umask
/// thoáng cũng không làm lộ file voice trong `/tmp` chia sẻ.
pub(crate) fn voice_temp_dir(tag: i64) -> Result<std::path::PathBuf> {
    let base = std::env::temp_dir();
    for attempt in 0..17u32 {
        let suffix = if attempt == 0 {
            format!("{tag}")
        } else {
            format!("{tag}-{attempt}")
        };
        let dir = base.join(format!(
            "ctdozlite-voice-{}-{suffix}",
            std::process::id()
        ));
        // Từ chối symlink có sẵn (kẻ khác gài sẵn link trỏ ra ngoài).
        if let Ok(meta) = std::fs::symlink_metadata(&dir) {
            if meta.file_type().is_symlink() {
                anyhow::bail!("Thư mục tạm voice không an toàn (symlink)");
            }
            continue; // tên đã có thật → thử suffix khác
        }
        match std::fs::create_dir(&dir) {
            Ok(()) => {
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    let _ = std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700));
                }
                // Kiểm tra lại sau khi tạo: phải là dir thật, không symlink.
                let meta = std::fs::symlink_metadata(&dir)
                    .map_err(|e| anyhow::anyhow!("Không stat được thư mục tạm voice ({e})"))?;
                if !meta.is_dir() || meta.file_type().is_symlink() {
                    let _ = std::fs::remove_dir(&dir);
                    anyhow::bail!("Thư mục tạm voice không an toàn");
                }
                return Ok(dir);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => anyhow::bail!("Không tạo được thư mục tạm voice ({e})"),
        }
    }
    anyhow::bail!("Không tạo được thư mục tạm voice (trùng tên)")
}

/// Thu mic thành file MP3 (Zalo voice: `voicemp3`/`sendmp3` nhận `audio/mpeg`).
///
/// Luồng thu tái dùng pattern `media.rs`: cpal default input → downmix mono →
/// resample về 16 kHz → cập nhật `MIC_LEVEL_PERMILLE` cho meter. Encode MP3 bằng
/// `rusty_mp3` (pure-Rust, không thêm C-FFI); không dùng `ffmpeg` ngoài để khỏi
/// phụ thuộc máy user.
/// Đích resample của voice: mọi mic đều về mono 16 kHz trước khi encode.
const VOICE_TARGET_RATE: u32 = 16_000;
/// Giữ tối đa 10 phút thu (16 kHz mono).
const VOICE_MAX_SAMPLES: usize = 16000 * 600;

/// Resampler tuyến tính có nhớ phase, dùng chung cho callback mic (gọi nhiều
/// lần, mỗi lần một buffer) và cho test thuần.
struct RecResampler {
    /// Số frame input cho mỗi mẫu 16 kHz (`in_rate/16000`; < 1 khi upsample).
    ratio: f64,
    /// Frame mono input chưa tiêu thụ (đuôi carried qua callbacks).
    buf: Vec<f32>,
    /// Vị trí nguồn kế tiếp (tính theo `buf`), giữ phần lẻ qua callbacks.
    src: f64,
}

impl RecResampler {
    fn new(in_rate: u32) -> Self {
        Self {
            ratio: in_rate.max(1) as f64 / VOICE_TARGET_RATE as f64,
            buf: Vec::new(),
            src: 0.0,
        }
    }

    /// Đẩy thêm frame mono input, trả các mẫu 16 kHz hoàn chỉnh.
    fn push_frames(&mut self, frames: &[f32]) -> Vec<f32> {
        self.buf.extend_from_slice(frames);
        let len = self.buf.len();
        let mut out = Vec::with_capacity((frames.len() as f64 / self.ratio).ceil() as usize + 1);
        while self.src + 1.0 < len as f64 {
            let i0 = self.src as usize;
            let frac = (self.src - i0 as f64) as f32;
            let a = self.buf[i0];
            out.push(a + (self.buf[i0 + 1] - a) * frac);
            self.src += self.ratio;
        }
        let consumed = (self.src as usize).min(self.buf.len());
        self.buf.drain(..consumed);
        self.src -= consumed as f64;
        out
    }

    /// Xả đuôi còn lại khi dừng thu (không mất mẫu cuối).
    fn flush(&mut self) -> Vec<f32> {
        let mut out = Vec::new();
        let len = self.buf.len();
        while self.src < len as f64 {
            out.push(self.buf[(self.src as usize).min(len.saturating_sub(1))]);
            self.src += self.ratio;
        }
        self.buf.clear();
        self.src = 0.0;
        out
    }
}

/// Hàm thuần để test: mono `input` ở `in_rate` → mono 16 kHz.

/// State chia sẻ giữa `VoiceRecorder` và callback mic (`'static`).
#[derive(Clone)]
struct RecIngest {
    pcm: Arc<Mutex<Vec<f32>>>,
    resamp: Arc<Mutex<RecResampler>>,
    stop: Arc<AtomicBool>,
    last_peak: Arc<Mutex<f32>>,
    levels: Arc<Mutex<VecDeque<f32>>>,
}

const REC_LEVEL_HISTORY_LEN: usize = 32;

/// Downmix interleaved `data` (mỗi frame `channels` mẫu) về mono, resample về
/// 16 kHz, append vào `pcm`, cập nhật meter. `sample` convert 1 mẫu về f32.
fn ingest_interleaved<S: Copy>(
    st: &RecIngest,
    data: &[S],
    channels: usize,
    sample: fn(S) -> f32,
) {
    if st.stop.load(Ordering::Relaxed) {
        return;
    }
    let ch = channels.max(1);
    let total_frames = data.len() / ch;
    if total_frames == 0 {
        return;
    }
    // Downmix về mono trước để resampler chỉ làm việc trên 1 kênh.
    let mut mono = Vec::with_capacity(total_frames);
    for f in 0..total_frames {
        let mut sum = 0.0f32;
        for c in 0..ch {
            sum += sample(data[f * ch + c]);
        }
        mono.push(sum / ch as f32);
    }
    let mut peak = 0.0f32;
    if let (Ok(mut resamp), Ok(mut pcm)) = (st.resamp.lock(), st.pcm.lock()) {
        for v in resamp.push_frames(&mono) {
            let a = v.abs();
            if a > peak {
                peak = a;
            }
            pcm.push(v);
        }
        if pcm.len() > VOICE_MAX_SAMPLES {
            let drop_n = pcm.len() - VOICE_MAX_SAMPLES;
            pcm.drain(..drop_n);
        }
    }
    crate::media::set_mic_level_from_peak(peak);
    if let Ok(mut lv) = st.levels.lock() {
        let bar = (peak * 4.5).clamp(0.06, 1.0);
        if lv.len() >= REC_LEVEL_HISTORY_LEN {
            lv.pop_front();
        }
        lv.push_back(bar);
    }
    if let Ok(mut g) = st.last_peak.lock() {
        *g = peak;
    }
}

/// Xóa meter của recorder, nhưng không đè level của call đang active: chỉ xóa
/// khi mức hiện tại đúng là mức recorder đã đặt (so sánh sau lượng tử hóa
/// permille — call active ghi giá trị khác sẽ không khớp nên được giữ nguyên).
fn clear_recorder_meter(last_peak: &Arc<Mutex<f32>>) {
    let ours = last_peak
        .lock()
        .map(|g| (g.clamp(0.0, 1.0) * 1000.0) as u32)
        .unwrap_or(u32::MAX);
    if crate::media::mic_level_permille() == ours {
        crate::media::set_mic_level_from_peak(0.0);
    }
}
pub struct VoiceRecorder {
    stop: Arc<AtomicBool>,
    // Giữ `Stream` trực tiếp: cpal::Stream không Send nên không spawn thread giữ
    // được — callback mic sống chừng nào struct còn sống (GUI giữ tới lúc gửi/huỷ).
    _stream: Option<cpal::Stream>,
    pcm: Arc<Mutex<Vec<f32>>>,
    resamp: Arc<Mutex<RecResampler>>,
    last_peak: Arc<Mutex<f32>>,
    levels: Arc<Mutex<VecDeque<f32>>>,
    error: Arc<Mutex<Option<String>>>,
    started_at: std::time::Instant,
}

impl Drop for VoiceRecorder {
    /// Mọi đường dừng (cancel / stop_and_encode Ok+Err / rớt giữa chừng) đều
    /// tắt callback và xóa meter của recorder (không đè call đang active).
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        clear_recorder_meter(&self.last_peak);
    }
}

impl VoiceRecorder {
    /// Mở mic mặc định và bắt đầu thu. Lỗi (không mic / không quyền macOS /
    /// thiết bị bận) trả `Err` message thân thiện để GUI toast — không panic.
    pub fn start() -> Result<Self> {
        use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
        let host = cpal::default_host();
        let input_dev = host.default_input_device().ok_or_else(|| {
            anyhow::anyhow!("Không tìm thấy micro trên máy. Hãy cắm micro rồi thử lại.")
        })?;
        let in_cfg = input_dev
            .default_input_config()
            .map_err(|e| mic_friendly_error("Không mở được micro", &e.to_string()))?;
        let in_rate = in_cfg.sample_rate().0.max(1);
        let in_channels = (in_cfg.channels() as usize).max(1);
        let sample_format = in_cfg.sample_format();
        let in_cfg_std: cpal::StreamConfig = in_cfg.into();
        let pcm: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(16000 * 8)));
        let resamp: Arc<Mutex<RecResampler>> =
            Arc::new(Mutex::new(RecResampler::new(in_rate)));
        let last_peak: Arc<Mutex<f32>> = Arc::new(Mutex::new(0.0));
        let levels: Arc<Mutex<VecDeque<f32>>> =
            Arc::new(Mutex::new(VecDeque::with_capacity(REC_LEVEL_HISTORY_LEN)));
        let stop = Arc::new(AtomicBool::new(false));
        let st = RecIngest {
            pcm: pcm.clone(),
            resamp: resamp.clone(),
            stop: stop.clone(),
            last_peak: last_peak.clone(),
            levels: levels.clone(),
        };
        let error = Arc::new(Mutex::new(None::<String>));
        // Mỗi nhánh match cần err-callback riêng (closure không Copy).
        let mk_err = |err_cb: Arc<Mutex<Option<String>>>| {
            move |e: cpal::StreamError| {
                if let Ok(mut g) = err_cb.lock() {
                    if g.is_none() {
                        *g = Some(
                            mic_friendly_error("Lỗi micro khi đang thu", &e.to_string()).to_string(),
                        );
                    }
                }
            }
        };
        // Build theo đúng sample format thiết bị quảng cáo (mic chỉ nhận
        // integer sẽ fail nếu ép f32), convert về f32 rồi xử lý chung.
        let stream = match sample_format {
            cpal::SampleFormat::F32 => {
                let st = st.clone();
                input_dev.build_input_stream(
                    &in_cfg_std,
                    move |data: &[f32], _| ingest_interleaved(&st, data, in_channels, |v| v),
                    mk_err(error.clone()),
                    None,
                )
            }
            cpal::SampleFormat::I16 => {
                let st = st.clone();
                input_dev.build_input_stream(
                    &in_cfg_std,
                    move |data: &[i16], _| {
                        ingest_interleaved(&st, data, in_channels, |v| v as f32 / 32768.0)
                    },
                    mk_err(error.clone()),
                    None,
                )
            }
            cpal::SampleFormat::U16 => {
                let st = st.clone();
                input_dev.build_input_stream(
                    &in_cfg_std,
                    move |data: &[u16], _| {
                        ingest_interleaved(&st, data, in_channels, |v| {
                            (v as f32 - 32768.0) / 32768.0
                        })
                    },
                    mk_err(error.clone()),
                    None,
                )
            }
            fmt => {
                return Err(mic_friendly_error(
                    "Không mở được micro để thu",
                    &format!("định dạng mẫu không hỗ trợ ({fmt:?})"),
                ));
            }
        }
        .map_err(|e| mic_friendly_error("Không mở được micro để thu", &e.to_string()))?;
        stream.play().map_err(|e| {
            anyhow::anyhow!("Không bắt đầu thu được ({e}). Kiểm tra quyền Micro trong System Settings → Privacy & Security → Microphone.")
        })?;
        Ok(Self {
            stop,
            _stream: Some(stream),
            pcm,
            resamp,
            last_peak,
            levels,
            error,
            started_at: std::time::Instant::now(),
        })
    }

    /// Snapshot recent normalized mic amplitude levels (`0.06..=1.0`) for live waveform display.
    pub fn recent_levels(&self) -> Vec<f32> {
        self.levels
            .lock()
            .map(|lv| lv.iter().copied().collect())
            .unwrap_or_default()
    }

    /// Số mẫu 16 kHz đã thu (để render timer).
    pub fn samples(&self) -> u64 {
        self.pcm.lock().map(|b| b.len() as u64).unwrap_or(0)
    }

    /// Thời gian đã thu (để render timer).
    pub fn elapsed(&self) -> std::time::Duration {
        self.started_at.elapsed()
    }

    /// Lỗi bất đồng bộ từ mic callback (nếu có).
    pub fn take_error(&self) -> Option<String> {
        self.error.lock().ok().and_then(|mut g| g.take())
    }

    /// Hủy thu, bỏ dữ liệu (nút X). `Drop` xóa meter của recorder.
    pub fn cancel(mut self) {
        self.stop.store(true, Ordering::Relaxed);
        drop(self._stream.take());
    }

    /// Stop capture immediately without blocking the UI thread and return raw 16 kHz mono PCM
    /// alongside the rounded duration in seconds for off-thread encoding.
    pub fn stop_for_encoding(mut self) -> Result<(Vec<f32>, u64)> {
        self.stop.store(true, Ordering::Relaxed);
        drop(self._stream.take());
        if let (Ok(mut resamp), Ok(mut pcm)) = (self.resamp.lock(), self.pcm.lock()) {
            pcm.extend(resamp.flush());
        }
        let samples_vec = self
            .pcm
            .lock()
            .map(|mut b| std::mem::take(&mut *b))
            .unwrap_or_default();
        if samples_vec.is_empty() {
            anyhow::bail!("Chưa thu được âm thanh nào — hãy giữ micro và nói to hơn.");
        }
        let duration_secs = (samples_vec.len() as u64).div_ceil(16000).max(1);
        Ok((samples_vec, duration_secs))
    }

    /// Dừng thu, encode PCM → AAC (ffmpeg) hoặc MP3 fallback, ghi vào thư
    /// mục tạm owner-only. Trả `Err` thân thiện khi chưa thu được mẫu nào.
    /// Caller (worker) MUST gọi [`VoiceRecord::cleanup`] sau upload, cả khi lỗi.
    /// `Drop` xóa meter của recorder trên mọi đường về (Ok lẫn Err).
    pub fn stop_and_encode(self) -> Result<VoiceRecord> {
        let (samples_vec, _) = self.stop_for_encoding()?;
        encode_pcm_to_voice_record(samples_vec)
    }
}

/// Encode captured 16 kHz mono PCM into an owner-only temporary voice file (AAC preferred, MP3 fallback).
pub fn encode_pcm_to_voice_record(samples_vec: Vec<f32>) -> Result<VoiceRecord> {
    if samples_vec.is_empty() {
        anyhow::bail!("Chưa thu được âm thanh nào — hãy giữ micro và nói to hơn.");
    }
    let duration_secs = (samples_vec.len() as u64).div_ceil(16000).max(1);
    let tag = crate::login::unix_now();
    let samples_n = samples_vec.len() as u64;
    if let Ok((path, dir)) = encode_mono_aac_16k(&samples_vec, tag) {
        return Ok(VoiceRecord {
            path,
            mime: "audio/aac".into(),
            duration_secs,
            samples: samples_n,
            dir: Some(dir),
        });
    }
    let dir = voice_temp_dir(tag)?;
    let mp3_bytes = encode_mono_mp3_16k(&samples_vec).inspect_err(|_| {
        let _ = std::fs::remove_dir(&dir);
    })?;
    let path = dir.join(format!("ctdozlite_voice_{tag}.mp3"));
    if let Err(e) = std::fs::write(&path, &mp3_bytes) {
        let _ = std::fs::remove_dir(&dir);
        anyhow::bail!("Không ghi được file thoại tạm ({e})");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(VoiceRecord {
        path,
        mime: "audio/mpeg".into(),
        duration_secs,
        samples: samples_n,
        dir: Some(dir),
    })
}

/// Message lỗi mic thân thiện, đặc biệt khi macOS từ chối quyền (không crash).
fn mic_friendly_error(ctx: &str, raw: &str) -> anyhow::Error {
    if raw.contains("Permission") || raw.contains("permission") || raw.contains("NotAllowed") {
        anyhow::anyhow!(
            "{ctx}: Zalo Lite chưa được cấp quyền Micro. Mở System Settings → Privacy & Security → Microphone và bật cho ứng dụng, rồi thử lại."
        )
    } else {
        anyhow::anyhow!("{ctx} ({raw}). Kiểm tra micro có bị app khác giữ không.")
    }
}

/// Encode PCM mono 16 kHz float `[-1, 1]` → MP3 bytes (pure-Rust `rusty_mp3`,
/// CBR 64 kbps mono — đủ cho voice, file nhẹ).
pub fn encode_mono_mp3_16k(pcm_mono_16k: &[f32]) -> Result<Vec<u8>> {
    if pcm_mono_16k.is_empty() {
        anyhow::bail!("Không có mẫu âm thanh để encode");
    }
    let mut enc = rusty_mp3::Mp3Encoder::new(rusty_mp3::Mp3EncoderConfig {
        bitrate_kbps: 64,
        vbr_quality: None,
    });
    enc.push_pcm_f32(pcm_mono_16k, 1, 16000)
        .map_err(|e| anyhow::anyhow!("encode MP3 thất bại ({e:?})"))?;
    enc.finish();
    let mut out = Vec::new();
    loop {
        match enc.next_packet() {
            Ok(pkt) => out.extend_from_slice(&pkt),
            Err(rusty_mp3::Error::Eof) => break,
            Err(rusty_mp3::Error::Again) => {
                anyhow::bail!("encode MP3 thất bại (Again sau finish)")
            }
            Err(e) => anyhow::bail!("encode MP3 thất bại ({e:?})"),
        }
    }
    if out.is_empty() {
        anyhow::bail!("encode MP3 cho ra 0 byte");
    }
    Ok(out)
}

fn hide_console_window(cmd: &mut std::process::Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    #[cfg(not(windows))]
    let _ = cmd;
}

/// Encode PCM mono 16 kHz float → file AAC (.aac ADTS) qua ffmpeg (stdin raw f32le).
/// Trả `(file, dir)`: file nằm trong thư mục tạm owner-only mới tạo.
/// Err khi không có ffmpeg hoặc ffmpeg fail → caller fallback MP3.
/// Luôn dọn dir khi fail (không để lại file mồ côi trong `/tmp` chia sẻ).
pub fn encode_mono_aac_16k(
    pcm_mono_16k: &[f32],
    tag: i64,
) -> Result<(std::path::PathBuf, std::path::PathBuf)> {
    use std::io::Write;
    if pcm_mono_16k.is_empty() {
        anyhow::bail!("Không có mẫu âm thanh để encode");
    }
    let dir = voice_temp_dir(tag)?;
    let path = dir.join(format!("ctdozlite_voice_{tag}.aac"));
    let mut cmd = std::process::Command::new("ffmpeg");
    hide_console_window(&mut cmd);
    let spawn_r = cmd
        .args([
            "-y", "-loglevel", "error",
            "-f", "f32le", "-ar", "16000", "-ac", "1", "-i", "pipe:0",
            "-c:a", "aac", "-b:a", "64k", "-f", "adts",
            path.to_string_lossy().as_ref(),
        ])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn();
    let mut child = match spawn_r {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_dir(&dir);
            anyhow::bail!("Không chạy được ffmpeg ({e})");
        }
    };
    let mut pcm_bytes = Vec::with_capacity(pcm_mono_16k.len() * 4);
    for s in pcm_mono_16k {
        pcm_bytes.extend_from_slice(&s.to_le_bytes());
    }
    let write_r = child
        .stdin
        .take()
        .ok_or_else(|| anyhow::anyhow!("Không mở được stdin của ffmpeg"))
        .and_then(|mut stdin| {
            stdin
                .write_all(&pcm_bytes)
                .map_err(|e| anyhow::anyhow!("Ghi PCM vào ffmpeg thất bại ({e})"))
        });
    if let Err(e) = write_r {
        let _ = child.wait();
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
        return Err(e);
    }
    let status = child.wait().map_err(|e| anyhow::anyhow!("ffmpeg lỗi ({e})"))?;
    if !status.success() || path.metadata().map(|m| m.len()).unwrap_or(0) == 0 {
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
        anyhow::bail!("ffmpeg encode AAC thất bại");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok((path, dir))
}

fn run_pass_through(stop: Arc<AtomicBool>) -> Result<()> {
    let host = cpal::default_host();
    let input_dev = host
        .default_input_device()
        .ok_or_else(|| anyhow::anyhow!("no default input device"))?;
    let output_dev = host
        .default_output_device()
        .ok_or_else(|| anyhow::anyhow!("no default output device"))?;

    let in_cfg = input_dev.default_input_config()?;
    let out_cfg = output_dev.default_output_config()?;

    let channels = in_cfg.channels() as usize;

    let ring: Arc<Mutex<Vec<f32>>> = Arc::new(Mutex::new(Vec::with_capacity(48000)));
    let ring_in = ring.clone();
    let ring_out = ring.clone();

    let input_stream = input_dev.build_input_stream(
        &in_cfg.into(),
        move |data: &[f32], _| {
            if let Ok(mut buf) = ring_in.lock() {
                buf.extend_from_slice(data);
                if buf.len() > 48000 * channels {
                    let drop = buf.len() - 48000 * channels;
                    buf.drain(0..drop);
                }
            }
        },
        |e| eprintln!("input stream error: {e}"),
        None,
    )?;
    input_stream.play()?;

    let output_stream = output_dev.build_output_stream(
        &out_cfg.into(),
        move |data: &mut [f32], _| {
            if let Ok(mut buf) = ring_out.lock() {
                let n = data.len().min(buf.len());
                for (i, slot) in data.iter_mut().enumerate() {
                    *slot = if i < n { buf[i] } else { 0.0 };
                }
                if n > 0 {
                    buf.drain(0..n);
                }
            } else {
                for s in data.iter_mut() {
                    *s = 0.0;
                }
            }
        },
        |e| eprintln!("output stream error: {e}"),
        None,
    )?;
    output_stream.play()?;

    while !stop.load(Ordering::Relaxed) {
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    drop(input_stream);
    drop(output_stream);
    Ok(())
}

/// List available input (microphone) device names.
pub fn list_input_devices() -> Result<Vec<String>> {
    let host = cpal::default_host();
    let mut out = Vec::new();
    for d in host.input_devices()? {
        if let Ok(name) = d.name() {
            out.push(name);
        }
    }
    Ok(out)
}

/// List available output (speaker) device names.
pub fn list_output_devices() -> Result<Vec<String>> {
    let host = cpal::default_host();
    let mut out = Vec::new();
    for d in host.output_devices()? {
        if let Ok(name) = d.name() {
            out.push(name);
        }
    }
    Ok(out)
}

/// Open the default mic and speaker and run pass-through for `seconds` (smoke test).
pub fn run_loopback(seconds: u64) -> Result<()> {
    let session = AudioHandle::start()?;
    std::thread::sleep(std::time::Duration::from_secs(seconds));
    drop(session);
    Ok(())
}

const MAX_DECODED_VOICE_BYTES: u64 = 64 * 1024 * 1024;

/// Decode an audio attachment (`aac`/`m4a`/`mp3`/`amr`/`opus`/`ogg`) into mono `f32` PCM
/// at `target_rate` using `ffmpeg`.
pub fn decode_audio_file_to_pcm(path: &std::path::Path, target_rate: u32) -> Result<Vec<f32>> {
    let rate_str = target_rate.max(8000).to_string();
    let mut cmd = std::process::Command::new("ffmpeg");
    hide_console_window(&mut cmd);
    let mut child = cmd
        .args([
            "-v",
            "error",
            "-i",
            path.to_string_lossy().as_ref(),
            "-f",
            "f32le",
            "-ac",
            "1",
            "-ar",
            &rate_str,
            "pipe:1",
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map_err(|e| anyhow::anyhow!("Không chạy được ffmpeg để giải mã thoại ({e})"))?;

    let mut raw = Vec::new();
    if let Some(stdout) = child.stdout.take() {
        stdout
            .take(MAX_DECODED_VOICE_BYTES + 1)
            .read_to_end(&mut raw)?;
    }
    let status = child.wait()?;
    if raw.len() as u64 > MAX_DECODED_VOICE_BYTES {
        anyhow::bail!("Tệp tin nhắn thoại vượt quá giới hạn giải mã");
    }
    if !status.success() || raw.len() < 4 {
        anyhow::bail!("Giải mã tệp thoại thất bại");
    }
    let mut samples = Vec::with_capacity(raw.len() / 4);
    for &chunk in raw.as_chunks::<4>().0 {
        samples.push(f32::from_le_bytes(chunk));
    }
    Ok(samples)
}

#[derive(Clone)]
struct PlaybackAtomics {
    cursor_x256: Arc<AtomicU64>,
    speed_x100: Arc<AtomicU32>,
    paused: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
}

fn write_playback_samples<S: Copy>(
    out: &mut [S],
    channels: usize,
    samples: &[f32],
    state: &PlaybackAtomics,
    from_f32: fn(f32) -> S,
    zero: S,
) {
    if state.stopped.load(Ordering::Relaxed)
        || state.paused.load(Ordering::Relaxed)
        || state.finished.load(Ordering::Relaxed)
    {
        out.fill(zero);
        return;
    }
    let ch = channels.max(1);
    let speed = state.speed_x100.load(Ordering::Relaxed).clamp(50, 400) as u64;
    let step_x256 = (speed * 256) / 100;
    let mut pos_x256 = state.cursor_x256.load(Ordering::Relaxed);
    for frame in out.chunks_mut(ch) {
        let idx = (pos_x256 >> 8) as usize;
        if idx >= samples.len() {
            state.finished.store(true, Ordering::Relaxed);
            frame.fill(zero);
            continue;
        }
        let frac = (pos_x256 & 0xFF) as f32 / 256.0;
        let s0 = samples[idx];
        let s1 = samples.get(idx + 1).copied().unwrap_or(s0);
        let val = s0 + (s1 - s0) * frac;
        let encoded = from_f32(val.clamp(-1.0, 1.0));
        frame.fill(encoded);
        pos_x256 = pos_x256.saturating_add(step_x256);
    }
    state.cursor_x256.store(pos_x256, Ordering::Relaxed);
}

/// Send-safe handle for in-app voice playback with pause, seek, and speed control.
pub struct VoicePlaybackHandle {
    msg_id: String,
    sample_rate: u32,
    total_samples: usize,
    cursor_x256: Arc<AtomicU64>,
    paused: Arc<AtomicBool>,
    stopped: Arc<AtomicBool>,
    finished: Arc<AtomicBool>,
    speed_x100: Arc<AtomicU32>,
}

impl Drop for VoicePlaybackHandle {
    fn drop(&mut self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

impl VoicePlaybackHandle {
    /// Decode `path` and begin in-app playback on a dedicated audio thread.
    pub fn start_file(msg_id: String, path: &std::path::Path) -> Result<Self> {
        let host = cpal::default_host();
        let output_dev = host
            .default_output_device()
            .ok_or_else(|| anyhow::anyhow!("Không tìm thấy thiết bị phát âm thanh"))?;
        let out_cfg = output_dev.default_output_config()?;
        let out_rate = out_cfg.sample_rate().0.max(1);
        let out_channels = (out_cfg.channels() as usize).max(1);
        let sample_format = out_cfg.sample_format();
        let cfg_std: cpal::StreamConfig = out_cfg.into();

        let samples = Arc::new(decode_audio_file_to_pcm(path, out_rate)?);
        let total_samples = samples.len();
        let cursor_x256 = Arc::new(AtomicU64::new(0));
        let paused = Arc::new(AtomicBool::new(false));
        let stopped = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let speed_x100 = Arc::new(AtomicU32::new(100));

        let shared_state = PlaybackAtomics {
            cursor_x256: cursor_x256.clone(),
            speed_x100: speed_x100.clone(),
            paused: paused.clone(),
            stopped: stopped.clone(),
            finished: finished.clone(),
        };
        let loop_state = shared_state.clone();

        let (ready_tx, ready_rx) = std::sync::mpsc::sync_channel::<Result<()>>(1);
        thread::Builder::new()
            .name("voice-play".into())
            .spawn(move || {
                let build_res = match sample_format {
                    cpal::SampleFormat::F32 => {
                        let s = samples.clone();
                        let st = shared_state.clone();
                        output_dev.build_output_stream(
                            &cfg_std,
                            move |out: &mut [f32], _| {
                                write_playback_samples(
                                    out,
                                    out_channels,
                                    &s,
                                    &st,
                                    |v| v,
                                    0.0_f32,
                                );
                            },
                            |e| eprintln!("voice output stream error: {e}"),
                            None,
                        )
                    }
                    cpal::SampleFormat::I16 => {
                        let s = samples.clone();
                        let st = shared_state.clone();
                        output_dev.build_output_stream(
                            &cfg_std,
                            move |out: &mut [i16], _| {
                                write_playback_samples(
                                    out,
                                    out_channels,
                                    &s,
                                    &st,
                                    |v| (v * i16::MAX as f32) as i16,
                                    0_i16,
                                );
                            },
                            |e| eprintln!("voice output stream error: {e}"),
                            None,
                        )
                    }
                    cpal::SampleFormat::U16 => {
                        let s = samples.clone();
                        let st = shared_state.clone();
                        output_dev.build_output_stream(
                            &cfg_std,
                            move |out: &mut [u16], _| {
                                write_playback_samples(
                                    out,
                                    out_channels,
                                    &s,
                                    &st,
                                    |v| ((v * 0.5 + 0.5) * u16::MAX as f32) as u16,
                                    32768_u16,
                                );
                            },
                            |e| eprintln!("voice output stream error: {e}"),
                            None,
                        )
                    }
                    fmt => {
                        let _ = ready_tx.send(Err(anyhow::anyhow!(
                            "Định dạng âm thanh đầu ra không hỗ trợ ({fmt:?})"
                        )));
                        return;
                    }
                };
                let stream = match build_res {
                    Ok(st) => st,
                    Err(e) => {
                        let _ = ready_tx.send(Err(anyhow::anyhow!("{e}")));
                        return;
                    }
                };
                if let Err(e) = stream.play() {
                    let _ = ready_tx.send(Err(anyhow::anyhow!("{e}")));
                    return;
                }
                let _ = ready_tx.send(Ok(()));
                while !loop_state.stopped.load(Ordering::Relaxed)
                    && !loop_state.finished.load(Ordering::Relaxed)
                {
                    std::thread::sleep(std::time::Duration::from_millis(25));
                }
                drop(stream);
            })?;

        match ready_rx.recv() {
            Ok(Ok(())) => {}
            Ok(Err(e)) => return Err(e),
            Err(e) => anyhow::bail!("Luồng phát âm thanh dừng bất ngờ ({e})"),
        }

        Ok(Self {
            msg_id,
            sample_rate: out_rate,
            total_samples,
            cursor_x256,
            paused,
            stopped,
            finished,
            speed_x100,
        })
    }

    pub fn msg_id(&self) -> &str {
        &self.msg_id
    }

    pub fn is_paused(&self) -> bool {
        self.paused.load(Ordering::Relaxed)
    }

    pub fn toggle_pause(&self) {
        let now = self.paused.load(Ordering::Relaxed);
        self.paused.store(!now, Ordering::Relaxed);
    }

    pub fn is_finished(&self) -> bool {
        self.finished.load(Ordering::Relaxed)
    }

    pub fn progress(&self) -> f32 {
        let cur = (self.cursor_x256.load(Ordering::Relaxed) >> 8) as f32;
        (cur / self.total_samples.max(1) as f32).clamp(0.0, 1.0)
    }

    pub fn position_secs(&self) -> u64 {
        let cur = self.cursor_x256.load(Ordering::Relaxed) >> 8;
        cur / self.sample_rate.max(1) as u64
    }

    pub fn duration_secs(&self) -> u64 {
        (self.total_samples as u64)
            .div_ceil(self.sample_rate.max(1) as u64)
            .max(1)
    }

    pub fn seek_fraction(&self, frac: f32) {
        let target_idx = ((frac.clamp(0.0, 1.0) * self.total_samples as f32) as u64)
            .min(self.total_samples.saturating_sub(1) as u64);
        self.finished.store(false, Ordering::Relaxed);
        self.cursor_x256.store(target_idx << 8, Ordering::Relaxed);
    }

    pub fn speed_x100(&self) -> u32 {
        self.speed_x100.load(Ordering::Relaxed)
    }

    pub fn cycle_speed(&self) -> u32 {
        let next = match self.speed_x100.load(Ordering::Relaxed) {
            100 => 150,
            150 => 200,
            _ => 100,
        };
        self.speed_x100.store(next, Ordering::Relaxed);
        next
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }
}

/// Open an audio file with the OS default player as fallback when in-app decoding fails.
pub fn open_file_in_os_default(path: &std::path::Path) {
    #[cfg(target_os = "windows")]
    {
        #[link(name = "shell32")]
        extern "system" {
            fn ShellExecuteW(
                hwnd: *mut std::ffi::c_void,
                lp_operation: *const u16,
                lp_file: *const u16,
                lp_parameters: *const u16,
                lp_directory: *const u16,
                n_show_cmd: i32,
            ) -> isize;
        }
        let op: Vec<u16> = "open\0".encode_utf16().collect();
        let path_s = path.display().to_string();
        let mut file: Vec<u16> = path_s.encode_utf16().collect();
        file.push(0);
        unsafe {
            ShellExecuteW(
                std::ptr::null_mut(),
                op.as_ptr(),
                file.as_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                5,
            );
        }
    }
    #[cfg(target_os = "macos")]
    {
        let _ = std::process::Command::new("open").arg(path).spawn();
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        let _ = std::process::Command::new("xdg-open").arg(path).spawn();
    }
}
