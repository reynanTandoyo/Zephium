//! Fork (T-1244): reads a page's article in the browser's own world of it.
use std::cell::Cell;
use std::rc::Rc;

use super::automatic_pip::{automatic_pip_reporting, ScriptRun};
use crate::page_article::{parse, ArticleBlock, SCRIPT};

/// Lists the article's blocks; a document that changed meanwhile has none.
pub(crate) fn page_article(
    view: &wry::WebView,
    current: Rc<dyn Fn() -> bool>,
    done: Box<dyn FnOnce(Vec<ArticleBlock>) + Send>,
) {
    let done = Cell::new(Some(done));
    let still = current.clone();
    automatic_pip_reporting(
        view,
        SCRIPT.to_owned(),
        current,
        Rc::new(move |run| {
            let Some(done) = done.take() else {
                return;
            };
            match run {
                ScriptRun::Answer(Some(answer)) if still() => done(parse(&answer)),
                _ => done(Vec::new()),
            }
        }),
    );
}
