//! Native camera acquisition and in-process H.264 for calls.

#[doc = "Native camera discovery and RGB capture isolated in a same-executable helper."]
#[doc = ""]
#[doc = "A killed helper releases blocking driver reads before its owned pipe reader is joined."]
pub mod camera;
#[doc = "Native source-linked H.264 encoding and bounded decoding for call workers."]
pub mod codec;
#[doc = "Bounded access-unit handoff with explicit reference-frame invalidation."]
pub mod decode_queue;
#[doc = "Bounded H.264 RTP access-unit assembly for the observed Zalo and RFC 6184 formats."]
pub mod ingress;
#[doc = "One native camera/encoder per call, with ordered bounded queues for its legs."]
pub mod session;

/// Embedded third-party video notices, available even in a single-file test build.
pub fn license_notices() -> &'static str {
    concat!(
        include_str!("../../packaging/licenses/OpenH264.txt"),
        "\n\n",
        include_str!("../../packaging/licenses/OpenH264-Rust.txt"),
        "\n\n",
        include_str!("../../packaging/licenses/Nokhwa.txt"),
    )
}

/// Exercise the bundled encoder and decoder without camera, session, network or tools.
///
/// # Errors
/// Returns an error if the native codec fails to produce a 320×240 frame.
pub fn self_test() -> anyhow::Result<serde_json::Value> {
    let pixels = vec![80_u8; 320 * 240 * 3];
    let started = std::time::Instant::now();
    let mut encoder = codec::VideoEncoder::new()?;
    let mut decoder = codec::VideoDecoder::new()?;
    let mut decoded = 0;
    let mut bytes = 0;
    for frame in 0..10 {
        let au = encoder.encode_rgb(&pixels, 320, 240, frame == 0 || frame == 5)?;
        bytes += au.len();
        if let Some(image) = decoder.decode(&au)? {
            anyhow::ensure!(
                image.width == 320 && image.height == 240,
                "unexpected native video dimensions"
            );
            decoded += 1;
        }
    }
    anyhow::ensure!(decoded > 0, "native codec produced no decoded video frames");
    Ok(serde_json::json!({
        "codec": "OpenH264 (bundled source)", "encoded_frames": 10,
        "decoded_frames": decoded, "width": 320, "height": 240,
        "encoded_bytes": bytes, "elapsed_ms": started.elapsed().as_millis(),
        "external_tools": false,
    }))
}
