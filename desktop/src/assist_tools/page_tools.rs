//! Tools for the page in front (`docs/fork-ai-tools.md`): `page_reader`,
//! `page_translate` and `page_screenshot`. Each uses the function its button
//! uses. Refused in private windows and on Zephium's own pages: only a web page
//! is ever "in front" here. The screenshot answers its file name, never the
//! picture.

use serde_json::{json, Value};
use zephium_work_composition::page_assist::app_groups::Row;
use zephium_work_composition::page_assist::app_tools::{
    only_keys, str_arg, AppTools, Risk, Source, ToolOutput, ToolPreview, ToolRefusal, ToolRequest,
    ToolSpec,
};
use zephium_work_composition::page_assist::port::BoxFuture;
use zephium_work_composition::page_assist::translate::target_name;

use super::common::{join_bounded_within, no_arguments, one_line, private_now, spec};
use crate::page_translate::PageTranslateOutcomeV1 as Outcome;
use crate::screenshot::FrontPage;

const READER: &str = "page_reader";
const TRANSLATE: &str = "page_translate";
const SCREENSHOT: &str = "page_screenshot";
/// Longest language tag, in bytes.
const MAX_LANGUAGE: usize = 16;
/// Most bytes of page text one call answers.
const MAX_TEXT: usize = 24 * 1024;
/// How long a call waits for a translation; it goes on after that.
const TRANSLATE_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

pub(super) const ROWS: &[Row] = &[
    Row {
        group: "page_tools",
        action: "reader",
        inner: "page_reader",
        outside: false,
    },
    Row {
        group: "browser_manage",
        action: "translate",
        inner: "page_translate",
        outside: false,
    },
    Row {
        group: "browser_manage",
        action: "screenshot",
        inner: "page_screenshot",
        outside: false,
    },
];

pub(crate) struct PageTools {
    app: tauri::AppHandle,
}

impl PageTools {
    pub(crate) fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

pub(super) fn tool_specs() -> Vec<ToolSpec> {
    vec![
        spec(
            READER,
            "Read the clean article text of the page in front.",
            json!({}),
            &[],
            Source::Browser,
            Risk::ReadPrivate,
        ),
        spec(
            TRANSLATE,
            "Translate the page in front into a language, such as de or fr.",
            json!({"language": {"type": "string", "maxLength": MAX_LANGUAGE}}),
            &["language"],
            Source::Browser,
            Risk::Change,
        ),
        spec(
            SCREENSHOT,
            "Save a picture of the page in front to Downloads. `full` takes the whole page.",
            json!({"full": {"type": "boolean"}}),
            &[],
            Source::Browser,
            Risk::Change,
        ),
    ]
}

/// A checked call.
#[derive(Clone, Debug, Eq, PartialEq)]
enum Plan {
    Read,
    Translate(String),
    Screenshot { full: bool },
}

fn plan(tool: &str, args: &Value) -> Result<Plan, ToolRefusal> {
    match tool {
        READER if no_arguments(args) => Ok(Plan::Read),
        TRANSLATE if only_keys(args, &["language"]) => str_arg(args, "language", MAX_LANGUAGE)
            .filter(|tag| target_name(tag).is_some())
            .map(Plan::Translate)
            .ok_or(ToolRefusal::Argument("language")),
        SCREENSHOT if args.is_null() => Ok(Plan::Screenshot { full: false }),
        SCREENSHOT if only_keys(args, &["full"]) => match args.get("full") {
            None => Ok(Plan::Screenshot { full: false }),
            Some(value) => value
                .as_bool()
                .map(|full| Plan::Screenshot { full })
                .ok_or(ToolRefusal::Argument("full")),
        },
        _ => Err(ToolRefusal::Invalid),
    }
}

fn preview_of(plan: &Plan) -> ToolPreview {
    let (label, rows) = match plan {
        Plan::Read => ("Read the page", Vec::new()),
        Plan::Translate(language) => (
            "Translate the page",
            vec![("Language".to_owned(), language.clone())],
        ),
        Plan::Screenshot { full } => (
            "Save a screenshot",
            vec![(
                "Page".to_owned(),
                if *full { "Whole page" } else { "Visible part" }.to_owned(),
            )],
        ),
    };
    ToolPreview {
        label: label.to_owned(),
        rows,
        body: None,
        items: u32::from(*plan != Plan::Read),
    }
}

/// The title and the blocks' texts, whole lines only, within [`MAX_TEXT`].
fn article_text(title: &str, blocks: impl Iterator<Item = String>) -> String {
    let lines: Vec<String> = std::iter::once(one_line(title, 200))
        .chain(blocks.map(|text| one_line(&text, MAX_TEXT / 4)))
        .filter(|line| !line.is_empty())
        .collect();
    join_bounded_within(&lines, MAX_TEXT)
}

fn said(outcome: Outcome, partial: bool) -> &'static str {
    match outcome {
        Outcome::Translated if partial => "Translated the page; some text stayed as it was.",
        Outcome::Translated => "Translated the page.",
        Outcome::SameLanguage => "The page is already in that language.",
        Outcome::NothingToTranslate => "The page has no text to translate.",
        Outcome::AiOff => "AI is switched off.",
        Outcome::NoModel => "No model is set up.",
        Outcome::Private => "Not available in a private window.",
        Outcome::NotWeb => "This page cannot be translated.",
        Outcome::Sensitive => "Pages of this site are never sent to a model.",
        Outcome::Loading => "The page is still loading.",
        Outcome::Busy => "The page is already being translated.",
        Outcome::PageChanged => "The page changed, so it was not translated.",
        Outcome::ModelError => "The model did not answer, so the page was not translated.",
        Outcome::InvalidLanguage | Outcome::Failed => "The page was not translated.",
    }
}

/// The gates, then the arguments, then the web page in front of this profile.
fn checked(request: &ToolRequest) -> Result<(Plan, FrontPage), ToolRefusal> {
    private_now()?;
    let plan = plan(&request.name, &request.args)?;
    let front = crate::screenshot::front_page()
        .filter(|front| front.profile == request.profile)
        .ok_or(ToolRefusal::NotFound)?;
    Ok((plan, front))
}

/// Whether `front` is still the page in front of this profile and is not on a
/// sensitive site now: the tab may have moved on while the page was read.
fn still_front(request: &ToolRequest, front: &FrontPage) -> Result<(), ToolRefusal> {
    crate::screenshot::front_page()
        .filter(|now| now.profile == request.profile && now.tab == front.tab && !now.sensitive)
        .map(|_| ())
        .ok_or(ToolRefusal::NotFound)
}

impl AppTools for PageTools {
    fn specs(&self) -> Vec<ToolSpec> {
        tool_specs()
    }

    fn preview<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolPreview, ToolRefusal>> {
        Box::pin(async move { checked(request).map(|(plan, _)| preview_of(&plan)) })
    }

    fn run<'a>(
        &'a self,
        request: &'a ToolRequest,
    ) -> BoxFuture<'a, Result<ToolOutput, ToolRefusal>> {
        Box::pin(async move {
            let (plan, front) = checked(request)?;
            let tab = front.tab.clone();
            let content = match plan {
                // A page on a sensitive site is never read: its text stays here.
                Plan::Read if front.sensitive => said(Outcome::Sensitive, false).to_owned(),
                Plan::Read => {
                    let article = crate::reader::extract(tab).await;
                    still_front(request, &front)?;
                    if article.blocks.is_empty() {
                        "The page has no readable text.".to_owned()
                    } else {
                        article_text(
                            &article.title,
                            article.blocks.into_iter().map(|block| block.text),
                        )
                    }
                }
                Plan::Translate(language) => {
                    // A task of its own, so waiting no longer never stops it.
                    let app = self.app.clone();
                    let pass = tauri::async_runtime::spawn(async move {
                        let done = crate::page_translate::run_translation(tab, language).await;
                        crate::page_translate::announce(&app, &done);
                        done
                    });
                    match tokio::time::timeout(TRANSLATE_WAIT, pass).await {
                        Ok(Ok(done)) => said(done.outcome, done.partial).to_owned(),
                        Ok(Err(_)) => return Err(ToolRefusal::Unavailable),
                        Err(_) => "The translation started and is still running.".to_owned(),
                    }
                }
                Plan::Screenshot { full } => {
                    let name = crate::screenshot::save_to_downloads(&self.app, &tab, full)
                        .await
                        .ok_or(ToolRefusal::Unavailable)?;
                    format!("Saved in Downloads as {name}")
                }
            };
            Ok(ToolOutput {
                content,
                undo: None,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_good_call_has_its_plan() {
        assert_eq!(plan(READER, &json!({})), Ok(Plan::Read));
        assert_eq!(
            plan(TRANSLATE, &json!({"language": "de"})),
            Ok(Plan::Translate("de".into()))
        );
        assert_eq!(
            plan(SCREENSHOT, &json!({})),
            Ok(Plan::Screenshot { full: false })
        );
        assert_eq!(
            plan(SCREENSHOT, &json!({"full": true})),
            Ok(Plan::Screenshot { full: true })
        );
    }

    #[test]
    fn bad_arguments_are_refused() {
        for bad in [
            json!({}),
            json!({"language": ""}),
            json!({"language": 5}),
            json!({"language": "xx-nothing"}),
            json!({"language": "x".repeat(40)}),
        ] {
            assert_eq!(
                plan(TRANSLATE, &bad),
                Err(ToolRefusal::Argument("language")),
                "{bad}"
            );
        }
        assert_eq!(
            plan(SCREENSHOT, &json!({"full": "yes"})),
            Err(ToolRefusal::Argument("full"))
        );
        for (tool, args) in [
            (READER, json!({"tab": "x"})),
            (TRANSLATE, json!({"language": "de", "x": 1})),
            (SCREENSHOT, json!({"x": 1})),
            ("page_print", json!({})),
        ] {
            assert_eq!(plan(tool, &args), Err(ToolRefusal::Invalid), "{tool}");
        }
    }

    #[test]
    fn the_text_stays_within_its_bound() {
        let blocks = std::iter::repeat_n("word ".repeat(200), 100);
        let text = article_text("Title", blocks);
        assert!(text.len() <= MAX_TEXT);
        assert!(text.starts_with("Title\n"));
        assert!(text.ends_with("more not shown)"));
    }
}
