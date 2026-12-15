//! Fork (T-812, T-815): Zephium's PDF reader over web tabs and in tabs of
//! its own.

use super::*;
use zephium_core::item::{BrowserOwnedTab, TabContent};
use zephium_core::pdf::PdfBytes;

fn pdf(text: &str) -> PdfBytes {
    PdfBytes::new(format!("%PDF-1.7\n{text}").into_bytes()).unwrap()
}

fn received(id: ItemId, url: &str, text: &str) -> Command {
    Command::Engine(EngineEvent::PdfDocument {
        id,
        url: url.into(),
        bytes: pdf(text),
    })
}

fn document_of(shell: &mut Shell, id: ItemId) -> Option<Arc<crate::PdfDocument>> {
    let (send, receive) = std::sync::mpsc::channel();
    shell.handle(Command::PdfDocument {
        id,
        done: crate::PdfCompletion::new(move |document| {
            let _ = send.send(document);
        }),
    });
    receive.recv().unwrap()
}

fn tab_view(screen: &Screen, id: ItemId) -> TabView {
    last(screen)
        .tabs
        .into_iter()
        .find(|tab| tab.id == id.to_string())
        .unwrap()
}

#[test]
fn a_committed_web_pdf_is_shown_by_the_reader_over_its_view() {
    let (mut shell, engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://docs.example/a/report.pdf");
    assert_eq!(engine.last_layout(), [id.to_string()]);

    shell.handle(received(id, "https://docs.example/a/report.pdf", "one"));

    let view = tab_view(&screen, id);
    let serial = view.pdf.expect("the reader covers the tab");
    assert_eq!(
        view.url.as_deref(),
        Some("https://docs.example/a/report.pdf")
    );
    assert_eq!(view.content, zephium_ipc::TabContentView::Web);
    assert!(
        engine.last_layout().is_empty(),
        "the view keeps its history off the stage"
    );
    let document = document_of(&mut shell, id).expect("the tab's document");
    assert_eq!(document.serial, serial);
    assert_eq!(document.name, "report.pdf");
    assert_eq!(document.bytes.as_bytes(), b"%PDF-1.7\none");
    assert!(!document.private);

    // A fragment is the same document; another one uncovers the view and
    // lets the PDF go.
    commit_url(&mut shell, id, "https://docs.example/a/report.pdf#page=2");
    assert_eq!(tab_view(&screen, id).pdf, Some(serial));
    commit_url(&mut shell, id, "https://docs.example/a/");
    assert_eq!(tab_view(&screen, id).pdf, None);
    assert_eq!(engine.last_layout(), [id.to_string()]);
    assert!(document_of(&mut shell, id).is_none());
}

#[test]
fn bytes_that_come_before_their_commit_wait_for_it_and_no_other() {
    let (mut shell, engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://docs.example/");

    shell.handle(received(id, "https://docs.example/b.pdf", "early"));
    assert_eq!(tab_view(&screen, id).pdf, None);
    assert_eq!(engine.last_layout(), [id.to_string()]);

    commit_url(&mut shell, id, "https://docs.example/b.pdf");
    assert!(tab_view(&screen, id).pdf.is_some());
    assert!(engine.last_layout().is_empty());

    // Bytes for an address the tab then does not commit are dropped.
    commit_url(&mut shell, id, "https://docs.example/");
    shell.handle(received(id, "https://docs.example/c.pdf", "never"));
    commit_url(&mut shell, id, "https://docs.example/d.html");
    assert_eq!(tab_view(&screen, id).pdf, None);
    assert!(document_of(&mut shell, id).is_none());
}

#[test]
fn a_reload_of_the_same_pdf_brings_a_new_document_and_keeps_the_cover() {
    let (mut shell, _engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://docs.example/r.pdf");
    shell.handle(received(id, "https://docs.example/r.pdf", "v1"));
    let first = tab_view(&screen, id).pdf.unwrap();

    commit_url(&mut shell, id, "https://docs.example/r.pdf");
    assert_eq!(tab_view(&screen, id).pdf, Some(first));
    shell.handle(received(id, "https://docs.example/r.pdf", "v2"));
    let second = tab_view(&screen, id).pdf.unwrap();
    assert_ne!(first, second);
    assert_eq!(
        document_of(&mut shell, id).unwrap().bytes.as_bytes(),
        b"%PDF-1.7\nv2"
    );
}

#[test]
fn refused_addresses_unknown_tabs_and_uncommitted_views_are_ignored() {
    let (mut shell, _engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    let id = active_id(&screen);
    // A new tab with no page has no view to cover.
    shell.handle(received(id, "https://docs.example/x.pdf", "x"));
    assert_eq!(tab_view(&screen, id).pdf, None);

    navigate_and_commit(&mut shell, id, "https://docs.example/");
    for url in ["file:///C:/x.pdf", "not a url", "javascript:alert(1)"] {
        shell.handle(received(id, url, "x"));
    }
    shell.handle(received(ItemId::generate(), "https://docs.example/", "x"));
    assert_eq!(tab_view(&screen, id).pdf, None);
    assert!(document_of(&mut shell, id).is_none());
    assert!(document_of(&mut shell, ItemId::generate()).is_none());
}

#[test]
fn the_reader_answers_print_save_and_zoom_keys_for_its_document() {
    let (mut shell, _engine, screen) = setup();
    let commands = Arc::new(Mutex::new(Vec::new()));
    let sink = commands.clone();
    let projections = std::mem::replace(&mut shell.emit, Box::new(|_| {}));
    shell.emit = Box::new(move |projection| {
        if let Projection::UiCommand(id) = &projection {
            sink.lock().unwrap().push(id.clone());
        }
        projections(projection);
    });
    shell.handle(Command::Bootstrap);
    let id = active_id(&screen);
    navigate_and_commit(&mut shell, id, "https://docs.example/p.pdf");

    // Before the reader covers the page, the page answers.
    let _ = shell.handle_operation(Command::Run("page.print".into()));
    assert!(commands
        .lock()
        .unwrap()
        .iter()
        .all(|c| !c.starts_with("pdf.")));

    shell.handle(received(id, "https://docs.example/p.pdf", "p"));
    for key in [
        "page.print",
        "page.save",
        "zoom.in",
        "zoom.out",
        "zoom.reset",
    ] {
        let answer = shell.handle_operation(Command::Run(key.into()));
        assert_eq!(answer.outcome, OperationOutcome::Applied, "{key}");
    }
    let seen: Vec<String> = commands
        .lock()
        .unwrap()
        .iter()
        .filter(|c| c.starts_with("pdf."))
        .cloned()
        .collect();
    assert_eq!(
        seen,
        [
            "pdf.print",
            "pdf.save",
            "pdf.zoomIn",
            "pdf.zoomOut",
            "pdf.zoomReset"
        ]
    );
}

#[test]
fn a_pdf_from_this_computer_opens_in_a_reader_tab_that_is_never_saved() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, _engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let page = active_id(&screen);
    navigate_and_commit(&mut shell, page, "docs.example");

    shell.handle(Command::OpenPdf {
        name: "Contract.pdf".into(),
        bytes: pdf("local"),
    });
    let tab = active_id(&screen);
    assert_ne!(tab, page);
    let state = shell.items.tab(tab).unwrap();
    assert_eq!(
        state.content,
        TabContent::BrowserOwned(BrowserOwnedTab::Pdf)
    );
    assert!(state.url.is_none());
    assert_eq!(state.title, "Contract.pdf");
    assert_eq!(
        tab_view(&screen, tab).content,
        zephium_ipc::TabContentView::Pdf
    );
    assert_eq!(shell.active_browser_page(), Some(crate::BrowserPage::Pdf));
    let document = document_of(&mut shell, tab).expect("the tab's document");
    assert_eq!(document.url, None);
    assert_eq!(document.bytes.as_bytes(), b"%PDF-1.7\nlocal");

    let named = shell.handle_operation(Command::ShowBrowserPage(Some(crate::BrowserPage::Pdf)));
    assert_eq!(named.outcome, OperationOutcome::Rejected);

    shell.persist();
    let saved = store.saved.lock().unwrap().clone().expect("a session save");
    assert!(saved.items.iter().all(|item| item.id != tab));

    // Closing the tab lets its document go.
    let _ = shell.handle_operation(Command::Close(tab));
    assert!(document_of(&mut shell, tab).is_none());
}

#[test]
fn the_reader_view_lays_the_page_aside_until_it_closes_or_the_document_leaves() {
    let (mut shell, engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    let id = active_id(&screen);
    // A tab with no page has nothing to cover.
    shell.handle(Command::ReaderCover {
        tab: id,
        covered: true,
    });
    navigate_and_commit(&mut shell, id, "https://news.example/story");
    assert_eq!(engine.last_layout(), [id.to_string()]);

    shell.handle(Command::ReaderCover {
        tab: id,
        covered: true,
    });
    assert!(
        engine.last_layout().is_empty(),
        "the view keeps its history off the stage"
    );
    // A fragment is the same document; closing the reader brings it back.
    commit_url(&mut shell, id, "https://news.example/story#comments");
    assert!(engine.last_layout().is_empty());
    shell.handle(Command::ReaderCover {
        tab: id,
        covered: false,
    });
    assert_eq!(engine.last_layout(), [id.to_string()]);

    // Another document uncovers the view by itself.
    shell.handle(Command::ReaderCover {
        tab: id,
        covered: true,
    });
    assert!(engine.last_layout().is_empty());
    commit_url(&mut shell, id, "https://news.example/next");
    assert_eq!(engine.last_layout(), [id.to_string()]);

    // Only the tab in front may be covered.
    shell.handle(Command::ReaderCover {
        tab: ItemId::generate(),
        covered: true,
    });
    assert_eq!(engine.last_layout(), [id.to_string()]);
}
