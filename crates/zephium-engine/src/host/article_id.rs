//! Fork (T-1550): the article number (DOI) of a research page. One fixed script
//! reads three kinds of meta tag and the page's own address, nothing else. The
//! answer is hostile page data: it is bounded, checked here and bound to the
//! committed navigation it was read from.

/// Longest article number accepted, in bytes.
pub const MAX_ARTICLE_ID_BYTES: usize = 200;
/// Longest answer from the page accepted, in bytes.
const MAX_WIRE_BYTES: usize = 64 * 1_024;
/// Most values looked at; the script sends no more.
const MAX_VALUES: usize = 24;

/// The meta tags that name an article, most trusted first.
const NAMES: [&str; 3] = ["citation_doi", "prism.doi", "dc.identifier"];

/// Reads the meta tags of `NAMES` and the page address. Fixed text.
#[cfg(any(target_os = "windows", test))]
const SCRIPT: &str = r#"(() => {
  try {
    const names = ["citation_doi", "prism.doi", "dc.identifier"];
    const values = [];
    const tags = document.querySelectorAll("meta[name]");
    for (let i = 0; i < tags.length && i < 2000 && values.length < 24; i++) {
      const name = String(tags[i].getAttribute("name")).toLowerCase();
      const value = String(tags[i].getAttribute("content") || "");
      if (names.includes(name) && value.length <= 400) values.push([name, value]);
    }
    const address = String(location.href);
    return JSON.stringify([values, address.length <= 8192 ? address : ""]);
  } catch {
    return "";
  }
})()"#;

/// Why no answer could be read.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArticleIdFailure {
    /// The tab navigated or closed.
    PageChanged,
    /// The page could not be scripted or its answer was refused.
    Unavailable,
}

/// A checked article number, for example `10.1038/nature12373`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArticleId(String);

impl ArticleId {
    /// Accepts `10.`, 4 to 9 digits, a slash and a rest without spaces or
    /// control characters, at most [`MAX_ARTICLE_ID_BYTES`] in all.
    pub fn parse(text: &str) -> Option<Self> {
        if text.len() > MAX_ARTICLE_ID_BYTES
            || text.chars().any(|c| c.is_control() || c.is_whitespace())
        {
            return None;
        }
        let (registrant, rest) = text.strip_prefix("10.")?.split_once('/')?;
        let digits = registrant.bytes().all(|b| b.is_ascii_digit());
        (digits && (4..=9).contains(&registrant.len()) && !rest.is_empty())
            .then(|| Self(text.to_owned()))
    }

    /// The number percent-encoded as one part of a web address.
    pub fn encoded(&self) -> String {
        use std::fmt::Write;
        let mut out = String::with_capacity(self.0.len());
        for byte in self.0.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                out.push(char::from(byte));
            } else {
                let _ = write!(out, "%{byte:02X}");
            }
        }
        out
    }
}

/// What an article page said about itself.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArticlePage {
    /// `None` when the page names no valid article number.
    pub article: Option<ArticleId>,
    /// The page's address; empty when it was too long.
    pub address: String,
}

/// Called once with the answer or why there is none.
pub type ArticlePageDone = Box<dyn FnOnce(Result<ArticlePage, ArticleIdFailure>) + Send>;

/// The tags as name and content, then the page address.
type Wire = (Vec<(String, String)>, String);

/// Decodes the script's raw answer, a JSON string that holds JSON.
fn parse_page(raw: &str) -> Option<ArticlePage> {
    if raw.len() > MAX_WIRE_BYTES {
        return None;
    }
    let text: String = serde_json::from_str(raw).ok()?;
    let (values, address): Wire = serde_json::from_str(&text).ok()?;
    if values.len() > MAX_VALUES {
        return None;
    }
    let article = NAMES
        .iter()
        .flat_map(|name| values.iter().filter(move |(own, _)| own == name))
        .find_map(|(_, value)| from_tag(value))
        .or_else(|| from_address(&address));
    Some(ArticlePage { article, address })
}

/// The number in a tag: bare, after `doi:`, or as a doi.org address.
fn from_tag(value: &str) -> Option<ArticleId> {
    let value = value.trim();
    let bare = ["urn:doi:", "info:doi/", "doi:"]
        .iter()
        .find_map(|prefix| {
            value
                .get(..prefix.len())
                .filter(|start| start.eq_ignore_ascii_case(prefix))
                .map(|_| value[prefix.len()..].trim_start())
        })
        .unwrap_or(value);
    ArticleId::parse(bare).or_else(|| from_address(bare))
}

/// The number after a `doi.org/` in a web address, percent-decoded.
fn from_address(address: &str) -> Option<ArticleId> {
    const HOST: &str = "doi.org";
    // ASCII lower case keeps every byte position.
    let start = address.to_ascii_lowercase().find(HOST)? + HOST.len();
    let rest = address[start..].split(['?', '#', '&']).next()?;
    ArticleId::parse(percent_decoded(rest)?.strip_prefix('/')?)
}

fn percent_decoded(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = char::from(bytes.next()?).to_digit(16)?;
            let low = char::from(bytes.next()?).to_digit(16)?;
            out.push(u8::try_from(high * 16 + low).ok()?);
        } else {
            out.push(byte);
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(target_os = "windows")]
impl super::EngineHost {
    /// Reads the article number of `id`'s committed document. A page that
    /// navigated while the script ran answers `PageChanged`.
    pub(crate) fn article_page(&mut self, id: zephium_core::ids::ItemId, done: ArticlePageDone) {
        let Some(view) = self.views.get(&id) else {
            return done(Err(ArticleIdFailure::PageChanged));
        };
        let Some(committed) = view.navigation.current_committed() else {
            return done(Err(ArticleIdFailure::PageChanged));
        };
        let navigation = view.navigation.clone();
        let done = std::sync::Arc::new(std::sync::Mutex::new(Some(done)));
        let on_result = done.clone();
        let started = view.evaluate_script_with_callback(SCRIPT, move |result| {
            let answer = if navigation.is_current(committed) {
                parse_page(&result).ok_or(ArticleIdFailure::Unavailable)
            } else {
                Err(ArticleIdFailure::PageChanged)
            };
            if let Some(done) = on_result.lock().ok().and_then(|mut done| done.take()) {
                done(answer);
            }
        });
        if started.is_err() {
            if let Some(done) = done.lock().ok().and_then(|mut done| done.take()) {
                done(Err(ArticleIdFailure::Unavailable));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(values: &[(&str, &str)], address: &str) -> Option<ArticlePage> {
        let inner = serde_json::json!([values, address]).to_string();
        parse_page(&serde_json::to_string(&inner).unwrap())
    }

    fn article(values: &[(&str, &str)], address: &str) -> Option<String> {
        page(values, address).unwrap().article.map(|id| id.0)
    }

    #[test]
    fn good_and_bad_article_numbers() {
        for good in [
            "10.1038/nature12373",
            "10.1016/S0140-6736(05)67889-0",
            "10.123456789/a/b",
        ] {
            assert!(ArticleId::parse(good).is_some(), "{good}");
        }
        for bad in [
            "",
            "10.",
            "10.123/a",
            "10.1234567890/a",
            "10.12a4/a",
            "10.1234",
            "10.1234/",
            "11.1234/a",
            "10.1234/a b",
            "10.1234/a\n",
            "10.1234/a\u{0}",
            "978-3-16-148410-0",
        ] {
            assert!(ArticleId::parse(bad).is_none(), "{bad:?}");
        }
        let longest = format!("10.1234/{}", "a".repeat(MAX_ARTICLE_ID_BYTES - 8));
        assert!(ArticleId::parse(&longest).is_some());
        assert!(ArticleId::parse(&format!("{longest}a")).is_none());
    }

    #[test]
    fn the_number_is_one_encoded_part_of_an_address() {
        let encoded = |text| ArticleId::parse(text).unwrap().encoded();
        assert_eq!(
            encoded("10.1234/a?b#c&d%/.."),
            "10.1234%2Fa%3Fb%23c%26d%25%2F.."
        );
        assert_eq!(encoded("10.1234/é"), "10.1234%2F%C3%A9");
    }

    #[test]
    fn tags_are_read_in_order_and_other_identifiers_are_skipped() {
        let own = "https://journal.example/a";
        assert_eq!(
            article(
                &[
                    ("dc.identifier", "10.1111/third"),
                    ("prism.doi", "10.1111/second"),
                    ("citation_doi", "not a number"),
                ],
                own
            )
            .as_deref(),
            Some("10.1111/second")
        );
        for value in [
            " 10.1111/x ",
            "doi:10.1111/x",
            "DOI: 10.1111/x",
            "info:doi/10.1111/x",
            "https://doi.org/10.1111/x",
            "http://dx.doi.org/10.1111%2Fx",
        ] {
            assert_eq!(
                article(&[("citation_doi", value)], own).as_deref(),
                Some("10.1111/x"),
                "{value}"
            );
        }
        assert_eq!(article(&[("dc.identifier", "ISBN 123é")], own), None);
        assert_eq!(article(&[("description", "10.1111/x")], own), None);
    }

    #[test]
    fn a_doi_address_names_the_article() {
        for address in [
            "https://doi.org/10.1111/x?from=a#top",
            "https://proxy.example/login?url=https%3A%2F%2Fdoi.org%2F10.1111%2Fx&b=1",
        ] {
            assert_eq!(article(&[], address).as_deref(), Some("10.1111/x"));
        }
        for address in [
            "",
            "https://doi.org/",
            "https://doi.org/%zz",
            "https://doi.org/10.1111/%",
        ] {
            assert_eq!(article(&[], address), None, "{address}");
        }
    }

    #[test]
    fn a_broken_or_too_large_answer_is_refused() {
        for raw in ["", "null", "\"\"", "\"{}\"", "{}"] {
            assert!(parse_page(raw).is_none(), "{raw}");
        }
        assert!(page(&[], &"a".repeat(MAX_WIRE_BYTES)).is_none());
        assert!(page(&[("citation_doi", "10.1111/x"); MAX_VALUES + 1], "").is_none());
    }

    #[test]
    fn the_script_reads_the_same_tags() {
        for name in NAMES {
            assert!(SCRIPT.contains(&format!("\"{name}\"")));
        }
    }
}
