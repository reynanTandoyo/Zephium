//! Fork (T-987, DEC-106): which page videos get a Save video button. The page
//! reports; this decides.
//!
//! The page's report is untrusted data. Only one plain https file (mp4, webm
//! or m4v) qualifies: never a blob, a MediaSource, a streaming manifest, a
//! copy-protected (EME) video, or a video on or from a big platform's own
//! hosts.

use std::fmt;

use crate::downloads::safe_filename;

/// Longest video address accepted, in bytes.
pub const MAX_VIDEO_URL_BYTES: usize = 8192;
/// Longest page report accepted, in bytes.
pub const MAX_VIDEO_REPORT_BYTES: usize = 9000;

/// Hosts whose videos never get the button, whether the page or the video's
/// address names them. An entry also matches its subdomains.
pub const STREAMING_HOSTS: &[&str] = &[
    "youtube.com",
    "youtu.be",
    "youtube-nocookie.com",
    "googlevideo.com",
    "twitch.tv",
    "ttvnw.net",
    "vimeo.com",
    "vimeocdn.com",
    "reddit.com",
    "redd.it",
    "redditmedia.com",
    "facebook.com",
    "fbcdn.net",
    "instagram.com",
    "cdninstagram.com",
    "netflix.com",
    "nflxvideo.net",
    "disneyplus.com",
    "disney-plus.net",
    "dssott.com",
    "bamgrid.com",
    "spotify.com",
    "scdn.co",
    "spotifycdn.com",
];

/// Whether `host` is one of `STREAMING_HOSTS` or a subdomain of one, ignoring
/// ASCII case and a trailing dot.
pub fn streaming_host(host: &str) -> bool {
    let host = host.strip_suffix('.').unwrap_or(host).as_bytes();
    STREAMING_HOSTS.iter().any(|entry| {
        let entry = entry.as_bytes();
        match host.len().checked_sub(entry.len()) {
            Some(0) => host.eq_ignore_ascii_case(entry),
            Some(start) => host[start..].eq_ignore_ascii_case(entry) && host[start - 1] == b'.',
            None => false,
        }
    })
}

/// A video the page offered for a click, as the page reported it.
#[derive(Clone, PartialEq, Eq)]
pub struct VideoClick {
    /// The address the page played from.
    pub url: String,
    /// The page plays it through MediaSource.
    pub media_source: bool,
    /// The page plays it through encrypted media (EME).
    pub encrypted: bool,
}

impl fmt::Debug for VideoClick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VideoClick")
            .field("media_source", &self.media_source)
            .field("encrypted", &self.encrypted)
            .finish_non_exhaustive()
    }
}

/// Reads the page's report `{"u": address, "m": media source, "e": encrypted}`.
/// Page script wrote it, so anything else (extra keys, other types, oversize
/// input, not JSON) is refused whole.
pub fn parse_video_click(json: &str) -> Option<VideoClick> {
    #[derive(serde::Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Wire {
        u: String,
        m: bool,
        e: bool,
    }
    if json.len() > MAX_VIDEO_REPORT_BYTES {
        return None;
    }
    let wire: Wire = serde_json::from_str(json).ok()?;
    Some(VideoClick {
        url: wire.u,
        media_source: wire.m,
        encrypted: wire.e,
    })
}

/// Why a video does not get the Save video button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum VideoRefusal {
    /// Not a readable address, or one with credentials or no host.
    Malformed,
    /// Not https (http, data, file and the rest).
    NotHttps,
    /// Streamed: blob, MediaSource, HLS or DASH.
    Streamed,
    /// Copy-protected (EME).
    Protected,
    /// On or from a big platform.
    Platform,
    /// Not a plain mp4, webm or m4v file.
    Kind,
    /// Longer than `MAX_VIDEO_URL_BYTES`.
    TooLong,
}

impl VideoRefusal {
    /// The reason as a short stable word, for diagnostics.
    pub fn name(self) -> &'static str {
        match self {
            Self::Malformed => "malformed",
            Self::NotHttps => "not-https",
            Self::Streamed => "streamed",
            Self::Protected => "protected",
            Self::Platform => "platform",
            Self::Kind => "kind",
            Self::TooLong => "too-long",
        }
    }
}

/// The video's address to save, re-serialised, when the page and the video
/// qualify; otherwise the first reason it does not.
pub fn savable_video_url(page_url: &str, click: &VideoClick) -> Result<String, VideoRefusal> {
    if click.media_source {
        return Err(VideoRefusal::Streamed);
    }
    if click.encrypted {
        return Err(VideoRefusal::Protected);
    }
    if click.url.len() > MAX_VIDEO_URL_BYTES {
        return Err(VideoRefusal::TooLong);
    }
    let page = url::Url::parse(page_url).map_err(|_| VideoRefusal::Malformed)?;
    let page_host = match page.host_str() {
        Some(host) if matches!(page.scheme(), "http" | "https") => host,
        _ => return Err(VideoRefusal::Malformed),
    };
    let video = url::Url::parse(&click.url).map_err(|_| VideoRefusal::Malformed)?;
    match video.scheme() {
        "https" => {}
        "blob" => return Err(VideoRefusal::Streamed),
        _ => return Err(VideoRefusal::NotHttps),
    }
    let video_host = match video.host_str() {
        Some(host) if video.username().is_empty() && video.password().is_none() => host,
        _ => return Err(VideoRefusal::Malformed),
    };
    let path = video.path().to_ascii_lowercase();
    if path.ends_with(".m3u8") || path.ends_with(".mpd") {
        return Err(VideoRefusal::Streamed);
    }
    if !has_video_extension(&path) {
        return Err(VideoRefusal::Kind);
    }
    if streaming_host(page_host) || streaming_host(video_host) {
        return Err(VideoRefusal::Platform);
    }
    Ok(video.to_string())
}

/// The file name to save a video under: its last path segment, when that is
/// a plain mp4, webm or m4v name; otherwise `video.mp4`.
pub fn video_filename(url: &str) -> String {
    let leaf = url::Url::parse(url)
        .ok()
        .and_then(|parsed| {
            parsed
                .path_segments()?
                .rev()
                .find(|segment| !segment.is_empty())
                .map(percent_decode)
        })
        .unwrap_or_default();
    let name = safe_filename(&leaf);
    if has_video_extension(&name) {
        name
    } else {
        "video.mp4".to_owned()
    }
}

fn has_video_extension(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".mp4", ".webm", ".m4v"]
        .iter()
        .any(|extension| lower.ends_with(extension))
}

/// Decodes `%XX` escapes; a malformed escape is kept as written.
fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = match &bytes[index..] {
            [b'%', high, low, ..] => hex_value(*high)
                .zip(hex_value(*low))
                .map(|(high, low)| high * 16 + low),
            _ => None,
        };
        match escaped {
            Some(byte) => {
                out.push(byte);
                index += 3;
            }
            None => {
                out.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_value(byte: u8) -> Option<u8> {
    (byte as char).to_digit(16).map(|digit| digit as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: &str = "https://example.com/watch";
    const MP4: &str = "https://cdn.example.com/media/clip.mp4";

    fn click(url: &str) -> VideoClick {
        VideoClick {
            url: url.to_owned(),
            media_source: false,
            encrypted: false,
        }
    }

    fn refusal(page: &str, click: &VideoClick) -> VideoRefusal {
        savable_video_url(page, click).expect_err("the video should be refused")
    }

    #[test]
    fn video_save_plain_https_file_on_example_com_passes() {
        assert_eq!(savable_video_url(PAGE, &click(MP4)), Ok(MP4.to_owned()));
        for extension in ["webm", "m4v"] {
            let url = format!("https://cdn.example.com/clip.{extension}");
            assert_eq!(savable_video_url(PAGE, &click(&url)), Ok(url));
        }
    }

    #[test]
    fn video_save_returns_the_address_re_serialised() {
        assert_eq!(
            savable_video_url(PAGE, &click("HTTPS://CDN.Example.com/media/clip.mp4")),
            Ok("https://cdn.example.com/media/clip.mp4".to_owned())
        );
    }

    #[test]
    fn video_save_refuses_media_source_and_encrypted_videos() {
        let mut media = click(MP4);
        media.media_source = true;
        assert_eq!(refusal(PAGE, &media), VideoRefusal::Streamed);

        let mut protected = click(MP4);
        protected.encrypted = true;
        assert_eq!(refusal(PAGE, &protected), VideoRefusal::Protected);

        // MediaSource wins over EME when both are reported.
        media.encrypted = true;
        assert_eq!(refusal(PAGE, &media), VideoRefusal::Streamed);
    }

    #[test]
    fn video_save_refuses_blob_urls_as_streamed() {
        assert_eq!(
            refusal(PAGE, &click("blob:https://example.com/3f2a9c")),
            VideoRefusal::Streamed
        );
    }

    #[test]
    fn video_save_refuses_non_https_addresses() {
        for url in [
            "http://cdn.example.com/clip.mp4",
            "data:video/mp4;base64,AAAA",
            "file:///C:/clip.mp4",
        ] {
            assert_eq!(refusal(PAGE, &click(url)), VideoRefusal::NotHttps, "{url}");
        }
    }

    #[test]
    fn video_save_refuses_streaming_manifests() {
        for url in [
            "https://cdn.example.com/live/index.m3u8",
            "https://cdn.example.com/dash/manifest.MPD",
            "https://cdn.example.com/live/index.M3U8?token=1",
        ] {
            assert_eq!(refusal(PAGE, &click(url)), VideoRefusal::Streamed, "{url}");
        }
    }

    #[test]
    fn video_save_refuses_other_kinds_of_file() {
        for url in [
            "https://cdn.example.com/clip.mov",
            "https://cdn.example.com/setup.exe",
            "https://example.com/watch",
            "https://cdn.example.com/",
        ] {
            assert_eq!(refusal(PAGE, &click(url)), VideoRefusal::Kind, "{url}");
        }
    }

    #[test]
    fn video_save_refuses_credentials_and_unreadable_addresses_as_malformed() {
        for url in [
            "https://user:pass@cdn.example.com/clip.mp4",
            "https://user@cdn.example.com/clip.mp4",
            "not a url",
        ] {
            assert_eq!(refusal(PAGE, &click(url)), VideoRefusal::Malformed, "{url}");
        }
        for page in ["not a page", "ftp://example.com/", "file:///C:/index.html"] {
            assert_eq!(
                refusal(page, &click(MP4)),
                VideoRefusal::Malformed,
                "{page}"
            );
        }
    }

    #[test]
    fn video_save_refuses_big_platform_pages_and_hosts() {
        for page in [
            "https://www.youtube.com/watch?v=abc",
            "https://m.facebook.com/watch",
            "https://www.netflix.com/title/1",
        ] {
            assert_eq!(refusal(page, &click(MP4)), VideoRefusal::Platform, "{page}");
        }
        for url in [
            "https://xyz.googlevideo.com/videoplayback.mp4",
            "https://cdn.vimeocdn.com/clip.mp4",
            "https://YouTu.Be/clip.mp4",
        ] {
            assert_eq!(refusal(PAGE, &click(url)), VideoRefusal::Platform, "{url}");
        }
    }

    #[test]
    fn video_save_allows_lookalike_hosts() {
        for page in [
            "https://notyoutube.com/",
            "https://youtube.com.example.org/",
        ] {
            assert!(savable_video_url(page, &click(MP4)).is_ok(), "{page}");
        }
        assert!(savable_video_url(PAGE, &click("https://fakegooglevideo.com/clip.mp4")).is_ok());
    }

    #[test]
    fn video_save_refuses_an_address_longer_than_the_limit_as_too_long() {
        let long = format!("https://example.com/{}.mp4", "a".repeat(9 * 1024));
        assert_eq!(refusal(PAGE, &click(&long)), VideoRefusal::TooLong);
    }

    #[test]
    fn video_save_refusal_names_are_stable() {
        let names = [
            VideoRefusal::Malformed,
            VideoRefusal::NotHttps,
            VideoRefusal::Streamed,
            VideoRefusal::Protected,
            VideoRefusal::Platform,
            VideoRefusal::Kind,
            VideoRefusal::TooLong,
        ]
        .map(VideoRefusal::name);
        assert_eq!(
            names,
            [
                "malformed",
                "not-https",
                "streamed",
                "protected",
                "platform",
                "kind",
                "too-long",
            ]
        );
    }

    #[test]
    fn video_save_streaming_host_matches_domains_not_suffixes() {
        for host in ["youtube.com", "YouTube.COM", "www.youtu.be", "youtube.com."] {
            assert!(streaming_host(host), "{host}");
        }
        for host in ["notyoutube.com", "youtube.com.example", "", "example.com"] {
            assert!(!streaming_host(host), "{host}");
        }
    }

    #[test]
    fn video_save_parse_accepts_the_exact_report_shape() {
        assert_eq!(
            parse_video_click(r#"{"u":"https://example.com/a.mp4","m":false,"e":true}"#),
            Some(VideoClick {
                url: "https://example.com/a.mp4".to_owned(),
                media_source: false,
                encrypted: true,
            })
        );
    }

    #[test]
    fn video_save_parse_refuses_any_other_report() {
        let padded = format!(
            r#"{{"u":"{}","m":false,"e":false}}"#,
            "a".repeat(MAX_VIDEO_REPORT_BYTES)
        );
        for json in [
            r#"{"u":"https://example.com/a.mp4","m":false,"e":false,"x":1}"#,
            r#"{"u":1,"m":false,"e":false}"#,
            r#"{"u":"https://example.com/a.mp4","m":"false","e":false}"#,
            r#"{"u":"https://example.com/a.mp4","m":0,"e":false}"#,
            r#"{"u":"https://example.com/a.mp4","m":false}"#,
            r#"{"u":"https://example.com/a.mp4","m":false,"e":false} x"#,
            r#"{"u":"https://example.com/a.mp4","m":false,"e":false}{}"#,
            "[]",
            "",
            "not json",
            padded.as_str(),
        ] {
            assert_eq!(parse_video_click(json), None, "{json:.60}");
        }
    }

    #[test]
    fn video_save_debug_output_hides_the_address() {
        let secret = click("https://cdn.example.com/private-token-123.mp4");
        let text = format!("{secret:?}");
        assert!(!text.contains("private-token"), "{text}");
        assert!(text.contains("media_source"), "{text}");
    }

    #[test]
    fn video_save_filename_is_the_last_plain_segment() {
        assert_eq!(
            video_filename("https://cdn.example.com/media/clip%20one.mp4"),
            "clip one.mp4"
        );
        assert_eq!(
            video_filename("https://cdn.example.com/videos/clip.webm/"),
            "clip.webm"
        );
        assert_eq!(
            video_filename("https://cdn.example.com/CLIP.MP4"),
            "CLIP.MP4"
        );
        assert_eq!(
            video_filename("https://cdn.example.com/a%3Ab.mp4"),
            "a_b.mp4"
        );
        assert_eq!(
            video_filename("https://cdn.example.com/100%25%zz.mp4"),
            "100%%zz.mp4"
        );
    }

    #[test]
    fn video_save_filename_falls_back_to_video_mp4() {
        for url in [
            "https://cdn.example.com/setup.exe",
            "https://cdn.example.com/",
            "https://cdn.example.com/a/../../etc",
            "not a url",
        ] {
            assert_eq!(video_filename(url), "video.mp4", "{url}");
        }
    }

    #[test]
    fn video_save_filename_never_keeps_a_path() {
        assert_eq!(
            video_filename("https://cdn.example.com/..%2F..%2Fsecret.m4v"),
            "secret.m4v"
        );
    }
}
