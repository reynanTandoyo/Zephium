//! Fork (T-837): Zephium's own CPU, memory and GPU use for the Resources
//! tool. Privileged chrome only (`CallerPolicy::Main`). Nothing is measured
//! unless the chrome asks: it calls `resources_sample` about once a second
//! while the tool is open and `resources_stop` when it closes, which drops
//! the sampler. Diagnostics carry no titles and no URLs; tab titles go to
//! the privileged chrome only.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};
use specta::Type;
use tauri::{Manager, WebviewWindow};
use zephium_engine::process_use::{CounterSample, PidUse, ProcessOwner, ProcessRole};

use crate::{authorize, write_diagnostic, CallerPolicy};

/// More groups than this are never sent; the rest are folded into
/// `Background`.
const GROUP_LIMIT: usize = 256;

/// What a process, or a group of them, uses. `None` means not read, never
/// zero.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize, Type)]
pub struct ResourceUse {
    pub cpu_percent: Option<f32>,
    #[specta(type = f64)]
    pub memory_bytes: u64,
    pub gpu_percent: Option<f32>,
    #[specta(type = Option<f64>)]
    pub gpu_memory_bytes: Option<u64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, Type)]
#[serde(rename_all = "snake_case")]
pub enum ResourceGroupKind {
    /// Zephium's own process.
    App,
    /// The window's own web views: sidebar, Mail, Calendar, Ask and tools.
    Interface,
    /// The web engine's browser processes.
    Browser,
    Gpu,
    Utility,
    /// Renderers that host no tab: extensions and background pages.
    Background,
    Tab,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct ResourceGroupView {
    pub kind: ResourceGroupKind,
    /// Set for `Tab` groups.
    pub tab_id: Option<String>,
    pub title: Option<String>,
    pub processes: u32,
    pub usage: ResourceUse,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
pub struct ResourcesView {
    pub total: ResourceUse,
    pub groups: Vec<ResourceGroupView>,
    pub gpu_available: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Type)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ResourcesResponse {
    Ok {
        view: ResourcesView,
    },
    /// This system cannot measure yet (macOS).
    Unsupported,
    /// A sample is already running.
    Busy,
    Unavailable,
}

/// One group being added up.
#[derive(Default)]
struct Sum {
    usage: PidUse,
    pids: std::collections::HashSet<u32>,
    title: Option<String>,
}

fn add_opt<T: std::ops::Add<Output = T>>(a: Option<T>, b: Option<T>) -> Option<T> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a + b),
        (a, None) => a,
        (None, b) => b,
    }
}

impl Sum {
    /// Adds `1 / share` of `usage`: a renderer shared by several tabs gives
    /// each its even part.
    fn add(&mut self, pid: u32, usage: &PidUse, share: usize) {
        let share = share.max(1);
        self.pids.insert(pid);
        self.usage.memory_bytes += usage.memory_bytes / share as u64;
        self.usage.cpu_percent = add_opt(
            self.usage.cpu_percent,
            usage.cpu_percent.map(|v| v / share as f32),
        );
        self.usage.gpu_percent = add_opt(
            self.usage.gpu_percent,
            usage.gpu_percent.map(|v| v / share as f32),
        );
        self.usage.gpu_memory_bytes = add_opt(
            self.usage.gpu_memory_bytes,
            usage.gpu_memory_bytes.map(|v| v / share as u64),
        );
    }

    fn fold(&mut self, other: Sum) {
        self.pids.extend(other.pids);
        self.usage.memory_bytes += other.usage.memory_bytes;
        self.usage.cpu_percent = add_opt(self.usage.cpu_percent, other.usage.cpu_percent);
        self.usage.gpu_percent = add_opt(self.usage.gpu_percent, other.usage.gpu_percent);
        self.usage.gpu_memory_bytes =
            add_opt(self.usage.gpu_memory_bytes, other.usage.gpu_memory_bytes);
    }

    fn view(self, kind: ResourceGroupKind, tab_id: Option<String>) -> ResourceGroupView {
        ResourceGroupView {
            kind,
            tab_id,
            title: self.title,
            processes: u32::try_from(self.pids.len()).unwrap_or(u32::MAX),
            usage: use_of(&self.usage),
        }
    }
}

fn use_of(usage: &PidUse) -> ResourceUse {
    ResourceUse {
        cpu_percent: usage.cpu_percent,
        memory_bytes: usage.memory_bytes,
        gpu_percent: usage.gpu_percent,
        gpu_memory_bytes: usage.gpu_memory_bytes,
    }
}

/// Zephium's use as a total and as groups. `tree` is Zephium's process and
/// everything below it. A process no page environment lists is one of the
/// window's own web views (`Interface`); owners outside the tree are
/// ignored; each tab gets its even share of every renderer it shares.
#[cfg_attr(not(target_os = "windows"), allow(dead_code))]
fn assemble(
    app_pid: u32,
    tree: &[u32],
    owners: &[ProcessOwner],
    sample: &CounterSample,
) -> ResourcesView {
    let mut total = Sum::default();
    let (mut app, mut interface, mut browser, mut gpu, mut utility, mut background) = (
        Sum::default(),
        Sum::default(),
        Sum::default(),
        Sum::default(),
        Sum::default(),
        Sum::default(),
    );
    // Tabs in first-seen order, so the result never depends on hashing.
    let mut tabs: Vec<(String, Sum)> = Vec::new();
    let mut counted = std::collections::HashSet::new();
    for &pid in tree {
        if !counted.insert(pid) {
            continue;
        }
        let Some(usage) = sample.per_pid.get(&pid) else {
            continue;
        };
        total.add(pid, usage, 1);
        let owner = owners.iter().find(|owner| owner.pid == pid);
        match owner {
            _ if pid == app_pid => app.add(pid, usage, 1),
            None => interface.add(pid, usage, 1),
            Some(owner) => match owner.role {
                ProcessRole::Renderer if owner.pages.is_empty() => background.add(pid, usage, 1),
                ProcessRole::Renderer => {
                    for page in &owner.pages {
                        let key = page.tab.to_string();
                        let at = tabs
                            .iter()
                            .position(|(id, _)| *id == key)
                            .unwrap_or_else(|| {
                                tabs.push((key, Sum::default()));
                                tabs.len() - 1
                            });
                        let sum = &mut tabs[at].1;
                        sum.add(pid, usage, owner.pages.len());
                        if sum.title.as_deref().is_none_or(str::is_empty) {
                            sum.title = Some(page.title.clone());
                        }
                    }
                }
                ProcessRole::Browser => browser.add(pid, usage, 1),
                ProcessRole::Gpu => gpu.add(pid, usage, 1),
                ProcessRole::Utility | ProcessRole::Other => utility.add(pid, usage, 1),
            },
        }
    }
    // Summing every process's busiest engine can pass one whole engine.
    total.usage.gpu_percent = total.usage.gpu_percent.map(|value| value.min(100.0));
    let fixed = 6;
    if tabs.len() + fixed > GROUP_LIMIT {
        tabs.sort_by(|a, b| {
            b.1.usage
                .memory_bytes
                .cmp(&a.1.usage.memory_bytes)
                .then(a.0.cmp(&b.0))
        });
        for (_, rest) in tabs.split_off(GROUP_LIMIT - fixed) {
            background.fold(rest);
        }
    }
    let mut groups = Vec::new();
    for (kind, sum) in [
        (ResourceGroupKind::App, app),
        (ResourceGroupKind::Interface, interface),
        (ResourceGroupKind::Browser, browser),
        (ResourceGroupKind::Gpu, gpu),
        (ResourceGroupKind::Utility, utility),
        (ResourceGroupKind::Background, background),
    ] {
        if !sum.pids.is_empty() {
            groups.push(sum.view(kind, None));
        }
    }
    for (id, sum) in tabs {
        groups.push(sum.view(ResourceGroupKind::Tab, Some(id)));
    }
    ResourcesView {
        total: use_of(&total.usage),
        groups,
        gpu_available: sample.gpu_available,
    }
}

/// The measuring state. Present from startup but idle: the sampler exists
/// only between a first `resources_sample` and `resources_stop`.
pub(crate) struct ResourcesState {
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    engine: Arc<zephium_engine::WebviewEngine>,
    #[cfg(target_os = "windows")]
    sampler: Mutex<Option<zephium_engine::process_use::ProcessCounters>>,
    /// Counts stops, so a sample that was running during one cannot bring
    /// the sampler back.
    epoch: AtomicU64,
    #[cfg_attr(not(target_os = "windows"), allow(dead_code))]
    gpu_warned: AtomicBool,
}

pub(crate) fn install(app: &tauri::AppHandle, engine: Arc<zephium_engine::WebviewEngine>) {
    app.manage(ResourcesState {
        engine,
        #[cfg(target_os = "windows")]
        sampler: Mutex::new(None),
        epoch: AtomicU64::new(0),
        gpu_warned: AtomicBool::new(false),
    });
}

#[tauri::command]
#[specta::specta]
pub(crate) async fn resources_sample(
    caller: WebviewWindow,
    app: tauri::AppHandle,
) -> ResourcesResponse {
    if !authorize(&caller, CallerPolicy::Main, "resources_sample") || crate::shutdown_started(&app)
    {
        return ResourcesResponse::Unavailable;
    }
    static ADMISSION: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(1);
    let Ok(_permit) = ADMISSION.try_acquire() else {
        return ResourcesResponse::Busy;
    };
    sample(&app).await
}

#[cfg(not(target_os = "windows"))]
async fn sample(_app: &tauri::AppHandle) -> ResourcesResponse {
    ResourcesResponse::Unsupported
}

#[cfg(target_os = "windows")]
async fn sample(app: &tauri::AppHandle) -> ResourcesResponse {
    use zephium_engine::process_use::{process_tree, ProcessCounters};

    let Some(state) = app.try_state::<ResourcesState>() else {
        return ResourcesResponse::Unavailable;
    };
    let epoch = state.epoch.load(Ordering::Acquire);
    let (send, receive) = tokio::sync::oneshot::channel();
    state.engine.process_owners(move |owners| {
        let _ = send.send(owners);
    });
    let owners = match tokio::time::timeout(std::time::Duration::from_secs(2), receive).await {
        Ok(Ok(owners)) => owners,
        _ => {
            write_diagnostic(format_args!("resources: engine did not list its processes"));
            Vec::new()
        }
    };
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<ResourcesState>();
        let app_pid = std::process::id();
        let tree = process_tree(app_pid);
        if tree.is_empty() {
            write_diagnostic(format_args!("resources: process tree unavailable"));
            return ResourcesResponse::Unavailable;
        }
        let Ok(mut sampler) = state.sampler.lock() else {
            return ResourcesResponse::Unavailable;
        };
        // A stop that came while this sample ran has ended the measuring.
        if state.epoch.load(Ordering::Acquire) != epoch {
            return ResourcesResponse::Unavailable;
        }
        let sample = sampler
            .get_or_insert_with(ProcessCounters::new)
            .sample(&tree);
        if !sample.gpu_available && !state.gpu_warned.swap(true, Ordering::AcqRel) {
            write_diagnostic(format_args!("resources: gpu counters unavailable"));
        }
        ResourcesResponse::Ok {
            view: assemble(app_pid, &tree, &owners, &sample),
        }
    })
    .await
    .unwrap_or(ResourcesResponse::Unavailable)
}

/// Ends the measuring: the sampler is dropped, which closes its counter
/// query and forgets the processor times.
#[tauri::command]
#[specta::specta]
pub(crate) fn resources_stop(caller: WebviewWindow, app: tauri::AppHandle) {
    if !authorize(&caller, CallerPolicy::Main, "resources_stop") {
        return;
    }
    let Some(state) = app.try_state::<ResourcesState>() else {
        return;
    };
    state.epoch.fetch_add(1, Ordering::AcqRel);
    state.gpu_warned.store(false, Ordering::Release);
    #[cfg(target_os = "windows")]
    {
        let mut sampler = state
            .sampler
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *sampler = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use zephium_core::ids::ItemId;
    use zephium_engine::process_use::OwnedPage;

    const APP: u32 = 1;

    fn used(memory: u64, cpu: Option<f32>) -> PidUse {
        PidUse {
            cpu_percent: cpu,
            memory_bytes: memory,
            gpu_percent: None,
            gpu_memory_bytes: None,
        }
    }

    fn sample(rows: &[(u32, PidUse)]) -> CounterSample {
        CounterSample {
            per_pid: rows.iter().copied().collect(),
            gpu_available: true,
        }
    }

    fn page(n: u128, title: &str) -> OwnedPage {
        OwnedPage {
            tab: ItemId::from(n),
            title: title.to_string(),
        }
    }

    fn owner(pid: u32, role: ProcessRole, pages: Vec<OwnedPage>) -> ProcessOwner {
        ProcessOwner { pid, role, pages }
    }

    fn kinds(view: &ResourcesView) -> Vec<ResourceGroupKind> {
        view.groups.iter().map(|group| group.kind).collect()
    }

    #[test]
    fn the_app_an_unowned_process_and_the_roles_get_their_groups() {
        let tree = [APP, 2, 3, 4, 5, 6, 7];
        let counters = sample(&[
            (APP, used(100, Some(1.0))),
            (2, used(10, Some(2.0))),
            (3, used(20, None)),
            (4, used(30, None)),
            (5, used(40, None)),
            (6, used(50, None)),
            (7, used(60, None)),
        ]);
        let owners = [
            owner(3, ProcessRole::Browser, vec![]),
            owner(4, ProcessRole::Gpu, vec![]),
            owner(5, ProcessRole::Utility, vec![]),
            owner(6, ProcessRole::Other, vec![]),
            owner(7, ProcessRole::Renderer, vec![]),
        ];
        let view = assemble(APP, &tree, &owners, &counters);
        assert_eq!(
            kinds(&view),
            [
                ResourceGroupKind::App,
                ResourceGroupKind::Interface,
                ResourceGroupKind::Browser,
                ResourceGroupKind::Gpu,
                ResourceGroupKind::Utility,
                ResourceGroupKind::Background,
            ]
        );
        assert_eq!(view.groups[0].usage.memory_bytes, 100);
        assert_eq!(view.groups[1].usage.memory_bytes, 10);
        // Utility holds both the utility and the other process.
        assert_eq!(view.groups[4].processes, 2);
        assert_eq!(view.groups[4].usage.memory_bytes, 90);
        assert_eq!(view.groups[5].usage.memory_bytes, 60);
    }

    #[test]
    fn the_total_is_the_tree_sum_with_nothing_counted_twice() {
        let tree = [APP, 2, 2, 3];
        let counters = sample(&[
            (APP, used(100, Some(1.0))),
            (2, used(50, Some(2.0))),
            (3, used(25, Some(3.0))),
            (99, used(1_000, Some(50.0))),
        ]);
        let owners = [
            owner(2, ProcessRole::Renderer, vec![page(1, "a"), page(2, "b")]),
            // Outside the tree: ignored.
            owner(99, ProcessRole::Gpu, vec![]),
        ];
        let view = assemble(APP, &tree, &owners, &counters);
        assert_eq!(view.total.memory_bytes, 175);
        assert_eq!(view.total.cpu_percent, Some(6.0));
        assert!(!kinds(&view).contains(&ResourceGroupKind::Gpu));
    }

    #[test]
    fn a_renderer_shared_by_two_tabs_splits_evenly() {
        let counters = sample(&[(APP, used(0, None)), (2, used(100, Some(10.0)))]);
        let owners = [owner(
            2,
            ProcessRole::Renderer,
            vec![page(1, "First"), page(2, "Second")],
        )];
        let view = assemble(APP, &[APP, 2], &owners, &counters);
        let tabs: Vec<_> = view
            .groups
            .iter()
            .filter(|group| group.kind == ResourceGroupKind::Tab)
            .collect();
        assert_eq!(tabs.len(), 2);
        for tab in &tabs {
            assert_eq!(tab.usage.memory_bytes, 50);
            assert_eq!(tab.usage.cpu_percent, Some(5.0));
            assert_eq!(tab.processes, 1);
        }
        assert_eq!(tabs[0].title.as_deref(), Some("First"));
        assert_eq!(tabs[0].tab_id, Some(ItemId::from(1).to_string()));
    }

    #[test]
    fn a_tab_hosted_by_two_renderers_sums_both_shares() {
        let counters = sample(&[
            (APP, used(0, None)),
            (2, used(100, Some(10.0))),
            (3, used(40, Some(2.0))),
        ]);
        let owners = [
            owner(
                2,
                ProcessRole::Renderer,
                vec![page(1, "One"), page(2, "Two")],
            ),
            owner(3, ProcessRole::Renderer, vec![page(1, "One")]),
        ];
        let view = assemble(APP, &[APP, 2, 3], &owners, &counters);
        let one = view
            .groups
            .iter()
            .find(|group| group.tab_id == Some(ItemId::from(1).to_string()))
            .expect("tab one");
        assert_eq!(one.usage.memory_bytes, 90);
        assert_eq!(one.usage.cpu_percent, Some(7.0));
        assert_eq!(one.processes, 2);
    }

    #[test]
    fn cpu_stays_unread_until_a_process_has_a_value() {
        let counters = sample(&[(APP, used(10, None)), (2, used(10, None))]);
        let view = assemble(APP, &[APP, 2], &[], &counters);
        assert_eq!(view.total.cpu_percent, None);
        assert_eq!(view.total.memory_bytes, 20);
    }

    #[test]
    fn total_gpu_never_passes_one_hundred() {
        let busy = PidUse {
            gpu_percent: Some(80.0),
            gpu_memory_bytes: Some(5),
            ..used(1, None)
        };
        let counters = sample(&[(APP, busy), (2, busy)]);
        let view = assemble(APP, &[APP, 2], &[], &counters);
        assert_eq!(view.total.gpu_percent, Some(100.0));
        assert_eq!(view.total.gpu_memory_bytes, Some(10));
    }

    #[test]
    fn the_group_count_is_bounded_and_the_rest_is_background() {
        let mut rows = vec![(APP, used(1, None))];
        let mut tree = vec![APP];
        let mut owners = Vec::new();
        for n in 0..400_u32 {
            let pid = n + 10;
            rows.push((pid, used(u64::from(n) + 1, None)));
            tree.push(pid);
            owners.push(owner(
                pid,
                ProcessRole::Renderer,
                vec![page(u128::from(n) + 1, "t")],
            ));
        }
        let view = assemble(APP, &tree, &owners, &sample(&rows));
        assert!(view.groups.len() <= GROUP_LIMIT);
        assert!(kinds(&view).contains(&ResourceGroupKind::Background));
        let shown: u64 = view
            .groups
            .iter()
            .map(|group| group.usage.memory_bytes)
            .sum();
        assert_eq!(shown, view.total.memory_bytes);
    }

    #[test]
    fn titles_are_kept_for_the_chrome() {
        let counters = sample(&[(APP, used(0, None)), (2, used(10, None))]);
        let owners = [owner(2, ProcessRole::Renderer, vec![page(1, "Inbox")])];
        let view = assemble(APP, &[APP, 2], &owners, &counters);
        assert_eq!(view.groups.last().unwrap().title.as_deref(), Some("Inbox"));
    }

    #[test]
    fn the_wire_shape_names_its_status() {
        let json = serde_json::to_string(&ResourcesResponse::Unsupported).unwrap();
        assert_eq!(json, r#"{"status":"unsupported"}"#);
        let json = serde_json::to_string(&ResourcesResponse::Busy).unwrap();
        assert_eq!(json, r#"{"status":"busy"}"#);
    }
}

/// Fork (T-938): the UI thread's stack reserve, which `build.rs` raises from
/// the 1 MiB Windows default. Test binaries are linked with the same flag.
#[cfg(all(test, windows))]
mod stack_reserve_tests {
    #[test]
    fn the_ui_thread_reserves_eight_mib_of_stack() {
        let image = std::fs::read(std::env::current_exe().unwrap()).unwrap();
        let word = |at: usize| u32::from_le_bytes(image[at..at + 4].try_into().unwrap());
        let header = word(0x3c) as usize;
        assert_eq!(&image[header..header + 4], b"PE\0\0");
        let optional = header + 24;
        // PE32+ keeps SizeOfStackReserve at offset 72 of the optional header.
        assert_eq!(
            u16::from_le_bytes([image[optional], image[optional + 1]]),
            0x20b
        );
        let reserve = u64::from_le_bytes(image[optional + 72..optional + 80].try_into().unwrap());
        assert!(reserve >= 8 * 1024 * 1024, "stack reserve {reserve}");
    }
}
