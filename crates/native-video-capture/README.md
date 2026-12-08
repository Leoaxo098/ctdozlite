# Native video capture

Native camera enumeration and RGB capture through a managed helper process.
The host executable must call `run_helper_if_requested` before normal startup.

Run `cargo test --locked --manifest-path crates/native-video-capture/Cargo.toml`.

## Platform notes

`nokhwa 0.10.11` misreports capture modes on macOS (inverted filter in
`compatible_camera_formats`), Windows (mode enumeration stops after two
distinct frame formats), and Linux (`nokhwa-bindings-linux` pre-applies a
driver default chosen from an enumeration that drops discrete intervals with
a non-1 numerator and mishandles stepwise sizes and intervals). Capture
therefore reads the complete native mode list directly — through
`nokhwa-bindings-macos` / `nokhwa-bindings-windows`, or `v4l` ioctls on Linux —
and constructs the camera with `RequestedFormatType::Exact`, so no driver
default mode is applied before the chosen mode.
