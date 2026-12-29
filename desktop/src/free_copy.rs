//! Fork (T-1550): a free legal copy of the research article in a tab. Only a
//! click in the main window starts it. The page's article number (DOI) goes to
//! OpenAlex in one request without cookies, key or personal data; nothing is
//! stored and the log names the outcome only.

use serde::{Deserialize, Serialize};
use tauri::WebviewWindow;

/// What the search for a free copy found.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(crate) enum FreeCopyV1 {
    /// A free copy at this https address, other than the open page.
    Found { url: String },
    /// No free copy is known, or the open page is the free copy.
    None,
    /// The page names no research article.
    NoArticle,
    /// The page or the service could not be read.
    Failed,
}

/// Finds a free legal copy of the article open in `tab`. Call it only when the
/// person asked for it: it sends the article number to OpenAlex.
#[tauri::command]
#[specta::specta]
pub(crate) async fn free_copy_find(caller: WebviewWindow, tab: String) -> FreeCopyV1 {
    if !crate::authorize(&caller, crate::CallerPolicy::Main, "free_copy_find") || tab.len() > 64 {
        return FreeCopyV1::Failed;
    }
    #[cfg(all(target_os = "windows", feature = "work-product"))]
    let answer = search::find(&tab).await;
    #[cfg(not(all(target_os = "windows", feature = "work-product")))]
    let answer = FreeCopyV1::Failed;
    crate::write_diagnostic(format_args!(
        "free copy: outcome={}",
        match answer {
            FreeCopyV1::Found { .. } => "found",
            FreeCopyV1::None => "none",
            FreeCopyV1::NoArticle => "no_article",
            FreeCopyV1::Failed => "failed",
        }
    ));
    answer
}

#[cfg(all(target_os = "windows", feature = "work-product"))]
mod search {
    use super::FreeCopyV1;
    use reqwest::{redirect::Policy, Client, StatusCode, Url};
    use serde::Deserialize;
    use std::sync::OnceLock;
    use std::time::Duration;
    use zephium_core::ids::ItemId;
    use zephium_engine::article_id::{ArticleId, ArticlePage};

    const HOST: &str = "api.openalex.org";
    /// Longest answer read from the service, in bytes.
    const MAX_ANSWER_BYTES: usize = 256 * 1_024;
    /// Longest address of a copy accepted, in bytes.
    const MAX_URL_BYTES: usize = 2_048;
    const MAX_REDIRECTS: usize = 3;
    const PAGE_WAIT: Duration = Duration::from_secs(5);
    const REQUEST_WAIT: Duration = Duration::from_secs(10);

    static CLIENT: OnceLock<Option<Client>> = OnceLock::new();

    #[derive(Deserialize)]
    struct Work {
        open_access: Option<OpenAccess>,
        best_oa_location: Option<Location>,
    }

    #[derive(Deserialize)]
    struct OpenAccess {
        is_oa: Option<bool>,
    }

    #[derive(Deserialize)]
    struct Location {
        is_oa: Option<bool>,
        pdf_url: Option<String>,
        landing_page_url: Option<String>,
    }

    pub(super) async fn find(tab: &str) -> FreeCopyV1 {
        let Some(page) = read_page(tab).await else {
            return FreeCopyV1::Failed;
        };
        let Some(article) = page.article else {
            return FreeCopyV1::NoArticle;
        };
        match ask(&article).await {
            Some((status, body)) => answer(status, &body, &page.address),
            None => FreeCopyV1::Failed,
        }
    }

    async fn read_page(tab: &str) -> Option<ArticlePage> {
        let item = ItemId::parse(tab)?;
        let engine = crate::page_assist::engine()?;
        let (sender, receiver) = tokio::sync::oneshot::channel();
        engine.article_page(item, move |page| {
            let _ = sender.send(page);
        });
        tokio::time::timeout(PAGE_WAIT, receiver)
            .await
            .ok()?
            .ok()?
            .ok()
    }

    fn same_host(url: &Url) -> bool {
        url.scheme() == "https" && url.host_str() == Some(HOST) && url.port().is_none()
    }

    /// No cookie store, no referrer, and a client name that says nothing about
    /// the person.
    fn client() -> Option<Client> {
        Client::builder()
            .https_only(true)
            .redirect(Policy::custom(|attempt| {
                if attempt.previous().len() > MAX_REDIRECTS || !same_host(attempt.url()) {
                    attempt.stop()
                } else {
                    attempt.follow()
                }
            }))
            .referer(false)
            .timeout(REQUEST_WAIT)
            .user_agent("Zephium/1.0")
            .build()
            .ok()
    }

    fn request_url(article: &ArticleId) -> String {
        format!(
            "https://{HOST}/works/doi:{}?select=open_access,best_oa_location",
            article.encoded()
        )
    }

    async fn ask(article: &ArticleId) -> Option<(StatusCode, Vec<u8>)> {
        let mut response = CLIENT
            .get_or_init(client)
            .as_ref()?
            .get(request_url(article))
            .header(reqwest::header::ACCEPT, "application/json")
            .send()
            .await
            .ok()?;
        let status = response.status();
        let mut body = Vec::new();
        if status.is_success() {
            while let Some(chunk) = response.chunk().await.ok()? {
                if body.len() + chunk.len() > MAX_ANSWER_BYTES {
                    return None;
                }
                body.extend_from_slice(&chunk);
            }
        }
        Some((status, body))
    }

    /// Reads the service's answer; `open_page` is the address of the page.
    pub(super) fn answer(status: StatusCode, body: &[u8], open_page: &str) -> FreeCopyV1 {
        if status == StatusCode::NOT_FOUND {
            // The service does not know this article.
            return FreeCopyV1::None;
        }
        if status != StatusCode::OK || body.len() > MAX_ANSWER_BYTES {
            return FreeCopyV1::Failed;
        }
        let Ok(work) = serde_json::from_slice::<Work>(body) else {
            return FreeCopyV1::Failed;
        };
        let Some(access) = work.open_access else {
            return FreeCopyV1::Failed;
        };
        let Some(copy) = work
            .best_oa_location
            .filter(|copy| access.is_oa == Some(true) && copy.is_oa == Some(true))
        else {
            return FreeCopyV1::None;
        };
        let address = [copy.pdf_url, copy.landing_page_url]
            .into_iter()
            .flatten()
            .find_map(|address| copy_address(&address));
        match address {
            Some(url) if !same_page(&url, open_page) => FreeCopyV1::Found { url: url.into() },
            _ => FreeCopyV1::None,
        }
    }

    fn copy_address(text: &str) -> Option<Url> {
        if text.len() > MAX_URL_BYTES {
            return None;
        }
        let url = Url::parse(text).ok()?;
        (url.scheme() == "https" && url.username().is_empty() && url.password().is_none())
            .then_some(url)
    }

    /// Whether both addresses open the same page; the part after `#` does not
    /// count.
    fn same_page(copy: &Url, open_page: &str) -> bool {
        let Ok(mut open) = Url::parse(open_page) else {
            return false;
        };
        let mut copy = copy.clone();
        open.set_fragment(None);
        copy.set_fragment(None);
        copy == open
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use serde_json::{json, Value};

        const PAGE: &str = "https://journal.example/article";

        fn read(body: &Value) -> FreeCopyV1 {
            answer(StatusCode::OK, body.to_string().as_bytes(), PAGE)
        }

        fn work(pdf: Option<&str>, landing: Option<&str>) -> Value {
            json!({
                "open_access": { "is_oa": true, "oa_status": "green" },
                "best_oa_location": {
                    "is_oa": true, "pdf_url": pdf, "landing_page_url": landing,
                },
            })
        }

        fn found(url: &str) -> FreeCopyV1 {
            FreeCopyV1::Found { url: url.into() }
        }

        #[test]
        fn the_pdf_comes_before_the_landing_page() {
            let (pdf, landing) = ("https://repo.example/a.pdf", "https://repo.example/a");
            assert_eq!(read(&work(Some(pdf), Some(landing))), found(pdf));
            assert_eq!(read(&work(None, Some(landing))), found(landing));
            assert_eq!(read(&work(None, None)), FreeCopyV1::None);
        }

        #[test]
        fn a_closed_or_unknown_article_has_no_copy() {
            let mut closed = work(Some("https://repo.example/a.pdf"), None);
            closed["open_access"]["is_oa"] = json!(false);
            assert_eq!(read(&closed), FreeCopyV1::None);
            let mut location = work(Some("https://repo.example/a.pdf"), None);
            location["best_oa_location"]["is_oa"] = json!(false);
            assert_eq!(read(&location), FreeCopyV1::None);
            assert_eq!(
                read(&json!({ "open_access": { "is_oa": false }, "best_oa_location": null })),
                FreeCopyV1::None
            );
            assert_eq!(answer(StatusCode::NOT_FOUND, b"", PAGE), FreeCopyV1::None);
        }

        #[test]
        fn only_a_plain_https_address_is_a_copy() {
            for bad in [
                "http://repo.example/a.pdf",
                "file:///c:/a.pdf",
                "javascript:alert(1)",
                "https://name:secret@repo.example/a.pdf",
                "a.pdf",
            ] {
                assert_eq!(read(&work(Some(bad), None)), FreeCopyV1::None, "{bad}");
            }
            let long = format!("https://repo.example/{}", "a".repeat(MAX_URL_BYTES));
            assert_eq!(read(&work(Some(&long), None)), FreeCopyV1::None);
            assert_eq!(
                read(&work(
                    Some("http://repo.example/a.pdf"),
                    Some("https://repo.example/a")
                )),
                found("https://repo.example/a")
            );
        }

        #[test]
        fn the_open_page_is_not_another_copy() {
            assert_eq!(read(&work(None, Some(PAGE))), FreeCopyV1::None);
            let part = format!("{PAGE}#abstract");
            assert_eq!(read(&work(Some(&part), None)), FreeCopyV1::None);
        }

        #[test]
        fn a_broken_or_too_large_answer_fails() {
            for body in [&b""[..], b"{", b"[]", b"{}", b"<html>"] {
                assert_eq!(answer(StatusCode::OK, body, PAGE), FreeCopyV1::Failed);
            }
            let mut large = work(Some("https://repo.example/a.pdf"), None);
            large["more"] = json!("a".repeat(MAX_ANSWER_BYTES));
            assert_eq!(read(&large), FreeCopyV1::Failed);
            for status in [StatusCode::FOUND, StatusCode::TOO_MANY_REQUESTS] {
                assert_eq!(answer(status, b"", PAGE), FreeCopyV1::Failed);
            }
        }

        #[test]
        fn the_request_holds_the_article_number_and_nothing_else() {
            let article = ArticleId::parse("10.1234/a?b=c").unwrap();
            assert_eq!(
                request_url(&article),
                "https://api.openalex.org/works/doi:10.1234%2Fa%3Fb%3Dc?select=open_access,best_oa_location"
            );
            assert!(client().is_some());
        }

        #[test]
        fn redirects_stay_on_the_service() {
            for (url, allowed) in [
                ("https://api.openalex.org/works/W1", true),
                ("http://api.openalex.org/works/W1", false),
                ("https://api.openalex.org:444/works/W1", false),
                ("https://openalex.org/works/W1", false),
            ] {
                assert_eq!(same_host(&Url::parse(url).unwrap()), allowed, "{url}");
            }
        }
    }
}
