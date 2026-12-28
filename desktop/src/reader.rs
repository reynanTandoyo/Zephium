//! Reader mode (fork T-947): takes the article of the active tab from the
//! engine's isolated world, whole (`page_article`, T-1244), or from the
//! assistant's bounded `page_read` where a page has no such text, and maps it
//! into plain-text structured blocks. Untrusted page content is never returned as raw HTML.

use super::*;
use serde::{Deserialize, Serialize};
use zephium_engine::page_article::{ArticleBlock, ArticleBlockKind};
use zephium_engine::page_pictures::PageItem;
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
    pub(crate) pictures: Vec<ReaderPictureV1>,
    pub(crate) readable: bool,
    /// The article goes on: only its first part is here (T-1244).
    pub(crate) cut: bool,
}

/// A picture of the article, drawn anew by Zephium (T-1231).
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, specta::Type)]
pub(crate) struct ReaderPictureV1 {
    /// How many blocks stand before it.
    pub(crate) after: u32,
    /// `data:image/{png,jpeg};base64,...`
    pub(crate) data_url: String,
    pub(crate) alt: String,
    pub(crate) caption: String,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

/// Widest a picture is kept; the reader's widest column is narrower.
const MAX_PICTURE_WIDTH: u32 = 1_000;
const MAX_PICTURE_HEIGHT: u32 = 1_400;
const MAX_PICTURE_SIDE: u32 = 10_000;
const MAX_PICTURE_ALLOC: u64 = 160 * 1_024 * 1_024;

/// A text this long, in letters and digits, stands for itself anywhere.
const DISTINCT_KEY: usize = 30;
/// A shorter one is only looked for this many blocks ahead.
const NEAR_BLOCKS: usize = 6;

/// What two readings of one text have in common: its first letters and digits.
fn key(text: &str) -> String {
    text.chars()
        .filter(|char| char.is_alphanumeric())
        .take(40)
        .flat_map(char::to_lowercase)
        .collect()
}

/// The pictures with the number of blocks before each. The page's texts are
/// found again among the blocks in order; a picture before the first or after
/// the last of them belongs to the page around the article, except one that
/// stands just above the text.
fn placed(items: &[PageItem], blocks: &[ReaderBlockV1]) -> Vec<(u32, usize)> {
    let keys: Vec<String> = blocks.iter().map(|block| key(&block.text)).collect();
    let mut found = Vec::new();
    let mut waiting: Vec<(u32, usize)> = Vec::new();
    let mut next = 0;
    for (index, item) in items.iter().enumerate() {
        match item {
            PageItem::Picture(_) => waiting.push((next as u32, index)),
            PageItem::Text(text) => {
                let text = key(text);
                // A short text far ahead is a table of contents or a chance
                // match; following it would skip all that stands between.
                let far = text.chars().count() >= DISTINCT_KEY;
                let Some(ahead) = keys[next..]
                    .iter()
                    .position(|known| !text.is_empty() && *known == text)
                    .filter(|ahead| far || *ahead <= NEAR_BLOCKS)
                else {
                    continue;
                };
                if next == 0 {
                    // Only the last one before the article can be its own.
                    waiting.drain(..waiting.len().saturating_sub(1));
                }
                next += ahead + 1;
                found.append(&mut waiting);
            }
        }
    }
    found
}

/// Decodes a picture under fixed limits and writes it anew, so the frame only
/// ever gets bytes Zephium made itself.
fn redrawn(base64: &str) -> Option<(String, u32, u32)> {
    use base64::Engine as _;
    use image::{DynamicImage, ImageFormat, ImageReader};
    let engine = base64::engine::general_purpose::STANDARD;
    let bytes = engine.decode(base64).ok()?;
    let mut reader = ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    if !matches!(
        reader.format()?,
        ImageFormat::Png | ImageFormat::Jpeg | ImageFormat::WebP | ImageFormat::Gif
    ) {
        return None;
    }
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(MAX_PICTURE_SIDE);
    limits.max_image_height = Some(MAX_PICTURE_SIDE);
    limits.max_alloc = Some(MAX_PICTURE_ALLOC);
    reader.limits(limits);
    let mut picture = reader.decode().ok()?;
    if picture.width() > MAX_PICTURE_WIDTH || picture.height() > MAX_PICTURE_HEIGHT {
        picture = picture.thumbnail(MAX_PICTURE_WIDTH, MAX_PICTURE_HEIGHT);
    }
    let (width, height) = (picture.width(), picture.height());
    let (picture, format, kind) = if picture.color().has_alpha() {
        (
            DynamicImage::ImageRgba8(picture.into_rgba8()),
            ImageFormat::Png,
            "png",
        )
    } else {
        (
            DynamicImage::ImageRgb8(picture.into_rgb8()),
            ImageFormat::Jpeg,
            "jpeg",
        )
    };
    let mut out = std::io::Cursor::new(Vec::new());
    picture.write_to(&mut out, format).ok()?;
    let data = engine.encode(out.into_inner());
    Some((format!("data:image/{kind};base64,{data}"), width, height))
}

/// The article's pictures, ready to show.
fn pictures(items: &[PageItem], blocks: &[ReaderBlockV1]) -> Vec<ReaderPictureV1> {
    placed(items, blocks)
        .into_iter()
        .filter_map(|(after, index)| {
            let PageItem::Picture(picture) = &items[index] else {
                return None;
            };
            let (data_url, width, height) = redrawn(picture.base64.as_deref()?)?;
            Some(ReaderPictureV1 {
                after,
                data_url,
                alt: picture.alt.clone(),
                caption: picture.caption.clone(),
                width,
                height,
            })
        })
        .collect()
}

fn empty_article(tab: String) -> ReaderArticleV1 {
    ReaderArticleV1 {
        tab,
        title: String::new(),
        site: None,
        url: None,
        word_count: 0,
        blocks: Vec::new(),
        pictures: Vec::new(),
        readable: false,
        cut: false,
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
            | PageRole::Slider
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

/// The whole article's blocks as the reader shows them.
fn whole_blocks(article: &[ArticleBlock]) -> Vec<ReaderBlockV1> {
    let mut blocks: Vec<ReaderBlockV1> = Vec::with_capacity(article.len());
    for block in article {
        let text = without_footnotes(&block.text);
        let (kind, level) = match block.kind {
            ArticleBlockKind::Heading(level) => (ReaderBlockKindV1::Heading, level.clamp(1, 6)),
            ArticleBlockKind::Paragraph => (ReaderBlockKindV1::Paragraph, 0),
            ArticleBlockKind::ListItem => (ReaderBlockKindV1::ListItem, 0),
            ArticleBlockKind::Quote => (ReaderBlockKindV1::Quote, 0),
        };
        if text.trim().is_empty() || blocks.last().is_some_and(|last| last.text == text) {
            continue;
        }
        let runs = runs(&text, &block.links);
        blocks.push(ReaderBlockV1 {
            kind,
            level,
            text,
            runs,
        });
    }
    blocks
}

/// The article from its own reading; `None` when the page has too little text
/// in paragraphs for one.
fn whole_article(
    tab: &str,
    title: &str,
    url: Option<&str>,
    article: &[ArticleBlock],
) -> Option<ReaderArticleV1> {
    let cut = article.len() >= zephium_engine::page_article::MAX_BLOCKS;
    let mut blocks = whole_blocks(article);
    // The page's own headline, which stands above the text already: "Germany"
    // under "Germany - Wikipedia" (T-1264).
    if blocks.first().is_some_and(|first| {
        first.kind == ReaderBlockKindV1::Heading
            && first.level == 1
            && title.trim().starts_with(first.text.trim())
    }) {
        blocks.remove(0);
    }
    let article = article_of(tab, title, url, blocks, cut);
    article.readable.then_some(article)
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
    let cut = blocks.len() >= MAX_BLOCKS;
    article_of(tab, title, url, blocks, cut)
}

fn article_of(
    tab: &str,
    title: &str,
    url: Option<&str>,
    blocks: Vec<ReaderBlockV1>,
    cut: bool,
) -> ReaderArticleV1 {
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
        pictures: Vec::new(),
        readable,
        cut,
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
    extract(tab).await
}

/// [`page_reader_extract`] without the window check, for the AI tool too.
pub(crate) async fn extract(tab: String) -> ReaderArticleV1 {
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
        engine.page_article(item, epoch, move |blocks| {
            let _ = tx.send(blocks);
        });
        let blocks = tokio::time::timeout(std::time::Duration::from_secs(4), rx)
            .await
            .ok()
            .and_then(Result::ok)
            .unwrap_or_default();
        let whole = whole_article(&tab, &title, url.as_deref(), &blocks);
        let source = if whole.is_some() { "article" } else { "page" };
        let mut article = match whole {
            Some(article) => article,
            None => {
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
                extract_article(&tab, &title, url.as_deref(), &read.passages)
            }
        };
        let (tx, rx) = tokio::sync::oneshot::channel();
        engine.page_pictures(item, epoch, move |items| {
            let _ = tx.send(items);
        });
        // Without its pictures the article is still worth reading.
        match tokio::time::timeout(std::time::Duration::from_millis(2_500), rx).await {
            Ok(Ok(items)) => {
                let blocks = article.blocks.clone();
                article.pictures =
                    tauri::async_runtime::spawn_blocking(move || pictures(&items, &blocks))
                        .await
                        .unwrap_or_default();
            }
            _ => crate::write_diagnostic(format_args!("reader: pictures_unanswered")),
        }
        crate::write_diagnostic(format_args!(
            "reader: extract_ok source={source} blocks={} pictures={} words={} readable={}",
            article.blocks.len(),
            article.pictures.len(),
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
    fn a_long_article_is_whole_with_its_links_and_quotes() {
        let long = "One sentence of an article with a word in it and enough more words to read.";
        let mut article: Vec<_> = (0..900)
            .map(|n| ArticleBlock {
                kind: ArticleBlockKind::Paragraph,
                text: format!("{n} {long}[12]"),
                links: vec![("word".into(), "https://example.org/word".into())],
            })
            .collect();
        article.push(ArticleBlock {
            kind: ArticleBlockKind::Quote,
            text: "The last words".into(),
            links: Vec::new(),
        });
        let shown = whole_article("t", " Title ", Some("https://example.org/a"), &article)
            .expect("readable");
        assert_eq!((shown.blocks.len(), shown.cut), (901, false));
        assert_eq!(shown.blocks[899].text, format!("899 {long}"));
        assert_eq!(shown.blocks[899].runs.len(), 3);
        assert_eq!(shown.blocks[900].kind, ReaderBlockKindV1::Quote);
        assert_eq!(
            (shown.title.as_str(), shown.word_count > 14_000),
            ("Title", true)
        );

        // The page's headline is the title already; another one stays.
        for (headline, stays) in [("Title", false), ("Another headline", true)] {
            let mut headed = vec![ArticleBlock {
                kind: ArticleBlockKind::Heading(1),
                text: headline.into(),
                links: Vec::new(),
            }];
            headed.extend_from_slice(&article[..20]);
            let shown = whole_article("t", "Title - Site", None, &headed).expect("readable");
            assert_eq!(shown.blocks.len(), 20 + usize::from(stays), "{headline}");
        }

        // Too little for an article: the page read has its turn.
        assert!(whole_article("t", "", None, &article[900..]).is_none());
        let endless = vec![article[0].clone(); zephium_engine::page_article::MAX_BLOCKS];
        assert_eq!(
            whole_blocks(&endless).len(),
            1,
            "a repeated block stands once"
        );
        let endless: Vec<_> = (0..zephium_engine::page_article::MAX_BLOCKS)
            .map(|n| ArticleBlock {
                text: format!("{n} {long}"),
                ..article[0].clone()
            })
            .collect();
        assert!(
            whole_article("t", "", None, &endless)
                .expect("readable")
                .cut
        );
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

    fn picture(base64: Option<String>) -> PageItem {
        PageItem::Picture(zephium_engine::page_pictures::PagePicture {
            alt: "A cat".to_owned(),
            caption: String::new(),
            base64,
        })
    }

    fn file(width: u32, height: u32, format: image::ImageFormat) -> String {
        use base64::Engine as _;
        let mut out = std::io::Cursor::new(Vec::new());
        let drawn = image::DynamicImage::ImageRgb8(image::RgbImage::new(width, height));
        drawn.write_to(&mut out, format).unwrap();
        base64::engine::general_purpose::STANDARD.encode(out.into_inner())
    }

    #[test]
    fn pictures_stand_where_the_page_has_them() {
        let passages = vec![
            passage(1, PageRole::Heading(1), "Web browser", 0),
            passage(2, PageRole::Text, "A web browser , often shortened", 0),
            passage(3, PageRole::Text, "The second paragraph", 0),
        ];
        let blocks = collect_blocks(&passages, 0);
        let text = |text: &str| PageItem::Text(text.to_owned());
        let items = [
            picture(None), // the site's logo
            text("Menu entry"),
            picture(None), // just above the title
            text("Web browser"),
            picture(None),
            text("A web browser, often shortened"),
            text("a box that is not in the article"),
            picture(None),
            text("The second paragraph"),
            picture(None), // more stories, below the article
        ];
        assert_eq!(placed(&items, &blocks), [(0, 2), (1, 4), (2, 7)]);
        assert_eq!(placed(&items[..3], &blocks), []);
        assert_eq!(placed(&items, &[]), []);
    }

    #[test]
    fn a_table_of_contents_does_not_move_the_pictures() {
        let mut passages = vec![passage(1, PageRole::Heading(1), "Web browser", 0)];
        for id in 2..20 {
            passages.push(passage(id, PageRole::Text, &format!("Paragraph {id}"), 0));
        }
        passages.push(passage(20, PageRole::Heading(2), "History", 0));
        let blocks = collect_blocks(&passages, 0);
        let text = |text: &str| PageItem::Text(text.to_owned());
        let items = [
            text("Web browser"),
            text("History"),
            text("Paragraph 2"),
            picture(None),
            text("Paragraph 3"),
        ];
        assert_eq!(placed(&items, &blocks), [(2, 3)]);
    }

    #[test]
    fn pictures_are_drawn_anew_and_bounded() {
        let (url, width, height) = redrawn(&file(2_000, 1_000, image::ImageFormat::Png)).unwrap();
        assert!(url.starts_with("data:image/jpeg;base64,"));
        assert_eq!((width, height), (1_000, 500));
        let small = redrawn(&file(200, 100, image::ImageFormat::Jpeg)).unwrap();
        assert_eq!((small.1, small.2), (200, 100));
        assert!(redrawn("not base64 !").is_none());
        assert!(redrawn("PHN2Zy8+").is_none(), "a vector file is not drawn");
        assert!(redrawn(&file(MAX_PICTURE_SIDE + 1, 1, image::ImageFormat::Png)).is_none());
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
