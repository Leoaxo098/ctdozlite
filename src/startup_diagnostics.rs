//! Startup diagnostics and user-facing recovery guidance for GUI launch failures.

const OPENGL_ERROR_PATTERNS: &[&str] = &[
    "opengl 2.0",
    "egui_glow",
    "opengl",
    "wgl",
    "pixel format",
    "failed to create gl",
];

/// Returns `true` when `raw` matches a known OpenGL/WGL initialization failure.
pub fn is_opengl_startup_error(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    OPENGL_ERROR_PATTERNS.iter().any(|pat| lower.contains(pat))
}

/// Formats a GUI startup failure into a Vietnamese user-facing diagnostic message.
pub fn format_gui_startup_error(raw: &str) -> String {
    if is_opengl_startup_error(raw) {
        format!(
            "Không thể khởi chạy giao diện đồ họa (GUI) do thiếu hỗ trợ OpenGL 2.0+.\n\n\
            Chi tiết lỗi:\n{raw}\n\n\
            Cách khắc phục:\n\
            1. Cập nhật driver card đồ họa (Intel / NVIDIA / AMD) hỗ trợ OpenGL 2.0+ \
            (lỗi này thường xảy ra khi Windows 10 đang dùng Microsoft Basic Display Adapter, chạy trên máy ảo hoặc qua Remote Desktop).\n\
            2. Nếu chạy bản portable trên máy không có GPU/driver OpenGL 2.0+, tải opengl32.dll (Mesa3D software renderer, bản x64) và đặt cùng thư mục với ctdozlite.exe.\n\
            3. Hoặc khởi chạy bằng giao diện dòng lệnh: ctdozlite --tui"
        )
    } else {
        format!("Không thể khởi chạy GUI: {raw}")
    }
}

/// Maps common Win32 structured exception codes to symbolic names for crash logs.
pub fn describe_win32_exception_code(code: u32) -> &'static str {
    match code {
        0xC000_00FD => "STATUS_STACK_OVERFLOW",
        0xC000_0005 => "STATUS_ACCESS_VIOLATION",
        0xC000_0409 => "STATUS_STACK_BUFFER_OVERRUN",
        0xC000_0374 => "STATUS_HEAP_CORRUPTION",
        0xC000_001D => "STATUS_ILLEGAL_INSTRUCTION",
        _ => "WIN32_EXCEPTION",
    }
}

/// Formats a Win32 unhandled exception line for `crash.log`.
pub fn format_win32_exception_line(ts: u64, code: u32, address: usize) -> String {
    let name = describe_win32_exception_code(code);
    format!("[{ts}] WIN32_EXCEPTION: code=0x{code:08X} ({name}) addr=0x{address:016X}")
}
