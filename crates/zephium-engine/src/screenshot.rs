//! Pure screenshot size caps, full-page clip scaling, and region crop math.

/// Maximum PNG payload size accepted for a user screenshot (24 MiB).
pub const MAX_SCREENSHOT_PNG_BYTES: usize = 24 * 1024 * 1024;

/// Maximum pixel height (and width) for a full-page CDP capture.
/// Taller pages are scaled down proportionally so the output stays bounded.
pub const MAX_FULL_PAGE_HEIGHT_PX: f64 = 16_384.0;
pub const MAX_FULL_PAGE_WIDTH_PX: f64 = 16_384.0;

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// CDP `Page.captureScreenshot` clip parameters for a full-page capture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FullPageClip {
    pub width: f64,
    pub height: f64,
    pub scale: f64,
}

/// Computes bounded clip dimensions and scale for a full-page capture.
///
/// Returns `None` if `content_width` or `content_height` is non-finite or `<= 0`.
pub fn compute_full_page_clip(content_width: f64, content_height: f64) -> Option<FullPageClip> {
    if !content_width.is_finite()
        || !content_height.is_finite()
        || content_width <= 0.0
        || content_height <= 0.0
    {
        return None;
    }
    let width = content_width.ceil();
    let height = content_height.ceil();
    let scale_h = if height > MAX_FULL_PAGE_HEIGHT_PX {
        MAX_FULL_PAGE_HEIGHT_PX / height
    } else {
        1.0
    };
    let scale_w = if width > MAX_FULL_PAGE_WIDTH_PX {
        MAX_FULL_PAGE_WIDTH_PX / width
    } else {
        1.0
    };
    let scale = scale_h.min(scale_w).clamp(0.05, 1.0);
    Some(FullPageClip {
        width,
        height,
        scale,
    })
}

/// Checks that `bytes` is a non-empty, bounded PNG buffer.
pub fn validate_png_bytes(bytes: &[u8]) -> bool {
    bytes.len() >= PNG_MAGIC.len()
        && bytes.len() <= MAX_SCREENSHOT_PNG_BYTES
        && bytes.starts_with(PNG_MAGIC)
}

/// Validated, in-bounds pixel rectangle for cropping a captured image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CropRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// Normalizes and clamps a user-dragged rectangle (which may have negative
/// width/height or extend outside the image) into an in-bounds `CropRect`.
///
/// Returns `None` if the resulting clamped area is empty (`width == 0` or `height == 0`).
pub fn clamp_crop_rect(
    image_width: u32,
    image_height: u32,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
) -> Option<CropRect> {
    if image_width == 0 || image_height == 0 || width == 0 || height == 0 {
        return None;
    }
    let x0 = x.min(x.saturating_add(width));
    let y0 = y.min(y.saturating_add(height));
    let x1 = x.max(x.saturating_add(width));
    let y1 = y.max(y.saturating_add(height));

    let max_w = i32::try_from(image_width).unwrap_or(i32::MAX);
    let max_h = i32::try_from(image_height).unwrap_or(i32::MAX);

    let cx0 = x0.clamp(0, max_w);
    let cy0 = y0.clamp(0, max_h);
    let cx1 = x1.clamp(0, max_w);
    let cy1 = y1.clamp(0, max_h);

    let cw = u32::try_from(cx1 - cx0).ok()?;
    let ch = u32::try_from(cy1 - cy0).ok()?;
    if cw == 0 || ch == 0 {
        return None;
    }
    Some(CropRect {
        x: u32::try_from(cx0).ok()?,
        y: u32::try_from(cy0).ok()?,
        width: cw,
        height: ch,
    })
}

/// Crops a validated PNG buffer to `rect` and re-encodes as PNG.
#[cfg(feature = "agentic-browser")]
pub fn crop_png_region(png_bytes: &[u8], rect: CropRect) -> Result<Vec<u8>, &'static str> {
    use std::io::Cursor;

    if !validate_png_bytes(png_bytes) {
        return Err("invalid_png");
    }
    let img = image::load_from_memory_with_format(png_bytes, image::ImageFormat::Png)
        .map_err(|_| "decode_failed")?;
    let clamped = clamp_crop_rect(
        img.width(),
        img.height(),
        i32::try_from(rect.x).unwrap_or(i32::MAX),
        i32::try_from(rect.y).unwrap_or(i32::MAX),
        i32::try_from(rect.width).unwrap_or(i32::MAX),
        i32::try_from(rect.height).unwrap_or(i32::MAX),
    )
    .ok_or("empty_crop")?;
    let cropped = img.crop_imm(clamped.x, clamped.y, clamped.width, clamped.height);
    let mut out = Cursor::new(Vec::new());
    cropped
        .write_to(&mut out, image::ImageFormat::Png)
        .map_err(|_| "encode_failed")?;
    let bytes = out.into_inner();
    if bytes.len() > MAX_SCREENSHOT_PNG_BYTES {
        return Err("too_large");
    }
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_page_clip_scales_tall_pages_under_cap() {
        let normal = compute_full_page_clip(1280.0, 2400.0).expect("valid");
        assert_eq!(normal.width, 1280.0);
        assert_eq!(normal.height, 2400.0);
        assert_eq!(normal.scale, 1.0);

        let tall = compute_full_page_clip(1280.0, 32_768.0).expect("valid");
        assert_eq!(tall.height, 32_768.0);
        assert!((tall.scale - 0.5).abs() < 1e-6);
        assert!(tall.height * tall.scale <= MAX_FULL_PAGE_HEIGHT_PX + 1e-3);

        assert!(compute_full_page_clip(0.0, 100.0).is_none());
        assert!(compute_full_page_clip(100.0, -5.0).is_none());
        assert!(compute_full_page_clip(f64::NAN, 100.0).is_none());
    }

    #[test]
    fn png_validation_enforces_magic_and_size_cap() {
        assert!(!validate_png_bytes(&[]));
        assert!(!validate_png_bytes(b"not a png"));
        let mut valid = Vec::from(*PNG_MAGIC);
        valid.extend_from_slice(&[0u8; 16]);
        assert!(validate_png_bytes(&valid));

        let mut oversized = Vec::with_capacity(MAX_SCREENSHOT_PNG_BYTES + 1);
        oversized.extend_from_slice(PNG_MAGIC);
        oversized.resize(MAX_SCREENSHOT_PNG_BYTES + 1, 0);
        assert!(!validate_png_bytes(&oversized));
    }

    #[test]
    fn clamp_crop_rect_handles_negative_drag_and_out_of_bounds() {
        let rect = clamp_crop_rect(1000, 800, 300, 200, -150, -50).expect("valid");
        assert_eq!(
            rect,
            CropRect {
                x: 150,
                y: 150,
                width: 150,
                height: 50,
            }
        );

        let clamped = clamp_crop_rect(100, 100, -20, 80, 150, 50).expect("clamped");
        assert_eq!(
            clamped,
            CropRect {
                x: 0,
                y: 80,
                width: 100,
                height: 20,
            }
        );

        assert!(clamp_crop_rect(100, 100, 200, 200, 50, 50).is_none());
        assert!(clamp_crop_rect(100, 100, 10, 10, 0, 50).is_none());
    }

    #[cfg(feature = "agentic-browser")]
    #[test]
    fn crop_png_region_produces_exact_dimensions() {
        use std::io::Cursor;

        let img = image::RgbaImage::from_pixel(40, 30, image::Rgba([10, 20, 30, 255]));
        let mut buf = Cursor::new(Vec::new());
        img.write_to(&mut buf, image::ImageFormat::Png).unwrap();
        let cropped = crop_png_region(
            &buf.into_inner(),
            CropRect {
                x: 5,
                y: 10,
                width: 15,
                height: 12,
            },
        )
        .expect("crop");
        let decoded = image::load_from_memory_with_format(&cropped, image::ImageFormat::Png)
            .expect("valid png");
        assert_eq!((decoded.width(), decoded.height()), (15, 12));
    }
}
