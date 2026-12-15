use super::*;
use zephium_core::browsing_data::{EngineDataCall, EngineDataKinds};

#[test]
fn tracking_strips_params_on_navigation_when_enabled_and_skips_when_disabled() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let id = active_id(&screen);

    // Default is on: tracking params are stripped before hitting the engine.
    shell.handle(Command::Navigate {
        id,
        input: "https://example.com/post?a=1&utm_source=feed&fbclid=xyz#sec".into(),
    });
    let calls = engine.calls.lock().unwrap().clone();
    assert!(
        calls
            .iter()
            .any(|call| call.contains("https://example.com/post?a=1#sec")),
        "expected cleaned URL in engine calls, got {calls:?}"
    );

    // Turning privacy.strip-tracking off leaves tracking params intact.
    assert!(store.set_app_setting("privacy.strip-tracking".into(), "false".into()));
    engine.calls.lock().unwrap().clear();
    shell.handle(Command::Navigate {
        id,
        input: "https://example.com/post?a=1&utm_source=feed#sec".into(),
    });
    let calls = engine.calls.lock().unwrap().clone();
    assert!(
        calls
            .iter()
            .any(|call| call.contains("https://example.com/post?a=1&utm_source=feed#sec")),
        "expected unmodified URL when disabled, got {calls:?}"
    );
}

#[test]
fn clear_on_quit_runs_engine_clear_and_forget_site_before_persist_on_shutdown() {
    let store = Arc::new(FakeStore::default());
    let (mut shell, engine, _screen) = setup_with(store.clone());
    shell.handle(Command::Bootstrap);
    let profile = shell.windows.focused().unwrap().profile;

    let rule = format!(
        r#"{{"{}":{{"kinds":["cookies","cache"],"sites":["example.com"]}}}}"#,
        profile
    );
    assert!(store.set_app_setting("privacy.clear-on-quit".into(), rule));

    let (ack, done) = sync_channel(1);
    shell.handle(Command::Shutdown {
        deadline: test_shutdown_deadline(),
        ack,
    });
    assert_eq!(done.recv().unwrap(), ShutdownOutcome::Clean);

    let data_calls = engine.data_calls.lock().unwrap().clone();
    assert!(
        data_calls.iter().any(|(_, call)| matches!(
            call,
            EngineDataCall::Clear {
                kinds: EngineDataKinds {
                    history: false,
                    site_data: true,
                    cache: true,
                },
                since: None,
            }
        )),
        "expected EngineDataCall::Clear on shutdown, got {data_calls:?}"
    );
    assert!(
        data_calls.iter().any(|(_, call)| matches!(
            call,
            EngineDataCall::ForgetSite { site, .. } if site == "example.com"
        )),
        "expected EngineDataCall::ForgetSite on shutdown, got {data_calls:?}"
    );
}
