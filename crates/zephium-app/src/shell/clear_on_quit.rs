//! Fork (T-956): clear chosen browsing data kinds or sites when Zephium quits.

use std::sync::mpsc;
use std::time::Instant;

use super::*;

use zephium_core::browsing_data::{
    site_origin, EngineDataCall, EngineDataCompletion, EngineDataKinds, EngineDataReply,
};
use zephium_core::clear_on_quit::{parse_clear_on_quit, ClearOnQuitRule};
use zephium_core::downloads::{DownloadCall, DownloadCompletion, DownloadResponse};
use zephium_ipc::{HistoryCall, HistoryRange, HistoryResponse};

impl Shell {
    /// Run configured clear-on-quit rules for every persistent non-private
    /// profile before session persistence, bounded by `deadline`.
    pub(super) fn run_clear_on_quit_until(&mut self, deadline: Instant) {
        let Some(raw) = self.store.app_setting("privacy.clear-on-quit") else {
            return;
        };
        if raw.is_empty() {
            return;
        }
        let Some(rules) = parse_clear_on_quit(&raw) else {
            return;
        };
        for (profile, rule) in rules {
            if !rule.is_active() {
                continue;
            }
            let partition = match self.profiles.get(profile).map(|p| p.kind) {
                Some(ProfileKind::Named) => Partition::Persistent(profile),
                Some(ProfileKind::Default) => Partition::Default(profile),
                Some(ProfileKind::Incognito) | None => continue,
            };
            self.clear_profile_on_quit(profile, partition, &rule, deadline);
        }
    }

    fn clear_profile_on_quit(
        &mut self,
        profile: ProfileId,
        partition: Partition,
        rule: &ClearOnQuitRule,
        deadline: Instant,
    ) {
        let kinds_label = if !rule.kinds.is_empty() {
            rule.kinds.join(",")
        } else {
            "sites".to_owned()
        };
        if Instant::now() >= deadline {
            crate::diagnostic!(
                "clear-on-quit: profile={} kinds={} ok=false",
                profile,
                kinds_label
            );
            return;
        }

        let (tx, rx) = mpsc::channel::<bool>();
        let mut expected = 0usize;

        if !rule.sites.is_empty() {
            let tx_backup = tx.clone();
            if self.store.discard_session_backup(
                profile,
                Box::new(move |cleared| {
                    let _ = tx_backup.send(cleared);
                }),
            ) {
                expected += 1;
            }
            for site in &rule.sites {
                let mut origins = Vec::new();
                for id in self.items.view_ids() {
                    let open = (self.profile_of_item(id) == Some(profile))
                        .then(|| self.items.tab(id).and_then(|tab| tab.url.as_ref()))
                        .flatten()
                        .and_then(|url| site_origin(url.as_str(), site));
                    if let Some(open) = open.filter(|open| !origins.contains(open)) {
                        origins.push(open);
                    }
                }
                let tx_site = tx.clone();
                expected += 1;
                self.engine.browsing_data_call(
                    partition,
                    EngineDataCall::ForgetSite {
                        site: site.clone(),
                        origins,
                    },
                    EngineDataCompletion::new(move |reply| {
                        let _ = tx_site.send(matches!(
                            reply,
                            EngineDataReply::Cleared | EngineDataReply::PartlyCleared
                        ));
                    }),
                );
            }
        }

        if !rule.kinds.is_empty() {
            let history = rule.has_kind("history");
            let cookies = rule.has_kind("cookies") || rule.has_kind("site-data");
            let cache = rule.has_kind("cache");
            let downloads = rule.has_kind("downloads");
            let kinds = EngineDataKinds {
                history,
                site_data: cookies,
                cache,
            };

            if cookies && rule.sites.is_empty() {
                let tx_backup = tx.clone();
                if self.store.discard_session_backup(
                    profile,
                    Box::new(move |cleared| {
                        let _ = tx_backup.send(cleared);
                    }),
                ) {
                    expected += 1;
                }
            }
            if !kinds.is_empty() {
                let tx_engine = tx.clone();
                expected += 1;
                self.engine.browsing_data_call(
                    partition,
                    EngineDataCall::Clear { kinds, since: None },
                    EngineDataCompletion::new(move |reply| {
                        let _ = tx_engine.send(reply == EngineDataReply::Cleared);
                    }),
                );
            }
            if downloads {
                let tx_dl = tx.clone();
                expected += 1;
                self.engine.download_call(
                    partition,
                    DownloadCall::Clear,
                    DownloadCompletion::new(move |response| {
                        let _ = tx_dl.send(matches!(response, DownloadResponse::Applied));
                    }),
                );
            }
            if history {
                let tx_hist = tx.clone();
                expected += 1;
                self.history_call(
                    profile,
                    HistoryCall::Clear {
                        range: HistoryRange::Everything,
                    },
                    crate::api::HistoryCompletion::new(move |response| {
                        let _ = tx_hist.send(matches!(response, HistoryResponse::Removed { .. }));
                    }),
                );
            }
        }

        drop(tx);
        let mut ok = true;
        for _ in 0..expected {
            let remaining = deadline.saturating_duration_since(Instant::now());
            match rx.recv_timeout(remaining) {
                Ok(true) => {}
                Ok(false) | Err(_) => {
                    ok = false;
                    break;
                }
            }
        }

        crate::diagnostic!(
            "clear-on-quit: profile={} kinds={} ok={}",
            profile,
            kinds_label,
            ok
        );
    }
}
