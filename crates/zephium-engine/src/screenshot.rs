//! Pure screenshot size caps, the plan of a page taken in pieces, and region
//! crop math.

/// Maximum PNG payload size accepted for a user screenshot (24 MiB).
pub const MAX_SCREENSHOT_PNG_BYTES: usize = 24 * 1024 * 1024;

const PNG_MAGIC: &[u8; 8] = b"\x89PNG\r\n\x1a\n";

/// Largest height and number of pixels of a whole page's picture. A longer page
/// is drawn smaller, by the engine itself, so its text stays sharp.
const MAX_PICTURE_HEIGHT: f64 = 32_000.0;
const MAX_PICTURE_PIXELS: f64 = 60_000_000.0;
const MIN_SCALE: f64 = 0.25;
/// One piece: tall enough to be few, low enough for every graphics card.
const PIECE_HEIGHT: f64 = 8_000.0;
const MAX_PIECE_PIXELS: f64 = 16_000.0;

/// How a page is taken in pieces, from what the page says about itself.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct PiecePlan {
    /// The height of one piece in CSS pixels.
    pub piece: u32,
    /// Picture pixels per CSS pixel.
    pub scale: f64,
    /// Where the page was scrolled to.
    pub left: u32,
    pub top: u32,
    height: u32,
    visible: u32,
}

fn length(value: &serde_json::Value, key: &str) -> Option<f64> {
    value
        .get(key)?
        .as_f64()
        .filter(|n| n.is_finite() && (0.0..=1e8).contains(n))
}

impl PiecePlan {
    pub(crate) fn read(value: &serde_json::Value) -> Option<Self> {
        let [width, height, visible, ratio, left, top] =
            ["width", "height", "visible", "ratio", "left", "top"].map(|key| length(value, key));
        let (width, height, visible) = (width?.max(1.0), height?.max(1.0), visible?.max(1.0));
        let ratio = ratio.filter(|ratio| *ratio > 0.0).unwrap_or(1.0);
        let scale = ratio
            .min(MAX_PICTURE_HEIGHT / height)
            .min((MAX_PICTURE_PIXELS / (width * height)).sqrt())
            .max(MIN_SCALE);
        Some(Self {
            piece: PIECE_HEIGHT.min(MAX_PIECE_PIXELS / scale).min(height) as u32,
            scale,
            left: left? as u32,
            top: top? as u32,
            height: height as u32,
            visible: visible as u32,
        })
    }

    /// Everything is already visible.
    pub(crate) fn single(&self) -> bool {
        self.height <= self.visible + 1
    }

    /// The most pieces taken, also when the page grows while it is scrolled.
    pub(crate) fn most(&self) -> u32 {
        let longest = (MAX_PICTURE_HEIGHT / self.scale) as u32;
        self.height
            .saturating_mul(2)
            .min(longest)
            .div_ceil(self.piece.max(1))
            .max(1)
    }
}

/// Where a piece really stands: the last one ends with the page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PiecePlace {
    pub top: u32,
    height: u32,
}

impl PiecePlace {
    pub(crate) fn read(value: &serde_json::Value) -> Option<Self> {
        Some(Self {
            top: length(value, "top")? as u32,
            height: length(value, "height")? as u32,
        })
    }

    pub(crate) fn last(&self, piece: u32) -> bool {
        self.top.saturating_add(piece) + 1 >= self.height
    }
}

pub(crate) const MEASURE_SCRIPT: &str = r#"(() => {
  const page = document.scrollingElement || document.documentElement;
  return { width: innerWidth, height: page.scrollHeight, visible: page.clientHeight,
    ratio: devicePixelRatio, left: scrollX, top: scrollY };
})()"#;

/// Scrolls to a piece and waits until it is drawn. What sticks to the window
/// would stand in every piece: it goes back to its place in the page, or is
/// left out after the first piece. `restore_script` undoes that.
pub(crate) fn place_script(top: u32, index: u32) -> String {
    format!(
        r#"(async () => {{
  const kept = (globalThis.__zephiumStuck ??= new Map());
  const set = (el, name, value) => {{
    if (!kept.has(el)) kept.set(el, []);
    kept.get(el).push([name, el.style.getPropertyValue(name), el.style.getPropertyPriority(name)]);
    el.style.setProperty(name, value, "important");
  }};
  let looked = 0;
  // The first two pieces see everything that sticks; looking costs time.
  for (const el of {index} > 1 ? [] : document.querySelectorAll("body *")) {{
    if (++looked > 20000) break;
    if (kept.has(el) || !el.style) continue;
    const position = getComputedStyle(el).position;
    if (position === "sticky") {{ set(el, "position", "relative"); set(el, "inset", "auto"); }}
    else if (position === "fixed" && ({index} > 0 || el.getBoundingClientRect().top > innerHeight / 2)) set(el, "opacity", "0");
  }}
  scrollTo({{ left: 0, top: {top}, behavior: "instant" }});
  const pause = (ms) => new Promise((done) => setTimeout(done, ms));
  const drawn = () => Promise.race([new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))), pause(250)]);
  await drawn();
  const waiting = [...document.images].filter((image) => {{
    if (image.complete) return false;
    const box = image.getBoundingClientRect();
    return box.bottom > 0 && box.top < innerHeight;
  }}).slice(0, 200).map((image) => new Promise((done) => {{ image.addEventListener("load", done, {{ once: true }}); image.addEventListener("error", done, {{ once: true }}); }}));
  if (waiting.length) {{ await Promise.race([Promise.all(waiting), pause(400)]); await drawn(); }}
  return {{ top: scrollY, height: (document.scrollingElement || document.documentElement).scrollHeight }};
}})()"#
    )
}

pub(crate) fn restore_script(left: u32, top: u32) -> String {
    format!(
        r#"(() => {{
  for (const [el, styles] of globalThis.__zephiumStuck ?? []) {{
    for (const [name, value, priority] of styles.reverse()) {{
      if (value) el.style.setProperty(name, value, priority); else el.style.removeProperty(name);
    }}
  }}
  delete globalThis.__zephiumStuck;
  scrollTo({{ left: {left}, top: {top}, behavior: "instant" }});
}})()"#
    )
}

/// Puts the pieces under each other. A picture too large to hand over is drawn
/// smaller until it fits.
#[cfg(feature = "agentic-browser")]
pub(crate) fn join_pieces(
    pieces: Vec<(u32, Vec<u8>)>,
    scale: f64,
) -> Result<Vec<u8>, &'static str> {
    use image::{imageops, RgbImage};

    let mut whole = RgbImage::new(0, 0);
    let last = pieces.last().ok_or("no_pieces")?.0;
    for (top, png) in pieces {
        let piece = image::load_from_memory_with_format(&png, image::ImageFormat::Png)
            .map_err(|_| "decode_failed")?
            .into_rgb8();
        if whole.width() == 0 {
            let height = (f64::from(last) * scale).round() as u32 + piece.height();
            let pixels = u64::from(piece.width()) * u64::from(height);
            // Room for rounding and for a page that grew while it was taken.
            if pixels > 2 * MAX_PICTURE_PIXELS as u64 {
                return Err("too_large");
            }
            whole = RgbImage::from_pixel(piece.width(), height, image::Rgb([255; 3]));
        }
        let top = (f64::from(top) * scale).round() as i64;
        imageops::replace(&mut whole, &piece, 0, top);
    }
    for _ in 0..4 {
        let png = encode(&whole)?;
        if png.len() <= MAX_SCREENSHOT_PNG_BYTES {
            return Ok(png);
        }
        let (width, height) = (whole.width() * 7 / 10, whole.height() * 7 / 10);
        whole = imageops::thumbnail(&whole, width.max(1), height.max(1));
    }
    Err("too_large")
}

#[cfg(feature = "agentic-browser")]
fn encode(picture: &image::RgbImage) -> Result<Vec<u8>, &'static str> {
    use image::codecs::png::{CompressionType, FilterType, PngEncoder};
    let mut out = Vec::new();
    picture
        .write_with_encoder(PngEncoder::new_with_quality(
            &mut out,
            CompressionType::Fast,
            FilterType::Adaptive,
        ))
        .map_err(|_| "encode_failed")?;
    Ok(out)
}

#[cfg(not(feature = "agentic-browser"))]
pub(crate) fn join_pieces(
    _pieces: Vec<(u32, Vec<u8>)>,
    _scale: f64,
) -> Result<Vec<u8>, &'static str> {
    Err("unsupported")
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

    fn page(width: f64, height: f64, ratio: f64) -> serde_json::Value {
        serde_json::json!({
            "width": width, "height": height, "visible": 980, "ratio": ratio,
            "left": 0, "top": 700,
        })
    }

    #[test]
    fn a_long_page_is_planned_in_pieces_within_the_picture_bounds() {
        let plan = PiecePlan::read(&page(1640.0, 34_970.0, 1.0)).unwrap();
        assert_eq!((plan.piece, plan.top, plan.single()), (8_000, 700, false));
        assert!(plan.scale > 0.9 && 34_970.0 * plan.scale <= MAX_PICTURE_HEIGHT + 1.0);
        assert!(plan.most() >= 5, "the last piece is reached");

        let sharp = PiecePlan::read(&page(1640.0, 3_000.0, 2.0)).unwrap();
        assert_eq!((sharp.piece, sharp.scale), (3_000, 2.0));
        let screen = PiecePlan::read(&page(1640.0, 9_000.0, 3.0)).unwrap();
        assert!(f64::from(screen.piece) * screen.scale <= MAX_PIECE_PIXELS);

        assert!(PiecePlan::read(&page(1640.0, 980.0, 1.0)).unwrap().single());
        let endless = PiecePlan::read(&page(1640.0, 9e7, 1.0)).unwrap();
        assert!(endless.most() <= 17, "an endless page ends");
    }

    #[test]
    fn a_page_that_says_nonsense_has_no_plan() {
        for bad in [
            serde_json::json!(null),
            serde_json::json!({}),
            page(-1.0, 5.0, 1.0),
            page(5.0, 1e12, 1.0),
            serde_json::json!({"width": "1", "height": 2, "visible": 3, "left": 0, "top": 0}),
        ] {
            assert_eq!(PiecePlan::read(&bad), None, "{bad}");
        }
        assert_eq!(
            PiecePlace::read(&serde_json::json!({"top": -4, "height": 9})),
            None
        );
    }

    #[test]
    fn the_last_piece_ends_with_the_page() {
        let place = |top, height| {
            PiecePlace::read(&serde_json::json!({"top": top, "height": height})).unwrap()
        };
        assert!(!place(8_000, 34_970).last(8_000));
        assert!(place(26_970, 34_970).last(8_000));
    }

    #[cfg(feature = "agentic-browser")]
    #[test]
    fn pieces_are_joined_where_they_stood() {
        let piece = |colour: [u8; 3]| {
            encode(&image::RgbImage::from_pixel(4, 10, image::Rgb(colour))).unwrap()
        };
        // The second piece stands over the end of the first one.
        let joined = join_pieces(vec![(0, piece([200, 0, 0])), (6, piece([0, 200, 0]))], 1.0);
        let picture = image::load_from_memory(&joined.unwrap())
            .unwrap()
            .into_rgb8();
        assert_eq!(picture.dimensions(), (4, 16));
        assert_eq!(picture.get_pixel(1, 5).0, [200, 0, 0]);
        assert_eq!(picture.get_pixel(1, 6).0, [0, 200, 0]);
        assert_eq!(picture.get_pixel(1, 15).0, [0, 200, 0]);
        assert!(join_pieces(Vec::new(), 1.0).is_err());
        assert!(join_pieces(vec![(0, b"no picture".to_vec())], 1.0).is_err());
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
