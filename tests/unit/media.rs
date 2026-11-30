include!("media_support.rs");

#[cfg(test)]
use super::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn device_refresh_completion_allows_the_next_enumeration_to_start() {
        let enumeration = Mutex::new(());
        let pending = AtomicBool::new(false);
        let mut first = DeviceRefresh::try_start(&enumeration, &pending).unwrap();
        assert!(DeviceRefresh::try_start(&enumeration, &pending).is_none());
        assert!(pending.load(Ordering::Acquire));
        first.finish();
        assert!(!pending.load(Ordering::Acquire));
        let second = DeviceRefresh::try_start(&enumeration, &pending).unwrap();
        drop(first);
        assert!(pending.load(Ordering::Acquire));
        drop(second);
        assert!(!pending.load(Ordering::Acquire));
    }

    #[test]
    fn device_refresh_recovers_after_unwinding_with_the_lock() {
        let enumeration = Mutex::new(());
        let pending = AtomicBool::new(false);
        let result = std::panic::catch_unwind(|| {
            let _refresh = DeviceRefresh::try_start(&enumeration, &pending).unwrap();
            panic!("simulated driver panic");
        });
        assert!(result.is_err());
        assert!(!pending.load(Ordering::Acquire));
        assert!(enumeration.is_poisoned());
        assert!(DeviceRefresh::try_start(&enumeration, &pending).is_some());
        assert!(!enumeration.is_poisoned());
    }

    #[test]
    fn extra_stream_recovery_does_not_request_healthy_primary_keyframes() {
        let make_stream = |ssrc: u32, synced: bool, active: bool| {
            let queue = Arc::new(crate::video::decode_queue::DecodeQueue::default());
            queue.synced.store(synced, Ordering::Release);
            (
                ssrc,
                String::new(),
                crate::video::ingress::VideoIngress::default(),
                queue,
                active.then(std::time::Instant::now),
            )
        };
        let streams = vec![
            make_stream(11, false, true),
            make_stream(12, true, true),
            make_stream(13, false, false),
            make_stream(11, false, true),
        ];
        assert_eq!(video_pli_targets(10, 11, false, &streams), vec![11]);
        assert_eq!(video_pli_targets(10, 11, true, &streams), vec![10, 11]);
        assert_eq!(video_pli_targets(0, 11, true, &streams), vec![11]);
    }

    #[test]
    fn extra_stream_sequences_cannot_create_primary_video_loss() {
        let mut stats = RxStats::default();
        assert!(!record_primary_video_sequence(&mut stats, 10, 10, 1));
        assert!(!record_primary_video_sequence(&mut stats, 10, 11, 777));
        assert!(!record_primary_video_sequence(&mut stats, 10, 10, 2));
        assert!(record_primary_video_sequence(&mut stats, 10, 10, 4));
    }

    #[test]
    /// Verify the first valid unit after a discontinuity can seed decoder recovery.
    fn first_recovery_unit_survives_sequence_loss_and_timestamp_change() {
        for next_sequence in [2_u16, 3] {
            let mut ingress = crate::video::ingress::VideoIngress::default();
            let queue = crate::video::decode_queue::DecodeQueue::default();
            let packet = |sequence: u16, timestamp: u32| {
                let mut rtp = [0_u8; 12];
                rtp[2..4].copy_from_slice(&sequence.to_be_bytes());
                rtp[4..8].copy_from_slice(&timestamp.to_be_bytes());
                rtp
            };
            receive_video_packet(
                &mut ingress,
                &queue,
                &packet(1, 1),
                &[0x1c, 0x80, 0, 0, 1, 0x61],
            );
            receive_video_packet(
                &mut ingress,
                &queue,
                &packet(next_sequence, 2),
                &[0x1c, 0x80, 0, 0, 1, 0x65],
            );
            receive_video_packet(
                &mut ingress,
                &queue,
                &packet(next_sequence + 1, 2),
                &[0x1c, 0x40, 9],
            );
            assert_eq!(
                queue.pop(Duration::ZERO),
                (true, Some(vec![0, 0, 1, 0x65, 9]))
            );
        }
    }

    #[test]
    fn live_camera_uses_native_gop_instead_of_frozen_synthetic_counters() {
        assert!(!should_force_video_keyframe(
            true,
            false,
            16,
            H264_PSLICES.len(),
            false
        ));
        assert!(should_force_video_keyframe(
            false,
            false,
            16,
            H264_PSLICES.len(),
            false
        ));
        assert!(should_force_video_keyframe(true, true, 16, 0, false));
        assert!(should_force_video_keyframe(true, false, 16, 0, true));
    }

    #[test]
    fn failed_camera_rescan_retains_both_camera_snapshots_and_updates_microphones() {
        let original = crate::video::camera::CameraDevice {
            id: "nokhwa:index:0".into(),
            label: "Camera".into(),
        };
        let mut cameras = vec![original.clone()];
        let label = "Camera [nokhwa:index:0]".to_string();
        let mut cache = Some((vec!["Old microphone".into()], vec![label.clone()]));
        assert!(update_device_snapshots(
            &mut cameras,
            &mut cache,
            vec!["New microphone".into()],
            Err(anyhow::anyhow!("enumeration failed"))
        )
        .is_err());
        assert_eq!(cameras, vec![original]);
        assert_eq!(cache, Some((vec!["New microphone".into()], vec![label])));
    }

    #[test]
    /// Exercise native codec recovery through packetization, sequence wrap and fragment loss.
    fn native_codec_roundtrips_zalo_fragments_and_recovers_after_loss() {
        use crate::video::{
            codec::{VideoDecoder, VideoEncoder},
            decode_queue::DecodeQueue,
            ingress::VideoIngress,
        };
        let mut encoder = VideoEncoder::new().unwrap();
        let mut decoder = VideoDecoder::new().unwrap();
        let mut ingress = VideoIngress::default();
        let queue = DecodeQueue::default();
        let pixels: Vec<u8> = (0..320 * 240 * 3).map(|i| (i % 251) as u8).collect();
        let mut sequence = u16::MAX - 2;
        for frame in 0..3 {
            let au = encoder.encode_rgb(&pixels, 320, 240, frame != 1).unwrap();
            let packets = packetize_zalo_au(&au, 80);
            assert!(packets.len() > 2);
            for (index, (_, payload)) in packets.iter().enumerate() {
                sequence = sequence.wrapping_add(1);
                if frame == 1 && index == 1 {
                    continue;
                }
                let mut rtp = vec![0x80, 97, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
                if index + 1 == packets.len() {
                    rtp[1] |= 0x80;
                }
                rtp[2..4].copy_from_slice(&sequence.to_be_bytes());
                rtp[4..8].copy_from_slice(&(frame * 6000_u32).to_be_bytes());
                receive_video_packet(&mut ingress, &queue, &rtp, payload);
            }
            let (reset, assembled) = queue.pop(Duration::ZERO);
            if reset {
                decoder.reset().unwrap();
            }
            if frame == 1 {
                assert!(reset);
                assert!(assembled.is_none());
                assert!(!queue.synced.load(Ordering::Acquire));
            } else {
                let assembled = assembled.unwrap();
                assert_eq!(assembled, au);
                let image = decoder.decode(&assembled).unwrap().unwrap();
                assert_eq!((image.width, image.height), (320, 240));
                assert!(queue.finish_frame());
            }
        }
    }

    #[test]
    fn test_unwrap_zalo_relay_rtp_all_formats() {
        let mut sample_rtp = vec![
            0x80, 112, 0x00, 0x01, 0x00, 0x00, 0x01, 0x40, 0x12, 0x34, 0x56, 0x78,
        ];
        sample_rtp.extend_from_slice(&[0xAA, 0xBB, 0xCC, 0xDD]);

        // 1. Raw RTP (0x80)
        let r1 = unwrap_zalo_relay_rtp(&sample_rtp).expect("raw rtp");
        assert_eq!(
            extract_rtp_opus_payload(r1),
            Some(&[0xAA, 0xBB, 0xCC, 0xDD][..])
        );

        // 2. 1-byte relay header (0x04 incoming RTP)
        let mut p4 = vec![0x04];
        p4.extend_from_slice(&sample_rtp);
        let r2 = unwrap_zalo_relay_rtp(&p4).expect("0x04 relay rtp");
        assert_eq!(
            extract_rtp_opus_payload(r2),
            Some(&[0xAA, 0xBB, 0xCC, 0xDD][..])
        );

        // 3. 5-byte relay header (0x03 caller / 0x05 callee + 4-byte token LE)
        let mut p5 = vec![0x03, 0x78, 0x56, 0x34, 0x12];
        p5.extend_from_slice(&sample_rtp);
        let r3 = unwrap_zalo_relay_rtp(&p5).expect("0x03 relay rtp");
        assert_eq!(
            extract_rtp_opus_payload(r3),
            Some(&[0xAA, 0xBB, 0xCC, 0xDD][..])
        );

        // 4. 9-byte 0x7F relay header (cmd = 6)
        let mut p9 = vec![0x7F, 0x00, 0x00, 0x11, 0x22, 0x33, 0x44, 0x06, 0x00];
        p9.extend_from_slice(&sample_rtp);
        let r4 = unwrap_zalo_relay_rtp(&p9).expect("0x7F relay rtp");
        assert_eq!(
            extract_rtp_opus_payload(r4),
            Some(&[0xAA, 0xBB, 0xCC, 0xDD][..])
        );
    }

    #[test]
    fn fu_a_roundtrip_and_marker_layout() {
        let mut nal = vec![0x65u8];
        nal.extend((0..3000u32).map(|i| (i % 251) as u8));
        let parts = packetize_h264_nal(&nal, 1200);
        assert!(parts.len() >= 3);
        assert!(parts.iter().all(|p| p.len() <= 1200));
        assert_eq!(parts[0][0], (0x65 & 0xE0) | 28);
        assert_eq!(parts[0][1], 0x80 | 5);
        assert_eq!(parts.last().unwrap()[1], 0x40 | 5);
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(16);
        let mut buf = Vec::new();
        for p in &parts {
            depacketize_rfc6184_h264(p, &mut buf, &tx);
        }
        let out = rx.try_recv().expect("reassembled NAL");
        let mut expect = vec![0, 0, 0, 1];
        expect.extend_from_slice(&nal);
        assert_eq!(out, expect);
    }

    #[test]
    fn small_nal_is_single_packet() {
        let parts = packetize_h264_nal(H264_PPS, 1200);
        assert_eq!(parts, vec![H264_PPS.to_vec()]);
    }

    #[test]
    fn detects_pli_and_fir_in_compound_rtcp() {
        // RR (len=1) followed by PLI (fmt 1, len=2)
        let mut c = vec![0x80, 201, 0, 1, 0, 0, 0, 1];
        c.extend_from_slice(&[0x81, 206, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2]);
        assert!(rtcp_requests_keyframe(&c));
        let fir = [
            0x84, 206, 0, 4, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 2, 1, 0, 0, 0,
        ];
        assert!(rtcp_requests_keyframe(&fir));
        let rr = [0x80, 201, 0, 1, 0, 0, 0, 1];
        assert!(!rtcp_requests_keyframe(&rr));
        // NACK (RTPFB 205) must not trigger a keyframe
        let nack = [0x81, 205, 0, 3, 0, 0, 0, 1, 0, 0, 0, 2, 0, 5, 0, 0];
        assert!(!rtcp_requests_keyframe(&nack));
    }

    #[test]
    fn rtp_marker_bit_only_when_requested() {
        let a = build_rtp_packet(97, true, 1, 2, 3, &[9]);
        assert_eq!(a[1], 0x80 | 97);
        let b = build_rtp_packet(97, false, 1, 2, 3, &[9]);
        assert_eq!(b[1], 97);
        assert_eq!(b.len(), 13);
    }

    #[test]
    fn wire_pli_through_relay_header_forces_keyframe() {
        let pli = [0x81u8, 206, 0, 2, 0, 0, 0, 1, 0, 0, 0, 2];
        let mut w = vec![0x0D, 0x78, 0x56, 0x34, 0x12];
        w.extend_from_slice(&pli);
        assert!(wire_requests_keyframe(&w));
        let mut raw = Vec::new();
        raw.extend_from_slice(&pli);
        assert!(wire_requests_keyframe(&raw));
        // RTP video packet and ZRTP-like junk must not trigger
        let rtp = build_rtp_packet(97, true, 1, 2, 3, &[0x41, 0x9A]);
        assert!(!wire_requests_keyframe(&rtp));
        assert!(!wire_requests_keyframe(&[0x00, 0x0B, 1, 2, 3]));
    }

    #[test]
    fn rtcp_inbox_is_bounded_and_drains() {
        clear_rtcp_inbox();
        for i in 0..(RTCP_INBOX_MAX + 10) {
            push_rtcp_inbox(&[i as u8]);
        }
        let v = drain_rtcp_inbox();
        assert_eq!(v.len(), RTCP_INBOX_MAX);
        assert_eq!(v[0], vec![10u8]);
        assert!(drain_rtcp_inbox().is_empty());
    }

    fn au_of(len: usize) -> Vec<u8> {
        let mut au = annexb_au(&[H264_SPS, H264_PPS]);
        au.extend_from_slice(&[0, 0, 0, 1, 0x65]);
        au.extend((0..len as u32).map(|i| (i % 249) as u8 | 1));
        au
    }

    #[test]
    fn small_au_uses_pt97_for_p_and_pt98_for_idr() {
        let p_au = annexb_au(&[H264_PSLICE]);
        assert_eq!(
            packetize_zalo_au(&p_au, RTP_MAX_PAYLOAD),
            vec![(VIDEO_PT, p_au)]
        );
        let idr_au = annexb_au(&[H264_SPS, H264_PPS, H264_IDR]);
        assert_eq!(
            packetize_zalo_au(&idr_au, RTP_MAX_PAYLOAD),
            vec![(VIDEO_PT_FRAG, idr_au)]
        );
    }

    #[test]
    fn large_au_fragments_like_the_peer_and_roundtrips() {
        let au = au_of(2800);
        let parts = packetize_zalo_au(&au, RTP_MAX_PAYLOAD);
        assert!(parts.len() >= 3);
        // keyframe (has an IDR slice) -> PT 98 fragments, each within the payload limit
        assert!(parts
            .iter()
            .all(|(pt, p)| *pt == VIDEO_PT_FRAG && p.len() <= RTP_MAX_PAYLOAD));
        // header bytes exactly as captured: 1c 80 / 1c 00 / 1c 40
        assert_eq!(&parts[0].1[..2], &[0x1C, 0x80]);
        assert_eq!(&parts[1].1[..2], &[0x1C, 0x00]);
        assert_eq!(&parts.last().unwrap().1[..2], &[0x1C, 0x40]);
        // even split: fragment sizes differ by at most 1 except possibly the last (peer: 1083/1083, 1062x3)
        let sizes: Vec<usize> = parts.iter().map(|(_, p)| p.len()).collect();
        let (mx, mn) = (sizes.iter().max().unwrap(), sizes.iter().min().unwrap());
        assert!(mx - mn <= 2, "uneven split {sizes:?}");
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(16);
        let mut buf = Vec::new();
        for (_, p) in &parts {
            depacketize_h264(p, &mut buf, &tx);
        }
        assert_eq!(rx.try_recv().expect("reassembled AU"), au);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn peer_capture_shapes_are_decoded() {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(16);
        let mut buf = Vec::new();
        // PT 97 payload as captured: whole AU, Annex-B, NAL 0x21
        let whole = [0, 0, 0, 1, 0x21, 0xE1, 0x04, 0x06, 0x38];
        depacketize_h264(&whole, &mut buf, &tx);
        assert_eq!(rx.try_recv().unwrap(), whole.to_vec());
        // PT 98 fragments as captured: 1c 80 00 00 00 01 27 42 ..., 1c 00 ..., 1c 40 ...
        depacketize_h264(&[0x1C, 0x80, 0, 0, 0, 1, 0x27, 0x42, 0x00], &mut buf, &tx);
        depacketize_h264(&[0x1C, 0x00, 0x06, 0xF1], &mut buf, &tx);
        assert!(rx.try_recv().is_err());
        depacketize_h264(&[0x1C, 0x40, 0xDE, 0x3B], &mut buf, &tx);
        assert_eq!(
            rx.try_recv().unwrap(),
            vec![0, 0, 0, 1, 0x27, 0x42, 0x00, 0x06, 0xF1, 0xDE, 0x3B]
        );
    }

    #[test]
    fn lost_first_fragment_drops_the_access_unit() {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(16);
        let mut buf = Vec::new();
        depacketize_h264(&[0x1C, 0x00, 1, 2], &mut buf, &tx);
        depacketize_h264(&[0x1C, 0x40, 3, 4], &mut buf, &tx);
        assert!(rx.try_recv().is_err());
        // a new access unit still works afterwards
        depacketize_h264(&[0x1C, 0xC0, 0, 0, 0, 1, 0x41], &mut buf, &tx);
        assert_eq!(rx.try_recv().unwrap(), vec![0, 0, 0, 1, 0x41]);
    }

    #[test]
    fn rfc6184_still_accepted_on_receive() {
        let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<u8>>(16);
        let mut buf = Vec::new();
        depacketize_h264(&[0x41, 0x9A, 0x24], &mut buf, &tx);
        assert_eq!(rx.try_recv().unwrap(), vec![0, 0, 0, 1, 0x41, 0x9A, 0x24]);
    }

    #[test]
    fn p_frame_fragments_use_pt97_and_split_evenly() {
        // non-IDR access unit larger than one packet: fragments, but PT 97 (seen live)
        let mut au = vec![0, 0, 0, 1, 0x21];
        au.extend((0..3000u32).map(|i| (i % 249) as u8 | 1));
        let parts = packetize_zalo_au(&au, RTP_MAX_PAYLOAD);
        assert_eq!(parts.len(), 3);
        assert!(parts.iter().all(|(pt, _)| *pt == VIDEO_PT));
        assert_eq!(parts[0].1[..2], [0x1C, 0x80]);
        assert_eq!(parts[2].1[..2], [0x1C, 0x40]);
        let sizes: Vec<usize> = parts.iter().map(|(_, p)| p.len()).collect();
        assert!(
            sizes.iter().max().unwrap() - sizes.iter().min().unwrap() <= 2,
            "{sizes:?}"
        );
        // AU exactly at the limit stays whole
        let whole = vec![0u8; RTP_MAX_PAYLOAD];
        assert_eq!(packetize_zalo_au(&whole, RTP_MAX_PAYLOAD).len(), 1);
    }

    #[test]
    fn detects_idr_slice_in_annexb() {
        assert!(au_has_idr(&annexb_au(&[H264_SPS, H264_PPS, H264_IDR])));
        assert!(!au_has_idr(&annexb_au(&[H264_PSLICE])));
        assert!(!au_has_idr(&[]));
        // a short trailing NAL (4 bytes after the start code) must still be seen
        assert!(au_has_idr(&[0, 0, 0, 1, 0x65, 1, 2]));
    }

    #[test]
    fn sync_point_needs_sps_or_idr() {
        assert!(au_is_sync_point(&annexb_au(&[
            H264_SPS, H264_PPS, H264_IDR
        ])));
        assert!(au_is_sync_point(&annexb_au(&[H264_IDR])));
        assert!(!au_is_sync_point(&annexb_au(&[H264_PSLICE])));
    }

    #[test]
    fn pli_has_rtcp_shape_and_is_detected() {
        let pli = build_pli(0x0102_0304, 0x0A0B_0C0D);
        assert_eq!(pli.len(), 12);
        assert_eq!(&pli[..4], &[0x81, 206, 0, 2]);
        assert_eq!(&pli[8..], &0x0A0B_0C0Du32.to_be_bytes());
        assert!(rtcp_requests_keyframe(&pli));
        let mut compound = vec![0x80u8, 201, 0, 1, 1, 2, 3, 4];
        compound.extend_from_slice(&pli);
        assert!(rtcp_requests_keyframe(&compound));
    }

    #[test]
    fn rx_stats_update_reports_gaps() {
        let mut s = RxStats::default();
        assert!(!s.update(100)); // first packet
        assert!(!s.update(101));
        assert!(s.update(104)); // 102, 103 missing
        assert!(!s.update(103)); // late/reordered packet is not a new gap
        assert!(!s.update(105));
    }

    #[test]
    fn rx_stats_counts_loss_and_wraparound() {
        let mut s = RxStats::default();
        assert!(s.block(1, 0, 0).is_none());
        for seq in [10u16, 11, 12, 15, 16] {
            s.update(seq); // 13, 14 missing
        }
        let b = s.block(0xAABBCCDD, 0x1234, 7).unwrap();
        assert_eq!(&b[0..4], &0xAABBCCDDu32.to_be_bytes());
        assert_eq!(&b[5..8], &[0, 0, 2]); // cumulative lost = 2
        assert_eq!(u32::from_be_bytes([b[8], b[9], b[10], b[11]]), 16); // highest seq
        assert_eq!(b[4], 73); // fraction: 2 lost of 7 expected = 73/256
        assert_eq!(&b[16..20], &0x1234u32.to_be_bytes());
        assert_eq!(&b[20..24], &7u32.to_be_bytes());
        // sequence wrap
        let mut w = RxStats::default();
        for seq in [65534u16, 65535, 0, 1] {
            w.update(seq);
        }
        let b = w.block(1, 0, 0).unwrap();
        assert_eq!(u32::from_be_bytes([b[8], b[9], b[10], b[11]]), 65537);
        assert_eq!(&b[5..8], &[0, 0, 0]);
    }

    #[test]
    fn sender_report_has_peer_shape_and_parses() {
        let blk = RxStats {
            started: true,
            base_seq: 1,
            max_seq: 1,
            received: 1,
            ..Default::default()
        }
        .block(9, 0, 0);
        let sr = build_sender_report(0x1111_2222, (0xAABB_CCDD, 0x1122_3344), 90000, 5, 600, blk);
        assert_eq!(sr.len(), 52); // same length as the peer's SR (len=52)
        assert_eq!(&sr[..4], &[0x81, 200, 0, 12]);
        let sdes = build_sdes_empty(0x1111_2222);
        assert_eq!(sdes.len(), 12); // same as the peer's SDES (len=12)
        let mut compound = sr.clone();
        compound.extend_from_slice(&sdes);
        assert_eq!(sr_middle_ntp(&compound), Some(0xCCDD_1122));
        assert!(!rtcp_requests_keyframe(&compound));
        let (d, kf) = crate::voip_log::describe_rtcp(&compound);
        assert!(!kf && d.starts_with("SR(") && d.contains("+SDES("), "{d}");
        // no report block -> RC 0, 28 bytes
        let bare = build_sender_report(1, (0, 0), 0, 0, 0, None);
        assert_eq!((bare.len(), bare[0], bare[3]), (28, 0x80, 6));
    }

    #[test]
    fn remb_and_incall_negotiate_packets_have_valid_wire_format() {
        let remb = build_remb(0x19f5f926, 0x1bba1962, 1_500_000);
        assert_eq!(remb.len(), 24);
        assert_eq!(&remb[0..4], &[0x8F, 206, 0, 5]);
        assert_eq!(&remb[12..16], b"REMB");
        assert_eq!(remb[16], 1);
        let exp = remb[17] >> 2;
        let mant =
            (((remb[17] & 0x03) as u32) << 16) | (u16::from_be_bytes([remb[18], remb[19]]) as u32);
        let decoded_bps = mant << exp;
        assert!(
            (1_490_000..=1_500_000).contains(&decoded_bps),
            "decoded={decoded_bps}"
        );
        assert_eq!(&remb[20..24], &0x1bba1962u32.to_be_bytes());

        let nego = build_zrtp_incall_negotiate_packet(0x1bba1962, 0x3955e3d2, 7);
        assert_eq!(nego.len(), 36);
        assert_eq!(&nego[0..2], &[0x01, 0x01]);
        assert_eq!(u16::from_le_bytes([nego[18], nego[19]]), 0x0020);
        assert_eq!(nego[20], 0x14);
        assert_eq!(
            u32::from_le_bytes([nego[21], nego[22], nego[23], nego[24]]),
            11
        );
        assert_eq!(
            &nego[25..36],
            &[0, 0, 0, 7, 2, 0x0B, 0x02, 0xD0, 0x1E, 0x29, 0x01]
        );

        let gvid = build_group_video_rtp_packet(
            97,
            true,
            42,
            9000,
            0x19F5F926,
            0x0102,
            0x33,
            (0xEBBC_BFBF, 0x8F85_C177),
            &[0x65, 0x88],
        );
        assert_eq!(gvid[0], 0x90);
        assert_eq!(gvid[1], 0x80 | 97);
        assert_eq!(&gvid[12..16], &[0xBE, 0xDE, 0x00, 0x05]);
        assert_eq!(&gvid[23..27], &[0xC2, 0x33, 0x01, 0x02]);
        assert_eq!(
            &gvid[27..36],
            &[0xD6, 0xBC, 0xBF, 0xBF, 0x8F, 0x85, 0xC1, 0x77, 0x00]
        );

        let gaud = build_group_audio_rtp_packet(
            112,
            10,
            1600,
            0x19F5F926,
            (0xEBBC_BFBF, 0x6151_770A),
            &[0xAA, 0xBB],
        );
        assert_eq!(gaud[0], 0x90);
        assert_eq!(gaud[1], 112);
        assert_eq!(&gaud[12..16], &[0xBE, 0xDE, 0x00, 0x03]);
        assert_eq!(&gaud[16..18], &[0x20, 0x4A]);
        assert_eq!(
            &gaud[18..28],
            &[0xD6, 0xBC, 0xBF, 0xBF, 0x61, 0x51, 0x77, 0x0A, 0x00, 0x00]
        );

        let mut fake_stream = H264_AUD.to_vec();
        fake_stream.extend_from_slice(&[0, 0, 0, 1, 0x67, 1, 2, 3]);
        let second_offset = fake_stream.len();
        fake_stream.extend_from_slice(H264_AUD);
        fake_stream.extend_from_slice(&[0, 0, 0, 1, 0x41, 9, 9]);
        assert_eq!(find_aud_delimiter(&fake_stream, 6), Some(second_offset));
        assert_eq!(
            strip_leading_aud(&fake_stream[..second_offset]),
            vec![0, 0, 0, 1, 0x67, 1, 2, 3]
        );
        // Pillarboxed 64x48 with 16px black bars on left and right -> crops to 32x48
        let mut padded = vec![0u8; 64 * 48 * 4];
        for y in 0..48 {
            for x in 16..48 {
                let i = (y * 64 + x) * 4;
                padded[i] = 120;
                padded[i + 1] = 140;
                padded[i + 2] = 160;
                padded[i + 3] = 255;
            }
        }
        let (cw, ch, cropped) = trim_black_borders(&padded, 64, 48);
        assert_eq!((cw, ch, cropped.len()), (32, 48, 32 * 48 * 4));
    }

    #[test]
    fn srtp_no_seq_decrypts_live_zavi_group_video_packet_and_roundtrips() {
        let srtp = SrtpContext::from_ascii_key("L7N9j-vxBHbJGzoBr7yZJb4kX8NfMp", true)
            .expect("30-byte key");
        // Live encrypted payload prefix from voip.log line 1081 (ssrc = 0x19f5f925)
        let cipher_prefix = [
            0x83, 0xfc, 0xbf, 0x11, 0xc8, 0xa1, 0x5a, 0x34, 0x00, 0x1f, 0x9a, 0x09, 0x06, 0x56,
            0x33, 0x65,
        ];
        let mut rtp = build_group_video_rtp_packet(
            98,
            false,
            0,
            6068952,
            0x19f5f925,
            1,
            0,
            (0, 0),
            &cipher_prefix,
        );
        let dec = srtp.decrypt_rtp_payload(&rtp).expect("decrypt");
        assert_eq!(
            &dec[..16],
            &[
                0x1c, 0x80, 0x00, 0x00, 0x00, 0x01, 0x67, 0x42, 0xc0, 0x1f, 0xda, 0x0c, 0x0a, 0x79,
                0xf8, 0x40
            ]
        );
        // Roundtrip encrypt + decrypt
        srtp.crypt_rtp_packet(&mut rtp);
        assert_eq!(
            &rtp[36..52],
            &[
                0x1c, 0x80, 0x00, 0x00, 0x00, 0x01, 0x67, 0x42, 0xc0, 0x1f, 0xda, 0x0c, 0x0a, 0x79,
                0xf8, 0x40
            ]
        );
        // Also verify normalize_annexb_au_4byte strips SEI (6) and converts 3-byte start codes to 4-byte
        let raw_au = [0, 0, 0, 1, 0x06, 0x05, 0xAA, 0, 0, 1, 0x41, 0x9A, 0x24];
        assert_eq!(
            normalize_annexb_au_4byte(&raw_au),
            vec![0, 0, 0, 1, 0x41, 0x9A, 0x24]
        );
    }

    #[test]
    fn list_media_devices_nonblocking_returns_without_blocking() {
        let t0 = std::time::Instant::now();
        let _ = list_media_devices_nonblocking(false);
        assert!(
            t0.elapsed() < Duration::from_millis(100),
            "list_media_devices_nonblocking blocked UI thread for {:?}",
            t0.elapsed()
        );
    }
}
