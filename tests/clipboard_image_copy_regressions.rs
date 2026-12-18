use image::{ImageEncoder, Rgb, RgbImage, Rgba, RgbaImage};
use zalo_rust::clipboard_dib::{decode_dib, encode_dib_rgba, encode_image_bytes_for_clipboard};

fn encode_png_rgba(img: &RgbaImage) -> Vec<u8> {
    let mut out = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut out);
    encoder
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgba8,
        )
        .expect("PNG encode succeeds");
    out
}

fn encode_jpeg_rgb(img: &RgbImage) -> Vec<u8> {
    let mut out = Vec::new();
    let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 90);
    encoder
        .write_image(
            img.as_raw(),
            img.width(),
            img.height(),
            image::ExtendedColorType::Rgb8,
        )
        .expect("JPEG encode succeeds");
    out
}

#[test]
fn encode_dib_rgba_round_trips_non_square_with_alpha() {
    let mut src = RgbaImage::new(3, 2);
    src.put_pixel(0, 0, Rgba([255, 10, 20, 255]));
    src.put_pixel(1, 0, Rgba([30, 200, 40, 128]));
    src.put_pixel(2, 0, Rgba([50, 60, 240, 0]));
    src.put_pixel(0, 1, Rgba([12, 34, 56, 200]));
    src.put_pixel(1, 1, Rgba([90, 80, 70, 64]));
    src.put_pixel(2, 1, Rgba([0, 0, 0, 255]));

    let dib = encode_dib_rgba(3, 2, src.as_raw()).expect("valid 3x2 RGBA DIB encode");
    assert_eq!(dib.len(), 40 + 3 * 2 * 4);
    assert_eq!(u32::from_le_bytes(dib[0..4].try_into().unwrap()), 40);
    assert_eq!(i32::from_le_bytes(dib[4..8].try_into().unwrap()), 3);
    assert_eq!(i32::from_le_bytes(dib[8..12].try_into().unwrap()), 2);
    assert_eq!(u16::from_le_bytes(dib[12..14].try_into().unwrap()), 1);
    assert_eq!(u16::from_le_bytes(dib[14..16].try_into().unwrap()), 32);
    assert_eq!(u32::from_le_bytes(dib[16..20].try_into().unwrap()), 0);
    assert_eq!(&dib[40..44], &[56, 34, 12, 200]);

    let decoded = decode_dib(&dib).expect("decode_dib round-trip succeeds");
    assert_eq!(decoded.dimensions(), (3, 2));
    assert_eq!(decoded.as_raw(), src.as_raw());
}

#[test]
fn encode_image_bytes_for_clipboard_supports_png_and_jpeg() {
    let mut src_png = RgbaImage::new(5, 3);
    for y in 0..3 {
        for x in 0..5 {
            let alpha = if (x + y) % 2 == 0 { 255 } else { 140 };
            src_png.put_pixel(
                x,
                y,
                Rgba([(x * 45) as u8, (y * 80) as u8, ((x + y) * 30) as u8, alpha]),
            );
        }
    }
    let raw_png = encode_png_rgba(&src_png);
    let (clip_png, clip_dib) =
        encode_image_bytes_for_clipboard(&raw_png).expect("clipboard encode for PNG");
    assert!(clip_png.starts_with(b"\x89PNG\r\n\x1a\n"));

    let redecoded_png = image::load_from_memory(&clip_png)
        .expect("redecode clipboard PNG")
        .into_rgba8();
    assert_eq!(redecoded_png.dimensions(), (5, 3));
    assert_eq!(redecoded_png.as_raw(), src_png.as_raw());

    let redecoded_dib = decode_dib(&clip_dib).expect("redecode clipboard DIB from PNG");
    assert_eq!(redecoded_dib.dimensions(), (5, 3));
    assert_eq!(redecoded_dib.as_raw(), src_png.as_raw());

    let mut src_jpg = RgbImage::new(4, 3);
    for y in 0..3 {
        for x in 0..4 {
            src_jpg.put_pixel(x, y, Rgb([20 + x as u8 * 50, 40 + y as u8 * 60, 210]));
        }
    }
    let raw_jpg = encode_jpeg_rgb(&src_jpg);
    let expected_jpg_rgba = image::load_from_memory(&raw_jpg)
        .expect("decode JPEG fixture")
        .into_rgba8();
    let (jpg_clip_png, jpg_clip_dib) =
        encode_image_bytes_for_clipboard(&raw_jpg).expect("clipboard encode for JPEG");
    assert!(jpg_clip_png.starts_with(b"\x89PNG\r\n\x1a\n"));

    let jpg_redecoded_png = image::load_from_memory(&jpg_clip_png)
        .expect("redecode PNG generated from JPEG")
        .into_rgba8();
    assert_eq!(jpg_redecoded_png.dimensions(), (4, 3));
    assert_eq!(jpg_redecoded_png.as_raw(), expected_jpg_rgba.as_raw());

    let jpg_redecoded_dib = decode_dib(&jpg_clip_dib).expect("redecode DIB generated from JPEG");
    assert_eq!(jpg_redecoded_dib.dimensions(), (4, 3));
    assert_eq!(jpg_redecoded_dib.as_raw(), expected_jpg_rgba.as_raw());
}

#[test]
fn encode_clipboard_rejects_empty_corrupt_zero_dim_and_mismatched_buffers() {
    assert!(encode_image_bytes_for_clipboard(&[]).is_err());
    assert!(encode_image_bytes_for_clipboard(b"not-a-valid-image-payload").is_err());

    assert!(encode_dib_rgba(0, 0, &[]).is_err());
    assert!(encode_dib_rgba(0, 4, &[]).is_err());
    assert!(encode_dib_rgba(4, 0, &[]).is_err());
    assert!(encode_dib_rgba(8193, 1, &vec![255; 8193 * 4]).is_err());
    assert!(encode_dib_rgba(1, 8193, &vec![255; 8193 * 4]).is_err());
    assert!(encode_dib_rgba(4097, 4097, &[]).is_err());
    assert!(encode_dib_rgba(2, 2, &[255u8; 15]).is_err());
    assert!(encode_dib_rgba(2, 2, &[255u8; 17]).is_err());
}
