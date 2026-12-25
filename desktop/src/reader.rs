//! Reader mode (fork T-947): extracts article passages from the active tab via
//! the engine's isolated-world `page_read` API and maps them into plain-text
//! structured blocks. Untrusted page content is never returned as raw HTML.

use super::*;
use serde::{Deserialize, Serialize};
use zephium_engine::page_reader::{PagePassage, PageRole};

const MAX_BLOCKS: usize = 500;
const MIN_READABLE_WORDS: u32 = 60;
const MIN_READABLE_BLOCKS: usize = 2;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReaderBlockKindV1 {
    Heading,
    Paragraph,
    ListItem,
    Quote,
}

/// A piece of a block's text; `href` when it is a link (T-1199).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, specta::Type)]
pub(crate) struct ReaderRunV1 {
    pub(crate) text: String,
    /// The page read's own checked address: `http` or `https`, no user name.
    pub(crate) href: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, specta::Type)]
pub(crate) struct ReaderBlockV1 {
    pub(crate) kind: ReaderBlockKindV1,
    pub(crate) level: u8,
    pub(crate) text: String,
    /// `text` cut into plain and link pieces; joined they are `text` again.
    pub(crate) runs: Vec<ReaderRunV1>,
}

/// The page read joins inline elements with spaces, so `<b>browser</b>, often`
/// arrives as "browser , often". This takes back the spaces no text has, and
/// drops footnote marks such as "[ 1 ]", which lead nowhere here.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_ascii_whitespace() {
        let closes = word.starts_with([',', '.', ';', ':', '!', '?', ')', ']', '”', '’'])
            // " .5" and " ...": a space there is the writer's own.
            && !word
                .chars()
                .nth(1)
                .is_some_and(|next| next.is_ascii_digit() || next == '.');
        if !out.is_empty() && !out.ends_with(['(', '[']) && !closes {
            out.push(' ');
        }
        out.push_str(word);
    }
    without_footnotes(&out)
}

fn without_footnotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('[') {
        let mark = rest[start + 1..]
            .find(']')
            .map(|end| &rest[start + 1..start + 1 + end]);
        let note = mark.is_some_and(|mark| {
            (1..=3).contains(&mark.len()) && mark.bytes().all(|byte| byte.is_ascii_digit())
        });
        if note {
            out.push_str(rest[..start].trim_end());
            rest = &rest[start + 2 + mark.map_or(0, str::len)..];
        } else {
            out.push_str(&rest[..=start]);
            rest = &rest[start + 1..];
        }
    }
    out.push_str(rest);
    out
}

/// Cuts `text` at its links, each looked for after the one before it.
fn runs(text: &str, links: &[(String, String)]) -> Vec<ReaderRunV1> {
    let mut runs = Vec::new();
    let mut rest = text;
    for (label, href) in links {
        let Some(at) = rest.find(label.as_str()) else {
            continue;
        };
        if at > 0 {
            runs.push(ReaderRunV1 {
                text: rest[..at].to_owned(),
                href: None,
            });
        }
        runs.push(ReaderRunV1 {
            text: label.clone(),
            href: Some(href.clone()),
        });
        rest = &rest[at + label.len()..];
    }
    if !rest.is_empty() {
        runs.push(ReaderRunV1 {
            text: rest.to_owned(),
            href: None,
        });
    }
    runs
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, specta::Type)]
pub(crate) struct ReaderArticleV1 {
    pub(crate) tab: String,
    pub(crate) title: String,
    pub(crate) site: Option<String>,
    pub(crate) url: Option<String>,
    pub(crate) word_count: u32,
    pub(crate) blocks: Vec<ReaderBlockV1>,
    pub(crate) readable: bool,
}

fn empty_article(tab: String) -> ReaderArticleV1 {
    ReaderArticleV1 {
        tab,
        title: String::new(),
        site: None,
        url: None,
        word_count: 0,
        blocks: Vec::new(),
        readable: false,
    }
}

fn collect_blocks(passages: &[PagePassage], max_region: u8) -> Vec<ReaderBlockV1> {
    let mut blocks: Vec<ReaderBlockV1> = Vec::new();
    let mut last_text = String::new();
    // The links read after a block and before the next one stand in its text.
    let mut links: Vec<(String, String)> = Vec::new();
    let close = |blocks: &mut Vec<ReaderBlockV1>, links: &mut Vec<(String, String)>| {
        if let Some(block) = blocks.last_mut() {
            block.runs = runs(&block.text, links);
        }
        links.clear();
    };

    for passage in passages {
        if passage.region > max_region {
            continue;
        }
        let text = tidy(&passage.text);
        if text.is_empty() {
            continue;
        }
        if let (PageRole::Link { .. }, Some(href)) = (passage.role, passage.href.as_ref()) {
            links.push((text, href.clone()));
            continue;
        }
        let (kind, level) = match passage.role {
            PageRole::Heading(lvl) => (ReaderBlockKindV1::Heading, lvl.clamp(1, 6)),
            PageRole::Text => (ReaderBlockKindV1::Paragraph, 0),
            PageRole::ListItem => (ReaderBlockKindV1::ListItem, 0),
            PageRole::Cell => {
                if text.len() < 40 {
                    continue;
                }
                (ReaderBlockKindV1::Paragraph, 0)
            }
            PageRole::Link { .. }
            | PageRole::Button
            | PageRole::Field(_)
            | PageRole::Checkbox { .. }
            | PageRole::Select
            | PageRole::Other => continue,
        };
        if text == last_text {
            continue;
        }
        last_text.clone_from(&text);
        close(&mut blocks, &mut links);
        blocks.push(ReaderBlockV1 {
            kind,
            level,
            text,
            runs: Vec::new(),
        });
        if blocks.len() >= MAX_BLOCKS {
            break;
        }
    }
    close(&mut blocks, &mut links);
    blocks
}

/// Maps engine `PagePassage` items into a plain-text `ReaderArticleV1`.
pub(crate) fn extract_article(
    tab: &str,
    title: &str,
    url: Option<&str>,
    passages: &[PagePassage],
) -> ReaderArticleV1 {
    let mut blocks = collect_blocks(passages, 0);
    if blocks.len() < MIN_READABLE_BLOCKS {
        blocks = collect_blocks(passages, 1);
    }
    let word_count: u32 = blocks
        .iter()
        .map(|b| b.text.split_whitespace().count() as u32)
        .sum();
    let readable = word_count >= MIN_READABLE_WORDS && blocks.len() >= MIN_READABLE_BLOCKS;
    let site = url.and_then(zephium_app::work_sites::host_of);
    ReaderArticleV1 {
        tab: tab.to_owned(),
        title: title.trim().to_owned(),
        site,
        url: url.map(str::to_owned),
        word_count,
        blocks,
        readable,
    }
}

/// The Reader view opened over the page of `tab` (it is in front) or closed:
/// Rust lays the page's native view out of the way meanwhile, as it does for
/// the PDF reader, so the view the chrome draws is what shows.
#[tauri::command]
#[specta::specta]
pub(crate) fn page_reader_cover(
    caller: WebviewWindow,
    shell: State<'_, Handle>,
    tab: String,
    covered: bool,
) -> zephium_ipc::OperationAdmission {
    if !authorize(&caller, CallerPolicy::Main, "page_reader_cover") {
        return rejected_operation();
    }
    // A plain command, not a tracked operation: the actor admits only its
    // listed operations, and refused every cover sent as one.
    let Some(tab) = bounded(&tab, MAX_ITEM_ID_BYTES)
        .then(|| ItemId::parse(&tab))
        .flatten()
    else {
        return rejected_operation();
    };
    zephium_ipc::OperationAdmission {
        operation_id: None,
        accepted: shell.dispatch(Command::ReaderCover { tab, covered }),
    }
}

/// Extracts readable article content from `tab` using the engine's isolated
/// `page_read` pipeline.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_reader_extract(caller: WebviewWindow, tab: String) -> ReaderArticleV1 {
    if !page_assist::allowed(&caller, "page_reader_extract") {
        return empty_article(tab);
    }
    #[cfg(feature = "work-product")]
    {
        let Some(engine) = page_assist::engine() else {
            crate::write_diagnostic(format_args!("reader: extract_no_engine"));
            return empty_article(tab);
        };
        let Some(item) = zephium_core::ids::ItemId::parse(&tab) else {
            crate::write_diagnostic(format_args!("reader: extract_invalid_tab"));
            return empty_article(tab);
        };
        let Some((_, title, url)) = page_assist::tab_epoch_and_meta(&tab) else {
            crate::write_diagnostic(format_args!("reader: extract_unknown_tab"));
            return empty_article(tab);
        };
        // The engine binds a read to its own committed document epoch; the
        // tab list's counter only matched it by chance.
        let Some(epoch) = zephium_engine::page_reader::committed_epoch(item) else {
            crate::write_diagnostic(format_args!("reader: extract_not_committed"));
            return empty_article(tab);
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        engine.page_read(item, epoch, move |result| {
            let _ = tx.send(result);
        });
        let read = match tokio::time::timeout(std::time::Duration::from_secs(6), rx).await {
            Ok(Ok(Ok(read))) => read,
            Ok(Ok(Err(failure))) => {
                crate::write_diagnostic(format_args!(
                    "reader: extract_engine_err kind={failure:?}"
                ));
                return empty_article(tab);
            }
            Ok(Err(_)) | Err(_) => {
                crate::write_diagnostic(format_args!("reader: extract_timeout"));
                return empty_article(tab);
            }
        };
        let article = extract_article(&tab, &title, url.as_deref(), &read.passages);
        crate::write_diagnostic(format_args!(
            "reader: extract_ok blocks={} words={} readable={}",
            article.blocks.len(),
            article.word_count,
            article.readable
        ));
        article
    }
    #[cfg(not(feature = "work-product"))]
    {
        empty_article(tab)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn passage(id: u16, role: PageRole, text: &str, region: u8) -> PagePassage {
        PagePassage {
            id,
            role,
            text: text.to_owned(),
            verbatim: true,
            value: None,
            region,
            href: None,
        }
    }

    #[test]
    fn extracts_main_content_and_skips_chrome_and_controls() {
        let long_para = "This is a substantive paragraph with enough words to represent real article prose that a person wants to read cleanly without distractions or navigation clutter around it.";
        let long_para_two = "Here is a second paragraph continuing the article with additional context, analysis, and clear sentences so that the word count of the whole article easily crosses the readability threshold set for reader view.";
        let passages = vec![
            passage(1, PageRole::Heading(1), "Site Nav", 2),
            passage(2, PageRole::Button, "Subscribe", 0),
            passage(3, PageRole::Heading(1), "Article Title", 0),
            passage(4, PageRole::Text, long_para, 0),
            passage(5, PageRole::Text, long_para, 0), // duplicate skipped
            passage(6, PageRole::ListItem, "First takeaway item", 0),
            passage(7, PageRole::Text, long_para_two, 0),
            passage(8, PageRole::Text, "Footer copyright", 2),
        ];

        let article = extract_article(
            "tab-1",
            "Article Title",
            Some("https://example.com/posts/hello"),
            &passages,
        );
        assert!(article.readable);
        assert_eq!(article.site.as_deref(), Some("example.com"));
        assert_eq!(article.blocks.len(), 4);
        assert_eq!(article.blocks[0].kind, ReaderBlockKindV1::Heading);
        assert_eq!(article.blocks[0].level, 1);
        assert_eq!(article.blocks[1].kind, ReaderBlockKindV1::Paragraph);
        assert_eq!(article.blocks[2].kind, ReaderBlockKindV1::ListItem);
        assert_eq!(article.blocks[3].kind, ReaderBlockKindV1::Paragraph);
    }

    #[test]
    fn inline_text_reads_as_on_the_page_and_keeps_its_links() {
        let link = |id, text: &str, href: &str| PagePassage {
            href: Some(href.to_owned()),
            ..passage(id, PageRole::Link { same_site: true }, text, 0)
        };
        let passages = vec![
            link(1, "Menu", "https://example.org/menu"),
            passage(
                2,
                PageRole::Text,
                "A web browser , often shortened to browser , is an application ( app ) . [ 1 ] It costs .5 cents [sic] .",
                0,
            ),
            link(3, "application", "https://example.org/app"),
            link(4, "[ 1 ]", "https://example.org/#cite-1"),
            link(5, "not in the text", "https://example.org/other"),
            passage(6, PageRole::Heading(2), "History", 0),
            link(7, "Later link", "https://example.org/later"),
        ];
        let blocks = collect_blocks(&passages, 0);
        assert_eq!(blocks.len(), 2);
        assert_eq!(
            blocks[0].text,
            "A web browser, often shortened to browser, is an application (app). It costs .5 cents [sic]."
        );
        let linked: Vec<_> = blocks[0]
            .runs
            .iter()
            .filter_map(|run| run.href.as_deref().map(|href| (run.text.as_str(), href)))
            .collect();
        assert_eq!(linked, [("application", "https://example.org/app")]);
        for block in &blocks {
            let joined: String = block.runs.iter().map(|run| run.text.as_str()).collect();
            assert_eq!(joined, block.text);
        }
        assert_eq!(blocks[1].runs.len(), 1);
    }

    #[test]
    fn marks_short_page_not_readable_and_keeps_plain_text() {
        let passages = vec![passage(
            1,
            PageRole::Text,
            "<script>alert(1)</script> Hello",
            0,
        )];
        let article = extract_article("tab-2", "Short", None, &passages);
        assert!(!article.readable);
        assert_eq!(article.blocks.len(), 1);
        assert_eq!(article.blocks[0].text, "<script>alert(1)</script> Hello");
    }
}
