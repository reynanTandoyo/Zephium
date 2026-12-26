//! Fork (T-1244): the text of a page's article for Reader view, whole. The
//! page read made for the assistant keeps only what fits a model's budget and
//! counts every link, so a long article ended after a few paragraphs. One
//! closed script lists the article's blocks with their links; the answer is
//! hostile page data under fixed ceilings and is only ever shown as text.

use serde_json::Value;

/// Most blocks of one article. The frame says when an article has more.
pub const MAX_BLOCKS: usize = 3_000;
const MAX_BLOCK_CHARS: usize = 12_000;
const MAX_TEXT_BYTES: usize = 3 * 1_024 * 1_024;
const MAX_LINKS: usize = 200;
const MAX_LABEL_CHARS: usize = 400;
const MAX_ADDRESS_BYTES: usize = 2 * 1_024;

/// What a block is.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ArticleBlockKind {
    /// A heading of the given level.
    Heading(u8),
    Paragraph,
    ListItem,
    Quote,
}

/// One block of the article: its text and the links that stand in it, in
/// order, each with its words as they are in the text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ArticleBlock {
    pub kind: ArticleBlockKind,
    pub text: String,
    /// `http` or `https`, without user information.
    pub links: Vec<(String, String)>,
}

/// Lists blocks as `[kind, text, [[label, address], ...]]`, `kind` being a
/// heading's level, `p`, `li` or `q`.
pub(crate) const SCRIPT: &str = r#"(() => {
  const outside = "nav,footer,aside,form,button,dialog,figure,noscript,[role=navigation],[role=contentinfo],[role=complementary],[role=banner],[role=search],[role=dialog],[role=doc-endnotes],[aria-hidden=true],[hidden],.references,.reflist,.navbox,.toc,.catlinks,.infobox";
  const dropped = "script,style,noscript,template,svg,button,sup.reference,.mw-editsection,.noprint,[aria-hidden=true],[hidden]";
  const wanted = "h1,h2,h3,h4,h5,h6,p,li,blockquote,dd,dt,pre,td";
  const squeeze = (text) => text.replace(/\s+/g, " ");
  const length = (root) => {
    let sum = 0;
    for (const p of root.querySelectorAll("p")) if (!p.closest(outside)) sum += p.textContent.length;
    return sum;
  };
  const main = document.querySelector("main,[role=main]") || document.body;
  if (!main) return [];
  const whole = length(main);
  // One article holding most of the text is the article; a page of many is read whole.
  let root = main;
  for (const article of [...document.querySelectorAll("article")].slice(0, 200)) {
    if (length(article) >= whole * 0.6 && (root === main || root.contains(article))) root = article;
  }
  const read = (el, links, list) => {
    let text = "";
    for (const node of el.childNodes) {
      if (node.nodeType === 3) { text += node.data; continue; }
      if (node.nodeType !== 1 || node.matches(dropped) || (list && node.matches("ul,ol,table,blockquote"))) continue;
      if (node.localName === "br") { text += "\u0001"; continue; }
      const inner = read(node, links, list);
      if (node.localName === "a" && links.length < 200) {
        const label = squeeze(inner.replace(/\u0001/g, " ")).trim();
        if (label && /^https?:/i.test(node.href)) links.push([label.slice(0, 400), node.href]);
      }
      text += inner;
    }
    return text;
  };
  const out = [];
  let looked = 0, size = 0;
  const title = root !== document.body && !root.querySelector("h1") ? [...document.querySelectorAll("h1")].slice(0, 1) : [];
  for (const el of [...title, ...root.querySelectorAll(wanted)]) {
    if (++looked > 40000 || out.length >= 3000 || size > 3000000) break;
    if (el.closest(outside) || el.checkVisibility?.() === false) continue;
    const name = el.localName;
    if (name !== "li" && !/^h\d$/.test(name) && el.parentElement.closest("li,pre")) continue;
    if (/^(blockquote|td|dd)$/.test(name) && el.querySelector("p,li,h2,h3,table")) continue;
    if (name === "li" && !el.closest("ul,ol")) continue;
    const links = [];
    // Two line breaks are how old pages part their paragraphs.
    const parts = read(el, links, name === "li" || name === "td").split(/(?:\s*\u0001\s*){2,}/);
    const kind = /^h\d$/.test(name) ? Number(name[1]) : name === "li" ? "li" : name === "blockquote" || el.closest("blockquote") ? "q" : "p";
    for (const part of parts) {
      const text = squeeze(part.replace(/\u0001/g, " ")).trim().slice(0, 12000);
      if (!text || (name === "td" && text.length < 40)) continue;
      const own = [];
      for (let at = 0; links.length; ) {
        const found = text.indexOf(links[0][0], at);
        if (found < 0) break;
        at = found + links[0][0].length;
        own.push(links.shift());
      }
      const linked = own.reduce((sum, link) => sum + link[0].length, 0);
      // A teaser for another page, not a part of this one.
      if (name !== "li" && name !== "h1" && linked >= text.length * 0.9 && text.length < 200) continue;
      size += text.length;
      out.push([kind, text, own]);
    }
  }
  // A heading with nothing under it stood over something left out.
  return out.filter(([kind], at) => {
    if (typeof kind !== "number" || kind === 1) return true;
    const next = out[at + 1];
    return next && (typeof next[0] !== "number" || next[0] > kind);
  }).slice(0, 3000);
})()"#;

fn text(value: &Value, most: usize) -> Option<String> {
    let text: String = value.as_str()?.chars().take(most).collect();
    (!text.trim().is_empty()).then_some(text)
}

fn address(value: &Value) -> Option<String> {
    let address = value.as_str().filter(|a| a.len() <= MAX_ADDRESS_BYTES)?;
    let url = url::Url::parse(address).ok()?;
    let plain = matches!(url.scheme(), "http" | "https")
        && url.username().is_empty()
        && url.password().is_none();
    plain.then(|| url.to_string())
}

/// The blocks of the script's answer, everything malformed left out.
pub(crate) fn parse(answer: &Value) -> Vec<ArticleBlock> {
    let mut blocks = Vec::new();
    let mut room = MAX_TEXT_BYTES;
    for entry in answer.as_array().into_iter().flatten().take(MAX_BLOCKS) {
        let Some([kind, words, links]) = entry.as_array().map(Vec::as_slice) else {
            continue;
        };
        let kind = match (kind.as_u64(), kind.as_str()) {
            (Some(level @ 1..=6), _) => ArticleBlockKind::Heading(level as u8),
            (_, Some("p")) => ArticleBlockKind::Paragraph,
            (_, Some("li")) => ArticleBlockKind::ListItem,
            (_, Some("q")) => ArticleBlockKind::Quote,
            _ => continue,
        };
        let Some(words) = text(words, MAX_BLOCK_CHARS) else {
            continue;
        };
        let Some(left) = room.checked_sub(words.len()) else {
            break;
        };
        room = left;
        let links = links
            .as_array()
            .into_iter()
            .flatten()
            .take(MAX_LINKS)
            .filter_map(|link| {
                let [label, href] = link.as_array()?.as_slice() else {
                    return None;
                };
                Some((text(label, MAX_LABEL_CHARS)?, address(href)?))
            })
            .collect();
        blocks.push(ArticleBlock {
            kind,
            text: words,
            links,
        });
    }
    blocks
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn blocks_keep_their_kind_text_and_links() {
        let blocks = parse(&json!([
            [2, "History", []],
            ["p", "Rome was old.", [["Rome", "https://example.org/rome"]]],
            ["li", "First", []],
            ["q", "Said", []],
        ]));
        let kinds: Vec<_> = blocks.iter().map(|block| block.kind).collect();
        assert_eq!(
            kinds,
            [
                ArticleBlockKind::Heading(2),
                ArticleBlockKind::Paragraph,
                ArticleBlockKind::ListItem,
                ArticleBlockKind::Quote
            ]
        );
        assert_eq!(
            blocks[1].links,
            [("Rome".to_owned(), "https://example.org/rome".to_owned())]
        );
    }

    #[test]
    fn a_thousand_links_do_not_shorten_the_article() {
        let link = json!([["word", "https://example.org/"]]);
        let page: Vec<_> = (0..1_000)
            .map(|n| json!(["p", format!("{n} word"), link]))
            .collect();
        let blocks = parse(&json!(page));
        assert_eq!(blocks.len(), 1_000);
        assert_eq!(blocks[999].text, "999 word");
    }

    #[test]
    fn what_is_malformed_or_unsafe_is_left_out() {
        let blocks = parse(&json!([
            null,
            "text",
            [7, "no such level", []],
            ["p", "   ", []],
            ["p", 4, []],
            ["script", "x", []],
            [
                "p",
                "kept",
                [
                    ["a", "javascript:alert(1)"],
                    ["b", "https://me:pw@example.org/"],
                    ["c", "file:///c:/x"],
                    ["d"],
                    ["e", "https://example.org/e"]
                ]
            ],
        ]));
        assert_eq!(blocks.len(), 1);
        assert_eq!(
            blocks[0].links,
            [("e".to_owned(), "https://example.org/e".to_owned())]
        );
        assert_eq!(parse(&json!({"a": 1})), []);
    }

    #[test]
    fn the_answer_is_bounded() {
        let many = vec![json!(["p", "x", []]); MAX_BLOCKS + 50];
        assert_eq!(parse(&json!(many)).len(), MAX_BLOCKS);
        let long = json!([["p", "é".repeat(MAX_BLOCK_CHARS + 9), []]]);
        assert_eq!(parse(&long)[0].text.chars().count(), MAX_BLOCK_CHARS);
        let heavy = vec![json!(["p", "x".repeat(MAX_BLOCK_CHARS), []]); 600];
        let bytes: usize = parse(&json!(heavy)).iter().map(|b| b.text.len()).sum();
        assert!(bytes <= MAX_TEXT_BYTES);
    }
}
