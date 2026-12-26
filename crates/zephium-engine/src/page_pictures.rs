//! Fork (T-1231): the pictures of a page's article for Reader view. One closed
//! script lists the page's texts and pictures in reading order; the bytes are
//! the ones the page has already loaded, taken from the engine, so nothing is
//! requested from a website. Every answer is hostile page data under fixed
//! ceilings; the shell decodes the bytes and draws them anew.

use serde_json::Value;

/// Most pictures taken from one page.
pub const MAX_PICTURES: usize = 16;
/// Longest base64 text of one picture, and of all of them together.
pub const MAX_PICTURE_BASE64: usize = 8 * 1_024 * 1_024;
pub const MAX_PICTURES_BASE64: usize = 24 * 1_024 * 1_024;
const MAX_ITEMS: usize = 3_000;
const MAX_TEXT_CHARS: usize = 160;
const MAX_WORDS_CHARS: usize = 300;
const MAX_ADDRESS_BYTES: usize = 4 * 1_024;

/// One picture of the page.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct PagePicture {
    /// The page's own words for it.
    pub alt: String,
    pub caption: String,
    /// The file as the page loaded it, in base64; none when it is not at hand.
    pub base64: Option<String>,
}

/// The page in reading order: the start of each text, and the pictures.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PageItem {
    Text(String),
    Picture(PagePicture),
}

/// Lists texts as strings and pictures as `[address, alt, caption]`.
pub(crate) const SCRIPT: &str = r#"(() => {
  const clean = (text, most) =>
    (text || "").slice(0, 4000).replace(/\[\s*\d{1,3}\s*\]/g, " ").replace(/\s+/g, " ").trim().slice(0, most);
  const around = "nav,footer,aside,[role=navigation],[role=contentinfo],[role=complementary],[role=banner],[aria-hidden=true],.infobox,.navbox,.references,.reflist,.catlinks";
  const out = [];
  const seen = new Set();
  let looked = 0;
  for (const el of document.querySelectorAll("h1,h2,h3,h4,h5,h6,p,li,blockquote,td,img")) {
    if (++looked > 20000 || out.length >= 3000) break;
    if (el.closest(around)) continue;
    if (el.localName !== "img") {
      const text = clean(el.textContent, 160);
      if (text && (el.localName !== "td" || text.length >= 40)) out.push(text);
      continue;
    }
    if (seen.size >= 16 || !el.complete || el.naturalWidth < 120 || el.naturalHeight < 80) continue;
    const src = el.currentSrc || "";
    if (!/^https?:/i.test(src) || src.length > 4096 || seen.has(src)) continue;
    seen.add(src);
    out.push([src, clean(el.alt, 300), clean(el.closest("figure")?.querySelector("figcaption")?.textContent, 300)]);
  }
  return out;
})()"#;

fn words(value: &Value, most: usize) -> Option<String> {
    Some(value.as_str()?.chars().take(most).collect())
}

/// The listed items, and for each picture its place in them and its address.
pub(crate) fn parse(answer: &Value) -> (Vec<PageItem>, Vec<(usize, String)>) {
    let mut items = Vec::new();
    let mut wanted = Vec::new();
    for entry in answer.as_array().into_iter().flatten().take(MAX_ITEMS) {
        if let Some(text) = words(entry, MAX_TEXT_CHARS) {
            items.push(PageItem::Text(text));
            continue;
        }
        let Some([src, alt, caption]) = entry.as_array().map(Vec::as_slice) else {
            continue;
        };
        let address = src
            .as_str()
            .filter(|src| src.len() <= MAX_ADDRESS_BYTES)
            .filter(|src| {
                url::Url::parse(src).is_ok_and(|url| matches!(url.scheme(), "http" | "https"))
            });
        let (Some(address), Some(alt), Some(caption)) = (
            address,
            words(alt, MAX_WORDS_CHARS),
            words(caption, MAX_WORDS_CHARS),
        ) else {
            continue;
        };
        if wanted.len() >= MAX_PICTURES {
            continue;
        }
        wanted.push((items.len(), address.to_owned()));
        items.push(PageItem::Picture(PagePicture {
            alt,
            caption,
            base64: None,
        }));
    }
    (items, wanted)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn texts_and_pictures_keep_their_order() {
        let (items, wanted) = parse(&json!([
            "Title",
            ["https://example.org/a.jpg", "A cat", "The cat"],
            "Next"
        ]));
        assert_eq!(items.len(), 3);
        assert_eq!(items[0], PageItem::Text("Title".into()));
        assert_eq!(wanted, [(1, "https://example.org/a.jpg".to_owned())]);
        assert!(
            matches!(&items[1], PageItem::Picture(p) if p.alt == "A cat" && p.base64.is_none())
        );
    }

    #[test]
    fn what_is_not_a_picture_of_the_web_is_left_out() {
        for bad in [
            json!(null),
            json!({"a": 1}),
            json!([["file:///c:/x.png", "", ""]]),
            json!([["javascript:alert(1)", "", ""]]),
            json!([["https://example.org/a.png", 4, ""]]),
            json!([["https://example.org/a.png"]]),
            json!([[format!("https://example.org/{}", "a".repeat(5_000)), "", ""]]),
        ] {
            assert_eq!(parse(&bad), (Vec::new(), Vec::new()), "{bad}");
        }
    }

    #[test]
    fn the_answer_is_bounded() {
        let pictures: Vec<_> = (0..40)
            .map(|n| json!([format!("https://example.org/{n}.png"), "é".repeat(900), ""]))
            .collect();
        let (items, wanted) = parse(&json!(pictures));
        assert_eq!((items.len(), wanted.len()), (MAX_PICTURES, MAX_PICTURES));
        assert!(matches!(&items[0], PageItem::Picture(p) if p.alt.chars().count() == 300));
        let texts = vec![json!("x".repeat(500)); 5_000];
        let (items, _) = parse(&json!(texts));
        assert_eq!(items.len(), MAX_ITEMS);
        assert_eq!(items[0], PageItem::Text("x".repeat(160)));
    }
}
