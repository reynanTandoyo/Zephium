//! Fork (T-826): the sidebar player's cover art.
//!
//! The page's media watch names the cover's address; this module fetches it
//! with the favicon prober's client and policy: anonymous (no cookies, no
//! credentials, no referrer, no page state), HTTPS to public hosts only,
//! resolved by a resolver that refuses private addresses, at most two
//! redirects, a fixed timeout. The body is capped at [`MAX_COVER_BYTES`],
//! decoded by the bounded, memory-safe `image` decoder (at most
//! [`MAX_COVER_SIDE`] pixels a side) and leaves only as a fixed 64x64 RGBA
//! raster, centre-cropped to a square. Diagnostics carry bytes and the outcome
//! class, never the address.

use std::io::Cursor;
use std::sync::Arc;

use reqwest::{Client, Url};
use zephium_app::{Command, MediaCoverFetcherAttachment, MediaCoverRequest};
use zephium_core::media::{MEDIA_COVER_BYTES, MEDIA_COVER_SIDE};

use super::{ProbeOutcome, ProbePolicy, REPLY_ATTEMPTS, REPLY_RETRY};

/// Most cover bytes read: 1 MiB.
const MAX_COVER_BYTES: usize = 1024 * 1024;
/// The formats the decoder reads, so a server that negotiates sends one of
/// them rather than AVIF (T-934).
const COVER_ACCEPT: &str = "image/jpeg,image/png,image/webp,image/gif;q=0.9,image/bmp;q=0.5";
/// Largest declared side of a cover the decoder accepts.
const MAX_COVER_SIDE: u32 = 2048;
/// Most memory the decoder may allocate for one cover.
const MAX_COVER_ALLOC: u64 = 32 * 1024 * 1024;

/// Decodes a cover, crops it to the largest centred square and scales that to
/// the fixed 64x64 RGBA raster.
pub(super) fn rasterize_cover(bytes: &[u8]) -> Option<Vec<u8>> {
    use image::{ImageFormat, ImageReader};
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    if !matches!(
        reader.format()?,
        ImageFormat::Png
            | ImageFormat::Jpeg
            | ImageFormat::WebP
            | ImageFormat::Gif
            | ImageFormat::Bmp
    ) {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_COVER_SIDE);
    limits.max_image_height = Some(MAX_COVER_SIDE);
    limits.max_alloc = Some(MAX_COVER_ALLOC);
    reader.limits(limits);
    let decoded = reader.decode().ok()?.into_rgba8();
    let (width, height) = decoded.dimensions();
    if width == 0 || height == 0 {
        return None;
    }
    let side = width.min(height);
    let square = image::imageops::crop_imm(
        &decoded,
        (width - side) / 2,
        (height - side) / 2,
        side,
        side,
    )
    .to_image();
    let fitted = image::imageops::resize(
        &square,
        MEDIA_COVER_SIDE as u32,
        MEDIA_COVER_SIDE as u32,
        image::imageops::FilterType::Triangle,
    );
    let raw = fitted.into_raw();
    (raw.len() == MEDIA_COVER_BYTES).then_some(raw)
}

/// The container format the bytes declare, by name; `unknown` when they
/// declare none the decoder knows. Diagnostics only (T-934): a body that
/// does not decode is told apart as a page, a format the decoder lacks (AVIF)
/// or a damaged image, without the address.
fn guessed_format(bytes: &[u8]) -> String {
    image::guess_format(bytes).map_or_else(|_| "unknown".to_owned(), |format| format!("{format:?}"))
}

/// One cover: the raster, the bytes read, and the outcome class.
async fn fetch_cover(
    client: &Client,
    policy: ProbePolicy,
    address: &str,
) -> (Option<Vec<u8>>, usize, ProbeOutcome) {
    let Some(url) = Url::parse(address).ok().filter(|url| policy.admits(url)) else {
        return (None, 0, ProbeOutcome::Refused);
    };
    let request = client
        .get(url)
        .header(reqwest::header::ACCEPT, COVER_ACCEPT);
    match super::fetch_request(request, MAX_COVER_BYTES, false).await {
        Ok((bytes, _)) => match rasterize_cover(&bytes) {
            Some(rgba) => (Some(rgba), bytes.len(), ProbeOutcome::Found),
            None => {
                crate::work_provider::record_diagnostic(format_args!(
                    "media cover: undecodable body, format={}",
                    guessed_format(&bytes)
                ));
                (None, bytes.len(), ProbeOutcome::NotAnImage)
            }
        },
        Err(outcome) => (None, 0, outcome),
    }
}

/// The shell holds the ticket in flight until it hears back, so a full queue
/// is retried briefly rather than dropped.
async fn answer(reply: &zephium_app::CallbackHandle, ticket: u64, rgba: Option<Vec<u8>>) {
    for _ in 0..REPLY_ATTEMPTS {
        if reply.dispatch(Command::MediaCoverFetched {
            ticket,
            rgba: rgba.clone(),
        }) {
            return;
        }
        tokio::time::sleep(REPLY_RETRY).await;
    }
}

/// Attaches the cover fetcher to the shell. Each request answers exactly once.
pub(super) fn install(shell: &zephium_app::Handle) {
    let Some(client) = super::client(ProbePolicy::Product) else {
        crate::write_diagnostic(format_args!("media cover: fetch client did not build"));
        return;
    };
    let reply = shell.callback_handle();
    let fetcher: zephium_app::MediaCoverFetcher = Arc::new(move |request: MediaCoverRequest| {
        let client = client.clone();
        let reply = reply.clone();
        tauri::async_runtime::spawn(async move {
            let (rgba, bytes, outcome) =
                fetch_cover(&client, ProbePolicy::Product, &request.address).await;
            crate::work_provider::record_diagnostic(format_args!(
                "media cover: bytes={bytes} outcome={outcome:?}"
            ));
            answer(&reply, request.ticket, rgba).await;
        });
    });
    if !shell.dispatch(Command::AttachMediaCoverFetcher(
        MediaCoverFetcherAttachment(fetcher),
    )) {
        crate::write_diagnostic(format_args!("media cover: the shell refused its fetcher"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;

    fn encoded(width: u32, height: u32, format: image::ImageFormat) -> Vec<u8> {
        let image = image::RgbaImage::from_fn(width, height, |x, _| {
            if x < width / 2 {
                image::Rgba([200, 10, 10, 255])
            } else {
                image::Rgba([10, 10, 200, 255])
            }
        });
        let image = match format {
            // JPEG has no alpha channel.
            image::ImageFormat::Jpeg => {
                image::DynamicImage::ImageRgb8(image::DynamicImage::ImageRgba8(image).into_rgb8())
            }
            _ => image::DynamicImage::ImageRgba8(image),
        };
        let mut bytes = Vec::new();
        image
            .write_to(&mut Cursor::new(&mut bytes), format)
            .unwrap();
        bytes
    }

    fn run<T>(future: impl std::future::Future<Output = T>) -> T {
        tauri::async_runtime::block_on(future)
    }

    #[test]
    fn covers_decode_to_the_fixed_square_raster() {
        for format in [image::ImageFormat::Png, image::ImageFormat::Jpeg] {
            let rgba = rasterize_cover(&encoded(300, 200, format)).unwrap();
            assert_eq!(rgba.len(), MEDIA_COVER_BYTES, "{format:?}");
            // Cropped to the centre square, the left and right halves remain.
            assert!(rgba[(32 * MEDIA_COVER_SIDE + 4) * 4] > 150, "{format:?}");
            assert!(
                rgba[(32 * MEDIA_COVER_SIDE + 60) * 4 + 2] > 150,
                "{format:?}"
            );
            assert_eq!(rgba[3], 255);
        }
        let small = rasterize_cover(&encoded(10, 10, image::ImageFormat::Png)).unwrap();
        assert_eq!(small.len(), MEDIA_COVER_BYTES);
    }

    #[test]
    fn what_is_not_a_bounded_raster_image_is_refused() {
        assert!(rasterize_cover(b"not an image at all").is_none());
        assert!(rasterize_cover(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_none());
        assert!(rasterize_cover(&[]).is_none());
        assert!(rasterize_cover(&encoded(3000, 10, image::ImageFormat::Png)).is_none());
    }

    #[test]
    fn the_guessed_format_names_the_container_or_says_unknown() {
        assert_eq!(
            guessed_format(&encoded(8, 8, image::ImageFormat::Jpeg)),
            "Jpeg"
        );
        assert_eq!(
            guessed_format(&encoded(8, 8, image::ImageFormat::Png)),
            "Png"
        );
        assert_eq!(guessed_format(b"<html></html>"), "unknown");
        assert_eq!(guessed_format(&[]), "unknown");
        // Only the format's name is ever logged, never what the bytes hold.
        assert!(!guessed_format(b"https://secret.example/a.jpg").contains("secret"));
    }

    #[test]
    fn the_product_policy_never_requests_a_non_public_or_plain_http_address() {
        let client = super::super::client(ProbePolicy::Product).unwrap();
        for address in [
            "http://example.com/a.jpg",
            "https://127.0.0.1/a.jpg",
            "https://localhost/a.jpg",
            "not a url",
        ] {
            let (rgba, bytes, outcome) = run(fetch_cover(&client, ProbePolicy::Product, address));
            assert!(rgba.is_none() && bytes == 0, "{address}");
            assert_eq!(outcome, ProbeOutcome::Refused, "{address}");
        }
    }

    fn serve_once(response: Vec<u8>) -> String {
        serve_once_seeing(response).0
    }

    /// Serves one response and hands back the request head it answered.
    fn serve_once_seeing(response: Vec<u8>) -> (String, std::sync::mpsc::Receiver<String>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let (seen, heard) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            if let Ok((mut stream, _)) = listener.accept() {
                let mut request = [0u8; 2048];
                let read = stream.read(&mut request).unwrap_or(0);
                let _ = seen.send(String::from_utf8_lossy(&request[..read]).into_owned());
                let _ = stream.write_all(&response);
            }
        });
        (origin, heard)
    }

    #[test]
    fn a_cover_request_names_only_formats_the_decoder_reads() {
        let client = super::super::client(ProbePolicy::Local).unwrap();
        let jpeg = encoded(64, 64, image::ImageFormat::Jpeg);
        let (origin, heard) = serve_once_seeing(ok("image/jpeg", &jpeg));
        let (_, _, outcome) = run(fetch_cover(
            &client,
            ProbePolicy::Local,
            &format!("{origin}/cover.jpg"),
        ));
        assert_eq!(outcome, ProbeOutcome::Found);
        let head = heard.recv().unwrap().to_ascii_lowercase();
        let accept = head
            .lines()
            .find_map(|line| line.strip_prefix("accept:"))
            .expect("an Accept header");
        assert!(accept.contains("image/jpeg") && accept.contains("image/png"));
        assert!(!accept.contains("avif") && !accept.contains("*/*"));
    }

    fn ok(content_type: &str, body: &[u8]) -> Vec<u8> {
        let mut response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: {content_type}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        )
        .into_bytes();
        response.extend_from_slice(body);
        response
    }

    #[test]
    fn a_served_jpeg_is_fetched_and_a_page_or_oversized_body_is_not_a_cover() {
        let client = super::super::client(ProbePolicy::Local).unwrap();
        let jpeg = encoded(300, 200, image::ImageFormat::Jpeg);
        let origin = serve_once(ok("image/jpeg", &jpeg));
        let (rgba, bytes, outcome) = run(fetch_cover(
            &client,
            ProbePolicy::Local,
            &format!("{origin}/cover.jpg"),
        ));
        assert_eq!(outcome, ProbeOutcome::Found);
        assert_eq!(bytes, jpeg.len());
        assert_eq!(rgba.map(|rgba| rgba.len()), Some(MEDIA_COVER_BYTES));
        let origin = serve_once(ok("text/html", b"<html></html>"));
        let (rgba, _, outcome) = run(fetch_cover(
            &client,
            ProbePolicy::Local,
            &format!("{origin}/cover.jpg"),
        ));
        assert!(rgba.is_none());
        assert_eq!(outcome, ProbeOutcome::NotAnImage);
        let origin = serve_once(ok("image/jpeg", &vec![0; MAX_COVER_BYTES + 1]));
        let (rgba, _, outcome) = run(fetch_cover(
            &client,
            ProbePolicy::Local,
            &format!("{origin}/cover.jpg"),
        ));
        assert!(rgba.is_none());
        assert_eq!(outcome, ProbeOutcome::TooLarge);
    }
}
