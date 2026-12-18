use zalo_rust::startup_diagnostics::{
    describe_win32_exception_code, format_gui_startup_error, format_win32_exception_line,
    is_opengl_startup_error,
};

#[test]
fn issue_314_crash_log_opengl_error_is_detected_and_formatted() {
    let raw = "egui_glow: OpenGL: egui_glow requires opengl 2.0+.";
    assert!(is_opengl_startup_error(raw));

    let formatted = format_gui_startup_error(raw);
    assert!(formatted.contains(raw));
    assert!(formatted.contains("OpenGL 2.0+"));
    assert!(formatted.contains("opengl32.dll"));
    assert!(formatted.contains("--tui"));
}

#[test]
fn other_opengl_and_wgl_patterns_match_case_insensitively() {
    for sample in [
        "WGL context initialization failed",
        "Failed to choose Pixel Format",
        "Failed to create GL surface",
        "EGUI_GLOW initialization aborted",
    ] {
        assert!(is_opengl_startup_error(sample), "expected match for {sample}");
    }
}

#[test]
fn unrelated_errors_fall_back_to_generic_gui_error_message() {
    let raw = "display server connection refused";
    assert!(!is_opengl_startup_error(raw));
    assert_eq!(
        format_gui_startup_error(raw),
        "Không thể khởi chạy GUI: display server connection refused"
    );
}

#[test]
fn win32_exception_codes_map_to_expected_labels_and_lines() {
    assert_eq!(
        describe_win32_exception_code(0xC000_00FD),
        "STATUS_STACK_OVERFLOW"
    );
    assert_eq!(
        describe_win32_exception_code(0xC000_0005),
        "STATUS_ACCESS_VIOLATION"
    );
    assert_eq!(
        describe_win32_exception_code(0xC000_0409),
        "STATUS_STACK_BUFFER_OVERRUN"
    );
    assert_eq!(describe_win32_exception_code(0x1234_5678), "WIN32_EXCEPTION");

    assert_eq!(
        format_win32_exception_line(1_797_527_016, 0xC000_00FD, 0x1400_1234),
        "[1797527016] WIN32_EXCEPTION: code=0xC00000FD (STATUS_STACK_OVERFLOW) addr=0x0000000014001234"
    );
}
