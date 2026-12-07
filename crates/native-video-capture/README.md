# Native video capture

Native camera enumeration and RGB capture through a managed helper process.
The host executable must call `run_helper_if_requested` before normal startup.

Run `cargo test --locked --manifest-path crates/native-video-capture/Cargo.toml`.

## Platform notes

`nokhwa 0.10.11` misreports capture modes on macOS (inverted filter in
`compatible_camera_formats`) and Windows (mode enumeration stops after two
distinct frame formats). Capture therefore reads the complete native mode list
through `nokhwa-bindings-macos` / `nokhwa-bindings-windows` and constructs the
camera with `RequestedFormatType::Exact`, so no driver default mode is applied
before the chosen mode.
