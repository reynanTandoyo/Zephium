//! Fork (T-1249): a page's right-click menu, drawn by the browser frame. The
//! engine holds the native menu open; its rows go to the frame as text and the
//! number of the chosen one comes back. Labels may quote a page or an
//! extension, so they are only ever shown as text.

use serde::{Deserialize, Serialize};
use tauri::{Manager as _, WebviewWindow};
use tauri_specta::Event;
use zephium_engine::own_page_menu::PageMenuAnswer;
#[cfg(feature = "work-product")]
use zephium_engine::own_page_menu::{PageMenu, PageMenuRow, PageMenuRowKind};

use crate::{authorize, shutdown_started, CallerPolicy};

#[cfg(feature = "work-product")]
const EVENT_PAGE_MENU: &str = "zephium:page-menu";
/// The frame says at once that it shows the menu; after this the runtime's
/// own opens instead.
#[cfg(feature = "work-product")]
const TAKE_LIMIT: std::time::Duration = std::time::Duration::from_millis(700);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub(crate) enum PageMenuRowKindV1 {
    Command,
    Check,
    Radio,
    Separator,
    Submenu,
}

/// One row; a submenu's rows follow it, one `depth` further in.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize, specta::Type)]
pub(crate) struct PageMenuRowV1 {
    pub(crate) depth: u8,
    pub(crate) kind: PageMenuRowKindV1,
    /// The runtime's name for it, one of Zephium's command ids, or `glance`.
    pub(crate) name: String,
    pub(crate) label: String,
    pub(crate) hint: Option<String>,
    pub(crate) enabled: bool,
    pub(crate) checked: bool,
    /// `data:image/png;base64,...`
    pub(crate) icon: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, specta::Type)]
pub(crate) struct PageMenuV1 {
    pub(crate) menu: u32,
    /// Where it was asked for, in the window's own pixels.
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) rows: Vec<PageMenuRowV1>,
}

#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Event)]
pub(crate) struct PageMenuAsked(PageMenuV1);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, specta::Type)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(crate) enum PageMenuAnswerInput {
    /// The frame shows the menu.
    Taken,
    /// The row with this number, counted over all rows.
    Row { row: u16 },
    /// Nothing was chosen; `back` gives the page the keyboard again.
    Closed { back: bool },
}

impl From<PageMenuAnswerInput> for PageMenuAnswer {
    fn from(answer: PageMenuAnswerInput) -> Self {
        match answer {
            PageMenuAnswerInput::Taken => Self::Taken,
            PageMenuAnswerInput::Row { row } => Self::Row(row),
            PageMenuAnswerInput::Closed { back } => Self::Closed { back },
        }
    }
}

#[cfg(feature = "work-product")]
fn shown(row: PageMenuRow) -> PageMenuRowV1 {
    PageMenuRowV1 {
        depth: row.depth,
        kind: match row.kind {
            PageMenuRowKind::Command => PageMenuRowKindV1::Command,
            PageMenuRowKind::Check => PageMenuRowKindV1::Check,
            PageMenuRowKind::Radio => PageMenuRowKindV1::Radio,
            PageMenuRowKind::Separator => PageMenuRowKindV1::Separator,
            PageMenuRowKind::Submenu => PageMenuRowKindV1::Submenu,
        },
        name: row.name,
        label: row.label,
        hint: row.hint,
        enabled: row.enabled,
        checked: row.checked,
        icon: row.icon,
    }
}

/// Sends the menus of the main window's pages to its frame from now on.
#[cfg(feature = "work-product")]
pub(crate) fn install(app: &tauri::AppHandle, engine: &zephium_engine::WebviewEngine) {
    let app = app.clone();
    engine.set_on_page_menu(std::sync::Arc::new(move |menu: PageMenu| {
        let number = menu.menu;
        // The keyboard goes to the frame, which draws the menu.
        if let Some(main) = app.get_webview_window(crate::MAIN_LABEL) {
            let _ = AsRef::<tauri::Webview>::as_ref(&main).set_focus();
        }
        let menu = PageMenuV1 {
            menu: number,
            x: menu.x,
            y: menu.y,
            rows: menu.rows.into_iter().map(shown).collect(),
        };
        crate::emit_to_privileged(&app, crate::MAIN_LABEL, EVENT_PAGE_MENU, &menu);
        std::thread::spawn(move || {
            std::thread::sleep(TAKE_LIMIT);
            if let Some(engine) = crate::page_assist::engine() {
                engine.page_menu_answer(number, PageMenuAnswer::Late);
            }
        });
    }));
}

/// What became of the menu numbered `menu`. Main frame only; the engine
/// refuses an old number, a separator and a disabled row.
#[tauri::command]
#[specta::specta]
pub(crate) fn page_menu_answer(caller: WebviewWindow, menu: u32, answer: PageMenuAnswerInput) {
    if !authorize(&caller, CallerPolicy::Main, "page_menu_answer")
        || shutdown_started(caller.app_handle())
    {
        return;
    }
    #[cfg(feature = "work-product")]
    if let Some(engine) = crate::page_assist::engine() {
        engine.page_menu_answer(menu, answer.into());
    }
    #[cfg(not(feature = "work-product"))]
    let _ = (menu, PageMenuAnswer::from(answer));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_main_frame_answers_a_page_menu() {
        let command = include_str!("own_page_menu.rs")
            .split("pub(crate) fn page_menu_answer(")
            .nth(1)
            .and_then(|rest| rest.split("#[cfg(test)]").next())
            .expect("the command");
        assert!(command.contains(r#"CallerPolicy::Main, "page_menu_answer""#));
        assert!(command.contains("shutdown_started"));
    }

    #[test]
    fn answers_are_read_as_they_are_sent() {
        let read =
            |text| serde_json::from_str::<PageMenuAnswerInput>(text).map(PageMenuAnswer::from);
        assert_eq!(read(r#"{"type":"taken"}"#).unwrap(), PageMenuAnswer::Taken);
        assert_eq!(
            read(r#"{"type":"row","row":7}"#).unwrap(),
            PageMenuAnswer::Row(7)
        );
        assert_eq!(
            read(r#"{"type":"closed","back":true}"#).unwrap(),
            PageMenuAnswer::Closed { back: true }
        );
        assert!(read(r#"{"type":"row","row":-1}"#).is_err());
        assert!(read(r#"{"type":"late"}"#).is_err());
    }
}
