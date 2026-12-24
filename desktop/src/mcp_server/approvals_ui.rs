//! What the main window shows of the approvals an outside AI app waits for
//! (T-1073): the list of cards, the event that carries it, the person's answer,
//! the taskbar attention and the timer that lets old requests run out. The
//! broker holds the truth; the frame only shows cards and posts `{id, approve}`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use tauri::{Manager as _, UserAttentionType};
use zephium_ipc::{McpServerApprovalV1, McpServerAreaV1, McpServerDecisionV1, McpServerRowV1};
use zephium_mcp::server::approvals::Broker;
use zephium_mcp::server::policy::{Area, Risk};

use super::STATE;
use crate::float_card::FLOAT_LABEL;
use crate::MAIN_LABEL;

const EVENT: &str = "zephium:mcp-server-approvals";
/// How often expired requests are looked for while one is pending.
const TICK: Duration = Duration::from_secs(5);
/// Shown when the app row cannot be read.
const UNKNOWN_LABEL: &str = "-";

/// The pending approvals changed; this is the whole list.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "zephium:mcp-server-approvals")]
pub(crate) struct McpServerApprovals(Vec<McpServerApprovalV1>);

fn area_to_ipc(area: Area) -> McpServerAreaV1 {
    match area {
        Area::Mail => McpServerAreaV1::Mail,
        Area::Calendar => McpServerAreaV1::Calendar,
        Area::Browse => McpServerAreaV1::Browse,
    }
}

/// The cards of the pending requests, oldest first. `label` names the app of an
/// id, `kind` gives the area and class of a tool; a tool it does not know has
/// no card.
#[cfg(any(feature = "work-product", test))]
fn views_of(
    broker: &Broker,
    label: &dyn Fn(&str) -> Option<String>,
    kind: &dyn Fn(&str) -> Option<(Area, Risk)>,
    now: Instant,
) -> Vec<McpServerApprovalV1> {
    broker
        .pending(now)
        .into_iter()
        .filter_map(|request| {
            let (area, risk) = kind(&request.tool)?;
            Some(McpServerApprovalV1 {
                app_label: label(&request.app_id).unwrap_or_else(|| UNKNOWN_LABEL.to_owned()),
                area: area_to_ipc(area),
                risk: risk.as_str().to_owned(),
                label: request.preview.label,
                rows: request
                    .preview
                    .rows
                    .into_iter()
                    .map(|(label, value)| McpServerRowV1 { label, value })
                    .collect(),
                body: request.preview.body,
                expires_in_ms: u32::try_from(request.expires_in_ms).unwrap_or(u32::MAX),
                id: request.id,
            })
        })
        .collect()
}

/// The class a waiting request is shown with. Only outward and destructive
/// calls ask, so one whose row says less is a step in the agent tab that was
/// raised to outward (it submits, signs in or buys).
#[cfg(any(feature = "work-product", test))]
fn asked_risk(row: Risk) -> Risk {
    match row {
        Risk::Destructive => Risk::Destructive,
        _ => Risk::Outward,
    }
}

/// The cards to show now.
#[cfg(feature = "work-product")]
pub(super) fn views(now: Instant) -> Vec<McpServerApprovalV1> {
    use zephium_core::ports::store::Store as _;
    use zephium_work_composition::page_assist::app_tools::AppTools as _;

    let Some(state) = STATE.get() else {
        return Vec::new();
    };
    let specs = state.tools.specs();
    let label = |app_id: &str| {
        state
            .store
            .find_mcp_app(app_id.to_owned())
            .flatten()
            .map(|app| app.label)
    };
    let kind = |tool: &str| {
        let entry = super::catalog::entry(tool)?;
        let spec = super::catalog::inner_spec(entry, &specs)?;
        Some((entry.area, asked_risk(super::catalog::risk(entry, spec))))
    };
    views_of(&state.broker, &label, &kind, now)
}

/// Without the Ask tool layer nothing ever asks.
#[cfg(not(feature = "work-product"))]
pub(super) fn views(_now: Instant) -> Vec<McpServerApprovalV1> {
    Vec::new()
}

/// Sends the current list to the main window, which announces it, and to the
/// float window, which shows the card (DEC-119). It is queued, so it is safe to
/// call from a session task, a command or the actor's thread.
pub(super) fn emit() {
    let Some(state) = STATE.get() else {
        return;
    };
    tauri::async_runtime::spawn(async move {
        let list = views(Instant::now());
        let list = McpServerApprovals(list);
        crate::emit_to_privileged(&state.app, MAIN_LABEL, EVENT, &list);
        // The float window is built on first use.
        if state.app.get_webview_window(FLOAT_LABEL).is_some() {
            crate::emit_to_privileged(&state.app, FLOAT_LABEL, EVENT, &list);
        }
        super::commands::emit_changed(&state.app);
    });
}

/// The main window came to the front: announce requests that still wait, so a
/// card refused while another app was in front opens now.
pub(crate) fn owner_active() {
    let waits = STATE
        .get()
        .is_some_and(|state| !state.broker.pending(Instant::now()).is_empty());
    if waits {
        emit();
    }
}

/// A new request waits: show it, ask for attention when Zephium is not in
/// front, and watch it run out.
#[cfg(feature = "work-product")]
pub(super) fn requested() {
    let Some(state) = STATE.get() else {
        return;
    };
    emit();
    if let Some(window) = state.app.get_webview_window(MAIN_LABEL) {
        if !window.is_focused().unwrap_or(false) {
            let _ = window.request_user_attention(Some(UserAttentionType::Informational));
        }
    }
    start_timer();
}

/// One timer at a time; it ends when nothing is pending.
#[cfg(feature = "work-product")]
fn start_timer() {
    static TICKING: AtomicBool = AtomicBool::new(false);
    let Some(state) = STATE.get() else {
        return;
    };
    if TICKING.swap(true, Ordering::SeqCst) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let mut before = state.broker.pending(Instant::now()).len();
        loop {
            tokio::time::sleep(TICK).await;
            // Listing also ends what ran out of time.
            let left = state.broker.pending(Instant::now()).len();
            if left != before {
                emit();
                before = left;
            }
            if left == 0 {
                TICKING.store(false, Ordering::SeqCst);
                // A request may have arrived while the flag was still set.
                if state.broker.pending(Instant::now()).is_empty()
                    || TICKING.swap(true, Ordering::SeqCst)
                {
                    return;
                }
            }
        }
    });
}

/// The person's answer. A malformed id, a private window in front (the request
/// stays pending) and an unknown or expired request are all `false`.
pub(super) fn decide(
    broker: &Broker,
    decision: &McpServerDecisionV1,
    private: bool,
    now: Instant,
) -> bool {
    decision.validate() && !private && broker.decide(&decision.id, decision.approve, now).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use zephium_mcp::server::approvals::{ConsumeError, Preview};

    fn request(broker: &Broker, now: Instant) -> String {
        let preview = Preview {
            label: "Send".to_owned(),
            rows: vec![("To".to_owned(), "me".to_owned())],
            body: Some("hello".to_owned()),
        };
        broker
            .request("app", "mail_send", &json!({"to": "me"}), preview, now)
            .expect("queued")
            .0
    }

    fn cards(broker: &Broker, now: Instant) -> Vec<McpServerApprovalV1> {
        views_of(
            broker,
            &|_| Some("Claude Code".to_owned()),
            &|_| Some((Area::Mail, Risk::Outward)),
            now,
        )
    }

    fn answer(id: &str, approve: bool) -> McpServerDecisionV1 {
        McpServerDecisionV1 {
            id: id.to_owned(),
            approve,
        }
    }

    #[test]
    fn a_card_carries_the_preview_and_the_time_left() {
        let broker = Broker::new();
        let now = Instant::now();
        let id = request(&broker, now);
        let list = cards(&broker, now);
        assert_eq!(list.len(), 1);
        let card = &list[0];
        assert_eq!(card.id, id);
        assert_eq!(card.app_label, "Claude Code");
        assert_eq!(card.area, McpServerAreaV1::Mail);
        assert_eq!(card.risk, "outward");
        assert_eq!(card.rows[0].value, "me");
        assert_eq!(card.body.as_deref(), Some("hello"));
        assert_eq!(card.expires_in_ms, 120_000);
    }

    #[test]
    fn a_raised_browse_step_is_shown_as_outward() {
        assert_eq!(asked_risk(Risk::Change), Risk::Outward);
        assert_eq!(asked_risk(Risk::Outward), Risk::Outward);
        assert_eq!(asked_risk(Risk::Destructive), Risk::Destructive);
    }

    #[test]
    fn decide_refuses_unknown_ids_and_a_private_window() {
        let broker = Broker::new();
        let now = Instant::now();
        let id = request(&broker, now);
        assert!(!decide(
            &broker,
            &answer("0000000000000000", true),
            false,
            now
        ));
        assert!(!decide(&broker, &answer("nope", true), false, now));
        assert!(!decide(&broker, &answer(&id, true), true, now));
        assert_eq!(cards(&broker, now).len(), 1, "it stays pending");
        assert!(decide(&broker, &answer(&id, true), false, now));
        assert!(!decide(&broker, &answer(&id, true), false, now));
    }

    #[test]
    fn an_approved_id_is_not_good_for_other_arguments() {
        let broker = Broker::new();
        let now = Instant::now();
        let id = request(&broker, now);
        assert!(decide(&broker, &answer(&id, true), false, now));
        assert_eq!(
            broker.consume(&id, "mail_send", &json!({"to": "other"}), now),
            Err(ConsumeError::ArgsMismatch)
        );
    }

    #[test]
    fn stop_all_empties_the_cards() {
        let broker = Broker::new();
        let now = Instant::now();
        request(&broker, now);
        let switch = super::super::Switch::default();
        let sessions = super::super::sessions::Sessions::default();
        super::super::stop_all_parts(&switch, &sessions, &broker);
        assert!(cards(&broker, now).is_empty());
    }
}
