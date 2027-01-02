//! The assistant's commands and its one event. Admission and gating live here; the
//! conversation, the page reads and the model loop belong to the page-assist
//! service in `zephium-work-composition`.
use super::*;
use zephium_ipc::page_assist::*;

/// One change to an assistant conversation.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, tauri_specta::Event)]
#[tauri_specta(event_name = "zephium:page-assist-changed")]
pub(crate) struct PageAssistChanged(pub(crate) PageAssistChangedV1);

const VERSION: u16 = 2;
const EVENT: &str = "zephium:page-assist-changed";

pub(crate) fn allowed(caller: &WebviewWindow, command: &'static str) -> bool {
    authorize(caller, CallerPolicy::Main, command)
}

fn unavailable_status(space: String, tab: Option<String>) -> PageAssistStatusV1 {
    PageAssistStatusV1 {
        version: VERSION,
        space,
        tab,
        availability: PageAssistAvailabilityV1::Unavailable,
        page: None,
        model: None,
        suggestions: Vec::new(),
        selection: None,
        can_pick: false,
        styled: false,
        conversation: PageAssistConversationV1 {
            id: String::new(),
            title: None,
            messages: Vec::new(),
            seq: 0,
        },
    }
}

fn no_styles(tab: String) -> PageStylesV1 {
    PageStylesV1 {
        version: VERSION,
        tab,
        site: None,
        styles: Vec::new(),
    }
}

fn no_profile_styles(profile: String) -> PageStylesAllV1 {
    PageStylesAllV1 {
        version: VERSION,
        profile,
        sites: Vec::new(),
    }
}

fn valid_tab(tab: &str) -> bool {
    (1..=64).contains(&tab.len())
        && tab
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

pub(crate) fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.')
}

#[cfg(feature = "work-product")]
mod product {
    use super::*;
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    use std::time::Instant;
    use zephium_core::ids::ProfileId;
    use zephium_core::ports::engine::Engine as _;
    use zephium_core::ports::store::Store as _;
    use zephium_core::work::model::{WorkModelError, WorkModelRole};
    use zephium_work_composition::page_assist::port::*;
    use zephium_work_composition::page_assist::{PageAssist, Ports};

    static SERVICE: OnceLock<PageAssist> = OnceLock::new();
    static STORE: OnceLock<Arc<zephium_store::SqliteStore>> = OnceLock::new();

    pub(super) fn service() -> Option<&'static PageAssist> {
        SERVICE.get()
    }

    pub(crate) fn store() -> Option<Arc<zephium_store::SqliteStore>> {
        STORE.get().cloned()
    }

    pub(crate) fn engine() -> Option<Arc<zephium_engine::WebviewEngine>> {
        ENGINE.get().cloned()
    }

    /// The live page port the Ask service reads and acts through (T-1090, the
    /// agent tab of outside AI apps). `None` before the engine is up.
    pub(crate) fn page_port() -> Option<Arc<dyn PagePort>> {
        let engine = ENGINE.get().cloned()?;
        Some(Arc::new(DesktopPage { engine }))
    }

    /// A fresh read of one normal tab through the same page port the Ask
    /// service reads with (T-1058, outside AI apps). `None` when there is no
    /// engine, the tab is unknown or private, or the read failed.
    pub(crate) async fn read_tab_text(tab: &str) -> Option<Readout> {
        let page = DesktopPage {
            engine: ENGINE.get().cloned()?,
        };
        let facts = page.facts(tab)?;
        if facts.private {
            return None;
        }
        page.read(tab, facts.epoch).await.ok()
    }

    pub(crate) fn tab_epoch_and_meta(tab: &str) -> Option<(u64, String, Option<String>)> {
        with_tabs(|tabs| {
            tabs.get(tab)
                .map(|entry| (entry.epoch, entry.title.clone(), entry.url.clone()))
        })
    }

    #[derive(Clone)]
    struct TabEntry {
        profile: ProfileId,
        /// The Space the tab was last listed in: where "Run in Work" puts
        /// its Work, and which list can tell that the tab closed.
        space: Option<String>,
        private: bool,
        url: Option<String>,
        title: String,
        loading: bool,
        viewer: bool,
        epoch: u64,
    }

    /// Each Space's profile and its tabs in order, as last listed.
    type SpaceTabs = HashMap<String, (ProfileId, Vec<String>)>;
    static SPACES: Mutex<Option<SpaceTabs>> = Mutex::new(None);
    const MAX_SPACES: usize = 256;
    static REDUCE_MOTION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    fn with_spaces<T>(apply: impl FnOnce(&mut SpaceTabs) -> T) -> T {
        let mut spaces = SPACES.lock().unwrap_or_else(|p| p.into_inner());
        apply(spaces.get_or_insert_with(HashMap::new))
    }

    static TABS: Mutex<Option<HashMap<String, TabEntry>>> = Mutex::new(None);
    const MAX_TABS: usize = 4096;

    fn with_tabs<T>(apply: impl FnOnce(&mut HashMap<String, TabEntry>) -> T) -> T {
        let mut tabs = TABS.lock().unwrap_or_else(|p| p.into_inner());
        apply(tabs.get_or_insert_with(HashMap::new))
    }

    /// One tab group of the profile as the Ask tools list it (T-1374): its id, its
    /// name and its tabs in sidebar order, every one of them listed in its Space.
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub(crate) struct GroupInfo {
        pub(crate) id: String,
        pub(crate) space: String,
        pub(crate) name: String,
        pub(crate) tabs: Vec<String>,
    }

    /// A group as the last listing of its Space showed it.
    #[derive(Clone)]
    struct GroupEntry {
        id: String,
        name: String,
        tabs: Vec<String>,
    }

    /// Each Space's groups as last listed, with the profile that listed them. A
    /// private window keeps none.
    type SpaceGroups = HashMap<String, (ProfileId, Vec<GroupEntry>)>;
    static GROUPS: Mutex<Option<SpaceGroups>> = Mutex::new(None);

    fn with_groups<T>(apply: impl FnOnce(&mut SpaceGroups) -> T) -> T {
        let mut groups = GROUPS.lock().unwrap_or_else(|p| p.into_inner());
        apply(groups.get_or_insert_with(HashMap::new))
    }

    /// Each Space's open tabs of the sidebar (not pinned, not Essentials).
    static TODAY: Mutex<Option<HashMap<String, Vec<String>>>> = Mutex::new(None);

    fn note_today(space: &str, nodes: &[zephium_ipc::SidebarNodeView]) {
        let listed = nodes
            .iter()
            .filter(|node| matches!(node.section, zephium_ipc::SidebarSectionView::Today))
            .filter_map(|node| match &node.kind {
                zephium_ipc::SidebarNodeKindView::Tab { tab_id } => Some(tab_id.clone()),
                zephium_ipc::SidebarNodeKindView::Folder { .. } => None,
            })
            .collect();
        let mut today = TODAY.lock().unwrap_or_else(|p| p.into_inner());
        let today = today.get_or_insert_with(HashMap::new);
        if today.len() >= MAX_SPACES && !today.contains_key(space) {
            today.clear();
        }
        today.insert(space.to_owned(), listed);
    }

    /// Whether `tab` is an open tab of its Space's sidebar, as last listed.
    pub(crate) fn is_today_tab(space: &str, tab: &str) -> bool {
        let today = TODAY.lock().unwrap_or_else(|p| p.into_inner());
        today
            .as_ref()
            .and_then(|today| today.get(space))
            .is_some_and(|tabs| tabs.iter().any(|listed| listed == tab))
    }

    /// The groups a sidebar lists: folders at the top of its Today section, each
    /// with the tabs that sit directly in it.
    fn listed_groups(nodes: &[zephium_ipc::SidebarNodeView]) -> Vec<GroupEntry> {
        let mut groups: Vec<GroupEntry> = nodes
            .iter()
            .filter(|node| {
                node.parent_id.is_none()
                    && matches!(node.section, zephium_ipc::SidebarSectionView::Today)
            })
            .filter_map(|node| match &node.kind {
                zephium_ipc::SidebarNodeKindView::Folder { name } => Some(GroupEntry {
                    id: node.id.clone(),
                    name: name.clone(),
                    tabs: Vec::new(),
                }),
                zephium_ipc::SidebarNodeKindView::Tab { .. } => None,
            })
            .collect();
        for node in nodes {
            let zephium_ipc::SidebarNodeKindView::Tab { tab_id } = &node.kind else {
                continue;
            };
            let Some(parent) = node.parent_id.as_deref() else {
                continue;
            };
            if let Some(group) = groups.iter_mut().find(|group| group.id == parent) {
                group.tabs.push(tab_id.clone());
            }
        }
        groups
    }

    /// One tab of the profile as the Ask tools list it (T-560).
    #[derive(Clone, Debug, Eq, PartialEq)]
    pub(crate) struct TabInfo {
        pub(crate) id: String,
        pub(crate) space: String,
        pub(crate) host: String,
        pub(crate) title: String,
    }

    /// The tabs `profile` lists in every Space, Spaces in id order and each
    /// Space's tabs in tab order. A private tab, a tab of another profile and a
    /// tab that moved to another Space since the Space listed it never appear.
    fn visible_tabs(
        spaces: &SpaceTabs,
        tabs: &HashMap<String, TabEntry>,
        profile: &ProfileId,
    ) -> Vec<TabInfo> {
        let mut order: Vec<_> = spaces
            .iter()
            .filter(|(_, (owner, _))| owner == profile)
            .collect();
        order.sort_by(|a, b| a.0.cmp(b.0));
        let mut seen = std::collections::HashSet::new();
        let mut found = Vec::new();
        for (space, (_, ids)) in order {
            for id in ids {
                let Some(entry) = tabs.get(id) else {
                    continue;
                };
                if entry.profile != *profile
                    || entry.private
                    || entry.space.as_deref() != Some(space.as_str())
                    || !seen.insert(id.clone())
                {
                    continue;
                }
                found.push(TabInfo {
                    id: id.clone(),
                    space: space.clone(),
                    host: entry
                        .url
                        .as_deref()
                        .and_then(zephium_app::work_sites::host_of)
                        .unwrap_or_default(),
                    title: entry.title.clone(),
                });
            }
        }
        found
    }

    /// Every normal tab of `profile`, for `list_all_tabs`, `focus_tab` and
    /// `close_tab`. The two registries are read one after the other, never
    /// nested.
    pub(crate) fn all_tabs(profile: &ProfileId) -> Vec<TabInfo> {
        let spaces: SpaceTabs = with_spaces(|spaces| {
            spaces
                .iter()
                .filter(|(_, (owner, _))| owner == profile)
                .map(|(space, value)| (space.clone(), value.clone()))
                .collect()
        });
        with_tabs(|tabs| visible_tabs(&spaces, tabs, profile))
    }

    /// The tab groups of `profile` in every Space, Spaces in id order as
    /// [`all_tabs`] lists them. A group keeps only the tabs `all_tabs` lists in its
    /// Space, and a group left with none is not listed.
    pub(crate) fn all_groups(profile: &ProfileId) -> Vec<GroupInfo> {
        let listed: std::collections::HashSet<(String, String)> = all_tabs(profile)
            .into_iter()
            .map(|tab| (tab.space, tab.id))
            .collect();
        let mut spaces: Vec<(String, Vec<GroupEntry>)> = with_groups(|groups| {
            groups
                .iter()
                .filter(|(_, (owner, _))| owner == profile)
                .map(|(space, (_, list))| (space.clone(), list.clone()))
                .collect()
        });
        spaces.sort_by(|a, b| a.0.cmp(&b.0));
        let mut found = Vec::new();
        for (space, list) in spaces {
            for group in list {
                let tabs: Vec<String> = group
                    .tabs
                    .into_iter()
                    .filter(|tab| listed.contains(&(space.clone(), tab.clone())))
                    .collect();
                if !tabs.is_empty() {
                    found.push(GroupInfo {
                        id: group.id,
                        space: space.clone(),
                        name: group.name,
                        tabs,
                    });
                }
            }
        }
        found
    }

    /// Follows one tab's committed address; a change is a navigation.
    fn follow(
        tabs: &mut HashMap<String, TabEntry>,
        tab: &zephium_ipc::TabView,
        profile: Option<(ProfileId, bool, Option<&str>)>,
    ) -> Option<(String, Option<String>)> {
        let viewer = tab.content != zephium_ipc::TabContentView::Web;
        match tabs.get_mut(&tab.id) {
            Some(entry) => {
                if let Some((profile, private, space)) = profile {
                    entry.profile = profile;
                    entry.private = private;
                    entry.space = space.map(str::to_owned);
                }
                entry.loading = tab.loading;
                entry.viewer = viewer;
                entry.title.clone_from(&tab.title);
                if entry.url != tab.url {
                    entry.url = tab.url.clone();
                    entry.epoch = entry.epoch.wrapping_add(1);
                    return Some((tab.id.clone(), tab.url.clone()));
                }
                None
            }
            None => {
                let (profile, private, space) = profile?;
                if tabs.len() >= MAX_TABS {
                    tabs.clear();
                }
                tabs.insert(
                    tab.id.clone(),
                    TabEntry {
                        profile,
                        space: space.map(str::to_owned),
                        private,
                        url: tab.url.clone(),
                        title: tab.title.clone(),
                        loading: tab.loading,
                        viewer,
                        epoch: 1,
                    },
                );
                None
            }
        }
    }

    fn navigated(changes: Vec<(String, Option<String>)>) {
        let Some(service) = service() else {
            return;
        };
        for (tab, url) in changes {
            service.navigated(&tab, url.as_deref());
        }
    }

    /// The Space the last projection showed, with its profile: where a call
    /// that names no Space of its own (an outside AI app) acts.
    static FRONT: Mutex<Option<(ProfileId, String)>> = Mutex::new(None);

    pub(crate) fn note_front(front: Option<(ProfileId, String)>) {
        *FRONT.lock().unwrap_or_else(|p| p.into_inner()) = front;
    }

    /// The Space in front when it belongs to `profile`, else empty.
    pub(crate) fn front_space(profile: &ProfileId) -> String {
        let front = FRONT.lock().unwrap_or_else(|p| p.into_inner());
        front
            .as_ref()
            .filter(|(owner, _)| owner == profile)
            .map(|(_, space)| space.clone())
            .unwrap_or_default()
    }

    pub(crate) fn observe_items(state: &zephium_ipc::ItemsState) {
        let Some((profile, private)) = state.profile.as_ref().and_then(|profile| {
            ProfileId::parse(&profile.id)
                .map(|id| (id, profile.kind == zephium_ipc::ProfileKindView::Incognito))
        }) else {
            return;
        };
        if let Some(service) = service() {
            // Once per profile: the engine keeps site redesigns in memory only.
            service.restore_styles(&profile);
        }
        let space = state.active_space_id.as_deref();
        note_front(
            space
                .filter(|_| !private)
                .map(|space| (profile, space.to_owned())),
        );
        if let Some(space) = space {
            with_spaces(|spaces| {
                if spaces.len() >= MAX_SPACES && !spaces.contains_key(space) {
                    spaces.clear();
                }
                spaces.insert(
                    space.to_owned(),
                    (
                        profile,
                        state.tabs.iter().map(|tab| tab.id.clone()).collect(),
                    ),
                );
            });
        }
        if let Some(space) = space {
            note_today(space, &state.nodes);
            with_groups(|groups| {
                if private {
                    groups.remove(space);
                } else {
                    if groups.len() >= MAX_SPACES && !groups.contains_key(space) {
                        groups.clear();
                    }
                    groups.insert(space.to_owned(), (profile, listed_groups(&state.nodes)));
                }
            });
        }
        let (changes, closed) = with_tabs(|tabs| {
            let changes: Vec<_> = state
                .tabs
                .iter()
                .filter_map(|tab| follow(tabs, tab, Some((profile, private, space))))
                .collect();
            let closed = closed_tabs(tabs, state, profile, space);
            for tab in &closed {
                tabs.remove(tab);
            }
            (changes, closed)
        });
        navigated(changes);
        if let Some(service) = service() {
            for tab in closed {
                service.tab_closed(&tab);
            }
        }
    }

    /// Tabs this profile and Space listed before and no longer list: closed.
    /// A tab in another Space is never judged from this Space's list.
    fn closed_tabs(
        tabs: &HashMap<String, TabEntry>,
        state: &zephium_ipc::ItemsState,
        profile: ProfileId,
        space: Option<&str>,
    ) -> Vec<String> {
        let Some(space) = space else {
            return Vec::new();
        };
        tabs.iter()
            .filter(|(id, entry)| {
                entry.profile == profile
                    && entry.space.as_deref() == Some(space)
                    && !state.tabs.iter().any(|tab| &tab.id == *id)
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    pub(crate) fn observe_tab(tab: &zephium_ipc::TabView) {
        let change = with_tabs(|tabs| follow(tabs, tab, None));
        navigated(change.into_iter().collect());
    }

    pub(crate) fn preference_changed(key: &str, value: &str) {
        if key == "ui.reduce-motion" {
            REDUCE_MOTION.store(value == "true", std::sync::atomic::Ordering::Relaxed);
        }
        if key == "ai.enabled" {
            reader_switch(value != "false");
            if value == "false" {
                if let Some(service) = service() {
                    service.end_all();
                }
            }
        }
    }

    static ENGINE: OnceLock<Arc<zephium_engine::WebviewEngine>> = OnceLock::new();

    /// Turns the Browse reader on or off in every view. It never runs on a
    /// bank, payment, health or government site.
    fn reader_switch(on: bool) {
        let Some(engine) = ENGINE.get() else {
            crate::write_diagnostic(format_args!("reader: switch on={on} engine=missing"));
            return;
        };
        crate::write_diagnostic(format_args!("reader: switch on={on}"));
        engine.set_page_reader(on.then(|| zephium_engine::page_reader::PageReaderPolicy {
            sensitive: Arc::new(|url: &str| {
                zephium_app::work_sites::site_of(url)
                    .is_none_or(|site| zephium_app::work_sites::is_sensitive(&site))
            }),
            human_input: Arc::new(|tab| {
                if let Some(service) = service() {
                    service.human_input(&tab.to_string());
                }
            }),
        }));
    }

    /// Longest wait for one answer from the page; the reader's own
    /// deadlines are shorter, so this only covers a lost engine.
    const READER_WAIT: std::time::Duration = std::time::Duration::from_secs(20);

    async fn reader_answer<T>(receiver: tokio::sync::oneshot::Receiver<T>) -> Option<T> {
        tokio::time::timeout(READER_WAIT, receiver).await.ok()?.ok()
    }

    fn read_failure(failure: zephium_engine::page_reader::PageReadFailure) -> ReadFailure {
        use zephium_engine::page_reader::PageReadFailure as Engine;
        match failure {
            Engine::NotReady => ReadFailure::NotReady,
            Engine::PageChanged => ReadFailure::PageChanged,
            Engine::Unavailable => ReadFailure::Unavailable,
        }
    }

    fn readout(read: zephium_engine::page_reader::PageReadout) -> Readout {
        use zephium_engine::page_reader::{PageFieldKind as Field, PageRole as Engine};
        Readout {
            epoch: read.epoch,
            read: read.read,
            title: read.title,
            passages: read
                .passages
                .into_iter()
                .map(|passage| Passage {
                    id: passage.id,
                    role: match passage.role {
                        Engine::Heading(level) => Role::Heading(level),
                        Engine::Text => Role::Text,
                        Engine::ListItem => Role::ListItem { ordered: false },
                        Engine::Cell => Role::Cell,
                        Engine::Link { same_site } => Role::Link { same_site },
                        Engine::Button => Role::Button,
                        Engine::Field(Field::Text) => Role::Field(FieldKind::Text),
                        Engine::Field(Field::Search) => Role::Field(FieldKind::Search),
                        Engine::Field(Field::Number) => Role::Field(FieldKind::Number),
                        Engine::Field(Field::Password) => Role::Field(FieldKind::Password),
                        Engine::Field(Field::File) => Role::Field(FieldKind::File),
                        Engine::Checkbox { checked } => Role::Checkbox { checked },
                        Engine::Select => Role::Select,
                        Engine::Slider => Role::Slider,
                        Engine::Other => Role::Other,
                    },
                    href: passage
                        .href
                        .filter(|_| matches!(passage.role, Engine::Link { .. })),
                    text: passage.text,
                    verbatim: passage.verbatim,
                    value: passage
                        .value
                        .filter(|_| !matches!(passage.role, Engine::Field(Field::Password))),
                    region: passage.region,
                })
                .collect(),
        }
    }

    fn outline(outline: zephium_engine::page_reader::PageOutline) -> Outline {
        use zephium_engine::page_reader::PageOutlineKind as Engine;
        let rgb = |color: Option<zephium_engine::page_reader::Rgb>| {
            color.map(|zephium_engine::page_reader::Rgb(r, g, b)| Rgb(r, g, b))
        };
        Outline::admit(Outline {
            nodes: outline
                .nodes
                .into_iter()
                .map(|node| OutlineNode {
                    selector: node.selector,
                    kind: match node.kind {
                        Engine::Header => OutlineKind::Header,
                        Engine::Navigation => OutlineKind::Navigation,
                        Engine::Main => OutlineKind::Main,
                        Engine::Article => OutlineKind::Article,
                        Engine::Aside => OutlineKind::Aside,
                        Engine::Footer => OutlineKind::Footer,
                        Engine::Heading => OutlineKind::Heading,
                        Engine::Content => OutlineKind::Content,
                        Engine::Control => OutlineKind::Control,
                        Engine::Other => OutlineKind::Other,
                    },
                    count: node.count,
                    background: rgb(node.background),
                    color: rgb(node.color),
                    font_size_px: node.font_size_px,
                })
                .collect(),
            background: rgb(outline.background),
            text: rgb(outline.text),
            link: rgb(outline.link),
            accent: rgb(outline.accent),
            fonts: outline.fonts,
            dark: outline.dark,
        })
    }

    /// Judges a step against the exact read it was planned on, which must
    /// still be kept and belong to the tab's committed page.
    fn plan_step(
        tab: &str,
        epoch: u64,
        step: &StepRequest,
    ) -> Result<zephium_work_composition::page_assist::steps::PlannedStep, StepFailure> {
        let item = zephium_core::ids::ItemId::parse(tab).ok_or(StepFailure::Refused)?;
        if zephium_engine::page_reader::committed_epoch(item) != Some(epoch) {
            return Err(StepFailure::PageChanged);
        }
        let read = zephium_engine::page_reader::planned_read(item, step.read)
            .filter(|read| read.epoch() == epoch)
            .ok_or(StepFailure::PageChanged)?;
        let target = match step.target {
            Some(passage) => Some(read.reference(passage).ok_or(StepFailure::Unsuitable)?),
            None => None,
        };
        zephium_work_composition::page_assist::steps::plan(
            read.observation(),
            read.frame(),
            target,
            step,
        )
    }

    /// The live tab, read through the engine's Browse reader.
    struct DesktopPage {
        engine: Arc<zephium_engine::WebviewEngine>,
    }

    impl PagePort for DesktopPage {
        fn supported(&self) -> bool {
            cfg!(any(target_os = "macos", target_os = "windows"))
        }
        fn facts(&self, tab: &str) -> Option<TabFacts> {
            let item = zephium_core::ids::ItemId::parse(tab);
            let committed = item.and_then(zephium_engine::page_reader::committed_epoch);
            // A document that predates the reader (it was switched on after
            // the page loaded) reads as loading until its next navigation.
            let unread = committed.is_some()
                && item.is_some_and(|item| !zephium_engine::page_reader::readable(item));
            with_tabs(|tabs| {
                tabs.get(tab).map(|entry| TabFacts {
                    profile: entry.profile,
                    space: entry.space.clone(),
                    url: entry.url.clone(),
                    title: Some(entry.title.clone()),
                    private: entry.private,
                    viewer: entry.viewer,
                    loading: entry.loading || unread,
                    epoch: committed.unwrap_or(entry.epoch),
                })
            })
        }
        fn read<'a>(
            &'a self,
            tab: &'a str,
            epoch: u64,
        ) -> BoxFuture<'a, Result<Readout, ReadFailure>> {
            Box::pin(async move {
                let item = zephium_core::ids::ItemId::parse(tab).ok_or(ReadFailure::Unavailable)?;
                let (sender, receiver) = tokio::sync::oneshot::channel();
                self.engine.page_read(item, epoch, move |result| {
                    let _ = sender.send(result);
                });
                match reader_answer(receiver).await {
                    Some(Ok(read)) => Ok(readout(read)),
                    Some(Err(failure)) => Err(read_failure(failure)),
                    None => Err(ReadFailure::Unavailable),
                }
            })
        }
        fn outline<'a>(
            &'a self,
            tab: &'a str,
            epoch: u64,
        ) -> BoxFuture<'a, Result<Outline, ReadFailure>> {
            Box::pin(async move {
                let item = zephium_core::ids::ItemId::parse(tab).ok_or(ReadFailure::Unavailable)?;
                let (sender, receiver) = tokio::sync::oneshot::channel();
                self.engine.page_outline(item, epoch, move |result| {
                    let _ = sender.send(result);
                });
                match reader_answer(receiver).await {
                    Some(Ok(page)) => Ok(outline(page)),
                    Some(Err(failure)) => Err(read_failure(failure)),
                    None => Err(ReadFailure::Unavailable),
                }
            })
        }
        fn selection<'a>(&'a self, tab: &'a str, epoch: u64) -> BoxFuture<'a, Option<String>> {
            Box::pin(async move {
                let item = zephium_core::ids::ItemId::parse(tab)?;
                let (sender, receiver) = tokio::sync::oneshot::channel();
                self.engine.page_selection(item, epoch, move |selection| {
                    let _ = sender.send(selection);
                });
                reader_answer(receiver).await.flatten()
            })
        }
        fn highlight(&self, tab: &str, epoch: u64, text: &str) -> bool {
            let Some(item) = zephium_core::ids::ItemId::parse(tab) else {
                return false;
            };
            if zephium_engine::page_reader::committed_epoch(item) != Some(epoch)
                || !zephium_engine::page_reader::readable(item)
            {
                return false;
            }
            self.engine
                .page_highlight(item, epoch, text.to_owned(), |_| {});
            true
        }
        fn resolve(
            &self,
            tab: &str,
            epoch: u64,
            step: &StepRequest,
        ) -> Result<ResolvedStep, StepFailure> {
            plan_step(tab, epoch, step).map(|planned| planned.resolved)
        }
        fn act<'a>(
            &'a self,
            tab: &'a str,
            epoch: u64,
            step: &'a StepRequest,
        ) -> BoxFuture<'a, Result<(), StepFailure>> {
            Box::pin(async move {
                let item = zephium_core::ids::ItemId::parse(tab).ok_or(StepFailure::Refused)?;
                let planned = plan_step(tab, epoch, step)?;
                let (sender, receiver) = tokio::sync::oneshot::channel();
                self.engine
                    .page_act(item, epoch, step.read, planned.proposal, move |result| {
                        let _ = sender.send(result);
                    });
                use zephium_engine::page_reader::PageActFailure as Engine;
                match reader_answer(receiver).await {
                    Some(Ok(())) => Ok(()),
                    Some(Err(Engine::PageChanged)) => Err(StepFailure::PageChanged),
                    Some(Err(Engine::Unsuitable)) => Err(StepFailure::Unsuitable),
                    Some(Err(Engine::Refused)) => Err(StepFailure::Refused),
                    Some(Err(Engine::Failed)) | None => Err(StepFailure::Failed),
                }
            })
        }
        fn apply_styles(&self, profile: &ProfileId, site: &str, css: &str) {
            self.engine
                .set_page_style(*profile, site.to_owned(), Arc::from(css));
        }
        fn marks<'a>(
            &'a self,
            tab: &'a str,
            epoch: u64,
            read: u64,
            marks: Vec<(u8, u16)>,
        ) -> BoxFuture<'a, Vec<u8>> {
            Box::pin(async move {
                let Some(item) = zephium_core::ids::ItemId::parse(tab) else {
                    return Vec::new();
                };
                let marks = marks
                    .into_iter()
                    .map(|(n, passage)| zephium_engine::page_reader::PageMark { n, passage })
                    .collect();
                let (sender, receiver) = tokio::sync::oneshot::channel();
                self.engine
                    .page_marks(item, epoch, read, marks, reduce_motion(), move |placed| {
                        let _ = sender.send(placed);
                    });
                reader_answer(receiver).await.unwrap_or_default()
            })
        }
        fn mark_focus(&self, tab: &str, epoch: u64, n: Option<u8>, scroll: bool) {
            if let Some(item) = zephium_core::ids::ItemId::parse(tab) {
                self.engine.page_mark_focus(item, epoch, n, scroll);
            }
        }
        fn marks_clear(&self, tab: &str) {
            if let Some(item) = zephium_core::ids::ItemId::parse(tab) {
                self.engine.page_marks_clear(item);
            }
        }
        fn pick<'a>(
            &'a self,
            tab: &'a str,
            epoch: u64,
        ) -> BoxFuture<'a, Result<Pick, PickFailure>> {
            Box::pin(async move {
                let item = zephium_core::ids::ItemId::parse(tab).ok_or(PickFailure::Unavailable)?;
                let (sender, receiver) = tokio::sync::oneshot::channel();
                self.engine
                    .page_pick(item, epoch, reduce_motion(), move |result| {
                        let _ = sender.send(result);
                    });
                use zephium_engine::page_reader::PagePickFailure as Engine;
                match tokio::time::timeout(PICK_WAIT, receiver).await {
                    Ok(Ok(Ok(pick))) => Ok(picked(pick)),
                    Ok(Ok(Err(Engine::Cancelled))) => Err(PickFailure::Cancelled),
                    Ok(Ok(Err(Engine::PageChanged))) => Err(PickFailure::PageChanged),
                    Ok(Ok(Err(Engine::Unavailable))) | Ok(Err(_)) => Err(PickFailure::Unavailable),
                    Err(_) => {
                        self.engine.page_pick_cancel(item);
                        Err(PickFailure::Cancelled)
                    }
                }
            })
        }
        fn pick_read<'a>(
            &'a self,
            tab: &'a str,
            epoch: u64,
            pick: u64,
        ) -> BoxFuture<'a, Option<Pick>> {
            Box::pin(async move {
                let item = zephium_core::ids::ItemId::parse(tab)?;
                let (sender, receiver) = tokio::sync::oneshot::channel();
                self.engine.page_pick_read(item, epoch, pick, move |found| {
                    let _ = sender.send(found);
                });
                reader_answer(receiver).await.flatten().map(picked)
            })
        }
        fn pick_clear(&self, tab: &str, pick: u64) {
            if let Some(item) = zephium_core::ids::ItemId::parse(tab) {
                self.engine.page_pick_clear(item, pick);
            }
        }
        fn pick_cancel(&self, tab: &str) {
            if let Some(item) = zephium_core::ids::ItemId::parse(tab) {
                self.engine.page_pick_cancel(item);
            }
        }
        fn glow(&self, tab: &str, glow: Glow) {
            use zephium_engine::page_reader::PageGlow;
            if let Some(item) = zephium_core::ids::ItemId::parse(tab) {
                let glow = match glow {
                    Glow::Off => PageGlow::Off,
                    Glow::Working => PageGlow::Working,
                    Glow::Paused => PageGlow::Paused,
                };
                self.engine.page_glow(item, glow, reduce_motion());
            }
        }
    }

    /// Closed facts about replies, into the app's diagnostic log.
    struct Log;
    impl Diagnostics for Log {
        fn note(&self, fact: std::fmt::Arguments<'_>) {
            super::super::work_provider::record_diagnostic(fact);
        }
    }

    /// Mail for the Ask panel (T-502): the desktop Mail module reads it from
    /// typed ids, behind the same private-window and `mail.enabled` gates as
    /// every Mail command (DEC-008). No mail error carries text across.
    struct DesktopMail;
    impl MailPort for DesktopMail {
        fn mail_text<'a>(
            &'a self,
            scope: MailScopeV1,
            refs: &'a [MailRefV1],
        ) -> BoxFuture<'a, Result<String, MailRefusal>> {
            Box::pin(async move {
                private_gate(crate::private_window::private_in_front())?;
                crate::mail::ask_text(ask_scope(scope), &owned_refs(refs))
                    .await
                    .map_err(mail_refusal)
            })
        }
        fn mail_open(&self) -> bool {
            crate::mail::ask_open().is_some()
        }
    }

    /// Mail never leaves while a private window is in front.
    pub(super) fn private_gate(private: bool) -> Result<(), MailRefusal> {
        if private {
            Err(MailRefusal::Private)
        } else {
            Ok(())
        }
    }

    pub(super) fn ask_scope(scope: MailScopeV1) -> zephium_mail::ask_text::AskScope {
        use zephium_mail::ask_text::AskScope;
        match scope {
            MailScopeV1::Message => AskScope::Message,
            MailScopeV1::Thread => AskScope::Thread,
            MailScopeV1::Selection => AskScope::Selection,
        }
    }

    pub(super) fn owned_refs(refs: &[MailRefV1]) -> Vec<(String, String, u32)> {
        refs.iter()
            .map(|reference| {
                (
                    reference.account.clone(),
                    reference.folder.clone(),
                    reference.uid,
                )
            })
            .collect()
    }

    /// A closed mapping: Private and Disabled stay themselves, a message that
    /// is gone is `NotFound`, and every other failure (bad ids, offline,
    /// refused sign-in, busy) is `Invalid`; the service shows each without text.
    pub(super) fn mail_refusal(error: crate::mail::MailErrorV1) -> MailRefusal {
        use crate::mail::MailErrorV1 as E;
        match error {
            E::Private => MailRefusal::Private,
            E::Disabled => MailRefusal::Disabled,
            E::NotFound => MailRefusal::NotFound,
            _ => MailRefusal::Invalid,
        }
    }

    /// Longest a pick may wait for the person; the page ends it sooner when idle.
    const PICK_WAIT: std::time::Duration = std::time::Duration::from_secs(150);

    fn reduce_motion() -> bool {
        REDUCE_MOTION.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn picked(pick: zephium_engine::page_reader::PagePick) -> Pick {
        Pick {
            pick: pick.pick,
            label: pick.label,
            text: pick.text,
            selector: pick.selector,
        }
    }

    struct Models;

    impl ModelSource for Models {
        fn entry<'a>(&'a self, profile: &'a ProfileId) -> BoxFuture<'a, Option<ModelChoice>> {
            Box::pin(async move {
                let (entry, _) =
                    zephium_app::work_models::resolve_entry(*profile, WorkModelRole::Page)
                        .await
                        .ok()?;
                let effort = zephium_app::work_models::page_effort(*profile, &entry);
                Some(ModelChoice { entry, effort })
            })
        }
        fn resolve<'a>(
            &'a self,
            profile: &'a ProfileId,
        ) -> BoxFuture<'a, Result<ResolvedModel, WorkModelError>> {
            Box::pin(async move {
                let (entry, client) =
                    zephium_app::work_models::resolve_entry(*profile, WorkModelRole::Page).await?;
                let effort = zephium_app::work_models::page_effort(*profile, &entry);
                Ok(ResolvedModel {
                    entry,
                    effort,
                    client,
                })
            })
        }
    }

    struct Events(tauri::AppHandle);
    impl EventSink for Events {
        fn emit(&self, event: PageAssistChangedV1) {
            emit_to_privileged(&self.0, MAIN_LABEL, EVENT, &event);
        }
    }

    struct Monotonic(Instant);
    impl Clock for Monotonic {
        fn now_ms(&self) -> u64 {
            u64::try_from(self.0.elapsed().as_millis()).unwrap_or(u64::MAX)
        }
        fn unix_ms(&self) -> u64 {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .ok()
                .and_then(|elapsed| u64::try_from(elapsed.as_millis()).ok())
                .unwrap_or(0)
        }
    }

    /// A switch that is on only for the exact stored value `true`.
    fn exactly_true(value: Option<&str>) -> bool {
        value == Some("true")
    }

    /// Automatic compaction is on unless the exact stored value is `false`.
    fn auto_compact(value: Option<&str>) -> bool {
        value != Some("false")
    }

    /// The permission mode of a new chat: `always_allow` only for that exact
    /// stored value, otherwise `always_ask`.
    fn permission_default(value: Option<&str>) -> String {
        if zephium_core::preferences::assist_always_allow(value) {
            "always_allow".to_owned()
        } else {
            "always_ask".to_owned()
        }
    }

    struct Switches(tauri::AppHandle, Arc<zephium_store::SqliteStore>);
    impl Settings for Switches {
        fn keep_attachments(&self) -> bool {
            self.1.app_setting("assist.keep_attachments").as_deref() == Some("true")
        }
        fn permission_default(&self) -> String {
            permission_default(self.1.app_setting("assist.permission_mode").as_deref())
        }
        fn auto_compact(&self) -> bool {
            auto_compact(self.1.app_setting("assist.auto_compact").as_deref())
        }
        fn auto_compact_tokens(&self) -> u32 {
            zephium_core::preferences::assist_compact_tokens(
                self.1.app_setting("assist.auto_compact_tokens").as_deref(),
            )
        }
        fn sandbox_python(&self) -> bool {
            exactly_true(self.1.app_setting("assist.sandbox_python").as_deref())
        }
        fn auto_send_email(&self) -> bool {
            exactly_true(self.1.app_setting("assist.auto_send_email").as_deref())
        }
        fn auto_send_accounts(&self) -> Vec<String> {
            self.1
                .app_setting("assist.auto_send_accounts")
                .map_or_else(Vec::new, |value| {
                    zephium_core::preferences::auto_send_accounts(&value)
                })
        }
        fn ai_enabled(&self, _profile: &ProfileId) -> bool {
            self.0
                .try_state::<keymap::Keymap>()
                .is_some_and(|keymap| keymap.ai_enabled())
        }
    }

    /// "Run in Work": a new Work in the tab's Space with the question as its
    /// objective and the tab on its canvas, run through the ordinary Work
    /// operation owner.
    struct DesktopHandoff(tauri::AppHandle);
    /// Longest a shell lookup or a new tab is waited for.
    const LOOKUP_WAIT: std::time::Duration = std::time::Duration::from_secs(4);

    fn home_folder(folder: &str) -> Option<(std::path::PathBuf, String)> {
        let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
        let relative = folder
            .strip_prefix("~/")
            .or_else(|| (folder == "~").then_some(""))?;
        if relative.split('/').any(|part| part == "..") {
            return None;
        }
        let path = home.join(relative);
        path.is_dir().then(|| {
            let shown = if relative.is_empty() {
                "~".to_owned()
            } else {
                format!("~/{}", relative.trim_end_matches('/'))
            };
            (path, shown)
        })
    }

    fn repository(name: &str) -> Option<String> {
        let name = name
            .trim()
            .trim_start_matches("https://github.com/")
            .trim_end_matches('/')
            .trim_end_matches(".git");
        let (owner, repo) = name.split_once('/')?;
        let part = |part: &str| {
            (1..=100).contains(&part.len())
                && part
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        };
        (part(owner) && part(repo) && !repo.contains('/')).then(|| format!("{owner}/{repo}"))
    }

    impl WorkHandoff for DesktopHandoff {
        fn prepare<'a>(
            &'a self,
            profile: &'a ProfileId,
            _space: &'a str,
            request: BringRequest,
        ) -> BoxFuture<'a, Vec<PageAssistBringV1>> {
            Box::pin(async move {
                let mut brings = Vec::new();
                let handle = self.0.state::<zephium_app::Handle>();
                if let Some(words) = request.task.as_deref() {
                    if let Ok(Some(task)) =
                        tokio::time::timeout(LOOKUP_WAIT, handle.find_task(*profile, words)).await
                    {
                        brings.push(PageAssistBringV1 {
                            kind: PageAssistBringKindV1::Task,
                            label: task.title,
                            detail: task.due,
                            tab: None,
                        });
                    }
                }
                if let Some(words) = request.note.as_deref() {
                    if let Ok(Some(note)) =
                        tokio::time::timeout(LOOKUP_WAIT, handle.find_note(*profile, words)).await
                    {
                        brings.push(PageAssistBringV1 {
                            kind: PageAssistBringKindV1::Note,
                            label: note.title,
                            detail: None,
                            tab: None,
                        });
                    }
                }
                for tab in request.tabs.iter().take(6) {
                    let host = with_tabs(|tabs| {
                        tabs.get(tab)
                            .filter(|entry| entry.profile == *profile)
                            .and_then(|entry| entry.url.clone())
                    });
                    if let Some(url) = host {
                        let rest = url
                            .strip_prefix("https://")
                            .or_else(|| url.strip_prefix("http://"))
                            .unwrap_or(&url);
                        let host = rest
                            .split(['/', '?', '#'])
                            .next()
                            .unwrap_or_default()
                            .trim_start_matches("www.")
                            .to_owned();
                        brings.push(PageAssistBringV1 {
                            kind: PageAssistBringKindV1::Tab,
                            label: host,
                            detail: Some("Open tab".to_owned()),
                            tab: Some(tab.clone()),
                        });
                    }
                }
                if let Some(name) = request.repository.as_deref().and_then(repository) {
                    brings.push(PageAssistBringV1 {
                        kind: PageAssistBringKindV1::Repository,
                        label: name,
                        detail: Some("GitHub".to_owned()),
                        tab: None,
                    });
                }
                if let Some((_, shown)) = request.folder.as_deref().and_then(home_folder) {
                    brings.push(PageAssistBringV1 {
                        kind: PageAssistBringKindV1::Folder,
                        label: shown,
                        detail: Some("Local folder".to_owned()),
                        tab: None,
                    });
                }
                brings
            })
        }
        fn begin<'a>(
            &'a self,
            profile: &'a ProfileId,
            space: &'a str,
            start: WorkStart,
        ) -> BoxFuture<'a, Option<String>> {
            Box::pin(async move {
                let tabs: Vec<(String, String)> = start
                    .brings
                    .iter()
                    .filter_map(|bring| bring.tab.clone())
                    .filter_map(|tab| {
                        let url = with_tabs(|tabs| {
                            tabs.get(&tab)
                                .filter(|entry| entry.profile == *profile)
                                .and_then(|entry| entry.url.clone())
                        })?;
                        Some((tab, url))
                    })
                    .collect();
                super::handoff::start(&self.0, *profile, space, &start, &tabs)
                    .await
                    .ok()
            })
        }
    }

    /// The Space's tabs and new background tabs, through the shell.
    struct DesktopTabs(tauri::AppHandle, Arc<zephium_store::SqliteStore>);

    impl Tabs for DesktopTabs {
        fn navigate(&self, profile: &ProfileId, tab: &str, url: &str) -> bool {
            let owned = with_tabs(|tabs| {
                tabs.get(tab)
                    .is_some_and(|entry| entry.profile == *profile && !entry.private)
            });
            let Some(id) = zephium_core::ids::ItemId::parse(tab).filter(|_| owned) else {
                return false;
            };
            zephium_core::navigation::classify(url).is_some()
                && self
                    .0
                    .state::<zephium_app::Handle>()
                    .dispatch(zephium_app::Command::Navigate {
                        id,
                        input: url.to_owned(),
                    })
        }
        fn search_url(&self, _profile: &ProfileId, query: &str) -> Option<String> {
            let engine = self
                .1
                .app_setting("search.engine")
                .as_deref()
                .and_then(zephium_core::search::SearchEngine::from_id)
                .unwrap_or_default();
            let template = self.1.app_setting("search.custom-url").unwrap_or_default();
            engine
                .configured_search(query, &template)
                .or_else(|| zephium_core::search::SearchEngine::default().search(query))
                .map(String::from)
        }
        fn profile(&self, space: &str) -> Option<ProfileId> {
            with_spaces(|spaces| spaces.get(space).map(|(profile, _)| *profile))
        }
        fn list(&self, profile: &ProfileId, space: &str) -> Vec<TabSummary> {
            let order = with_spaces(|spaces| {
                spaces
                    .get(space)
                    .filter(|(owner, _)| owner == profile)
                    .map(|(_, tabs)| tabs.clone())
                    .unwrap_or_default()
            });
            with_tabs(|tabs| {
                order
                    .iter()
                    .filter_map(|id| {
                        let entry = tabs.get(id).filter(|entry| entry.profile == *profile)?;
                        Some(TabSummary {
                            id: id.clone(),
                            title: entry.title.clone(),
                            url: entry.url.clone(),
                        })
                    })
                    .collect()
            })
        }
        fn open<'a>(
            &'a self,
            profile: &'a ProfileId,
            space: &'a str,
            url: &'a str,
            after: Option<&'a str>,
            focus: bool,
        ) -> BoxFuture<'a, Option<String>> {
            Box::pin(async move {
                let space = zephium_core::ids::SpaceId::parse(space)?;
                let after = after.and_then(zephium_core::ids::ItemId::parse);
                let handle = self.0.state::<zephium_app::Handle>();
                tokio::time::timeout(
                    LOOKUP_WAIT,
                    handle.open_tab(*profile, space, after, url.to_owned(), focus),
                )
                .await
                .ok()
                .flatten()
                .map(|tab| tab.to_string())
            })
        }
    }

    /// Conversations in the profile's store.
    struct Chats(Arc<zephium_store::SqliteStore>);

    impl ConversationStore for Chats {
        fn list(&self, profile: &ProfileId, limit: u32) -> Vec<StoredConversation> {
            self.0
                .chats(*profile, limit)
                .into_iter()
                .map(|chat| StoredConversation {
                    id: chat.id,
                    space: chat.space,
                    title: chat.title,
                    updated_ms: u64::try_from(chat.updated_ms).unwrap_or(0),
                })
                .collect()
        }
        fn load(&self, profile: &ProfileId, id: &str) -> Option<String> {
            self.0.chat(*profile, id)
        }
        fn save(&self, profile: &ProfileId, entry: &StoredConversation, body: String) -> bool {
            self.0.save_chat(
                *profile,
                &entry.id,
                &entry.space,
                &entry.title,
                i64::try_from(entry.updated_ms).unwrap_or(i64::MAX),
                body,
            )
        }
        fn delete(&self, profile: &ProfileId, id: &str) -> bool {
            self.0.delete_chat(*profile, id)
        }
    }

    /// App, model, pin and own title of conversations, in the fork database.
    /// Best effort: a refused or failed write loses a label, never a chat.
    struct ChatLabels(Arc<zephium_store::SqliteStore>);

    impl ChatMeta for ChatLabels {
        fn meta(&self, profile: &ProfileId, ids: &[String]) -> Vec<ChatLabel> {
            let key = profile.to_string();
            let ids = ids.to_vec();
            self.0
                .with_assist_meta(move |conn| {
                    zephium_store::assist_meta::meta_for(conn, &key, &ids).unwrap_or_default()
                })
                .unwrap_or_default()
                .into_iter()
                .map(|label| ChatLabel {
                    id: label.chat_id,
                    app: label.app,
                    model: label.model,
                    pinned: label.pinned,
                    title: label.title,
                    archived: label.archived,
                })
                .collect()
        }
        fn record(&self, profile: &ProfileId, chat: &str, app: &str, model: &str) {
            let key = profile.to_string();
            let (chat, app, model) = (chat.to_owned(), app.to_owned(), model.to_owned());
            let _ = self.0.with_assist_meta(move |conn| {
                zephium_store::assist_meta::upsert_meta(conn, &key, &chat, &app, &model)
            });
        }
        fn pin(&self, profile: &ProfileId, chat: &str, pinned: bool) -> bool {
            let key = profile.to_string();
            let chat = chat.to_owned();
            self.0
                .with_assist_meta(move |conn| {
                    zephium_store::assist_meta::set_pinned(conn, &key, &chat, pinned)
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        }
        fn archive(&self, profile: &ProfileId, chat: &str, archived: bool) -> bool {
            let key = profile.to_string();
            let chat = chat.to_owned();
            self.0
                .with_assist_meta(move |conn| {
                    zephium_store::assist_meta::set_archived(conn, &key, &chat, archived)
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        }
        fn rename(&self, profile: &ProfileId, chat: &str, title: &str) -> bool {
            let key = profile.to_string();
            let (chat, title) = (chat.to_owned(), title.to_owned());
            self.0
                .with_assist_meta(move |conn| {
                    zephium_store::assist_meta::set_title(conn, &key, &chat, &title)
                        .unwrap_or(false)
                })
                .unwrap_or(false)
        }
        fn forget(&self, profile: &ProfileId, chat: &str) {
            let key = profile.to_string();
            let chat = chat.to_owned();
            let _ = self.0.with_assist_meta(move |conn| {
                zephium_store::assist_meta::delete_meta(conn, &key, &chat)
            });
        }
    }

    /// Page styles in app settings, one key per profile and site, so no
    /// value outgrows the settings row.
    struct SettingStyles(Arc<zephium_store::SqliteStore>);
    /// The settings store takes values up to 64 KiB; stay clear of it.
    const MAX_SETTING_BYTES: usize = 60 * 1024;

    #[derive(serde::Serialize, serde::Deserialize)]
    struct Row {
        id: String,
        summary: String,
        css: String,
        enabled: bool,
    }

    impl SettingStyles {
        fn index_key(profile: &ProfileId) -> String {
            format!("page_assist.sites.{profile}")
        }
        fn site_key(profile: &ProfileId, site: &str) -> String {
            format!("page_assist.style.{profile}.{site}")
        }
    }

    impl StyleStore for SettingStyles {
        fn load(&self, profile: &ProfileId) -> Vec<StoredStyle> {
            let sites: Vec<String> = self
                .0
                .app_setting(&Self::index_key(profile))
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
            let mut styles = Vec::new();
            for site in sites.into_iter().take(512) {
                let rows: Vec<Row> = self
                    .0
                    .app_setting(&Self::site_key(profile, &site))
                    .and_then(|text| serde_json::from_str(&text).ok())
                    .unwrap_or_default();
                for row in rows {
                    // Stored CSS passes the validator again before it is used.
                    let Ok(valid) =
                        zephium_work_composition::page_assist::core::css::validate(&row.css)
                    else {
                        continue;
                    };
                    styles.push(StoredStyle {
                        id: row.id,
                        site: site.clone(),
                        summary: row.summary,
                        css: valid.css,
                        enabled: row.enabled,
                    });
                }
            }
            styles
        }
        fn save(&self, profile: &ProfileId, styles: &[StoredStyle]) -> bool {
            let old: Vec<String> = self
                .0
                .app_setting(&Self::index_key(profile))
                .and_then(|text| serde_json::from_str(&text).ok())
                .unwrap_or_default();
            let mut sites: Vec<String> = styles.iter().map(|style| style.site.clone()).collect();
            sites.sort();
            sites.dedup();
            let mut rows = Vec::with_capacity(sites.len());
            for site in &sites {
                let site_rows: Vec<Row> = styles
                    .iter()
                    .filter(|style| &style.site == site)
                    .map(|style| Row {
                        id: style.id.clone(),
                        summary: style.summary.clone(),
                        css: style.css.clone(),
                        enabled: style.enabled,
                    })
                    .collect();
                let Ok(text) = serde_json::to_string(&site_rows) else {
                    return false;
                };
                // Refuse before writing anything: no row outgrows a value.
                if text.len() > MAX_SETTING_BYTES {
                    return false;
                }
                rows.push((site, text));
            }
            let Ok(index) = serde_json::to_string(&sites) else {
                return false;
            };
            if index.len() > MAX_SETTING_BYTES {
                return false;
            }
            let mut stored = true;
            for site in old.iter().filter(|site| !sites.contains(site)) {
                stored &= self
                    .0
                    .set_app_setting(Self::site_key(profile, site), "[]".to_owned());
            }
            for (site, text) in rows {
                stored &= self.0.set_app_setting(Self::site_key(profile, site), text);
            }
            stored & self.0.set_app_setting(Self::index_key(profile), index)
        }
    }

    pub(crate) fn install(
        app: &tauri::AppHandle,
        engine: Arc<zephium_engine::WebviewEngine>,
        store: Arc<zephium_store::SqliteStore>,
    ) {
        let _ = ENGINE.set(engine.clone());
        let _ = STORE.set(store.clone());
        zephium_engine::page_reader::set_diagnostics(super::work_provider::record_diagnostic);
        reader_switch(
            app.try_state::<keymap::Keymap>()
                .is_some_and(|keymap| keymap.ai_enabled()),
        );
        REDUCE_MOTION.store(
            store.app_setting("ui.reduce-motion").as_deref() == Some("true"),
            std::sync::atomic::Ordering::Relaxed,
        );
        let store_for_chats = store.clone();
        let store_for_tools = store.clone();
        let service = PageAssist::new(Ports {
            page: Arc::new(DesktopPage { engine }),
            tabs: Arc::new(DesktopTabs(app.clone(), store.clone())),
            models: Arc::new(Models),
            events: Arc::new(Events(app.clone())),
            clock: Arc::new(Monotonic(Instant::now())),
            settings: Arc::new(Switches(app.clone(), store.clone())),
            work: Arc::new(DesktopHandoff(app.clone())),
            styles: Arc::new(SettingStyles(store.clone())),
            conversations: Arc::new(Chats(store.clone())),
            chat_meta: Arc::new(ChatLabels(store)),
            mail: Arc::new(DesktopMail),
            diagnostics: Arc::new(Log),
        });
        service.set_sessions(Arc::new(crate::assist_store::ForkSessions(store_for_chats)));
        service.set_app_tools(Arc::new(crate::assist_tools::build(app, store_for_tools)));
        let _ = SERVICE.set(service);
    }

    #[cfg(test)]
    mod ask_setting_tests {
        use super::*;

        #[test]
        fn sandbox_and_email_switches_are_on_only_for_exactly_true() {
            assert!(exactly_true(Some("true")));
            for other in [
                None,
                Some("false"),
                Some("TRUE"),
                Some(""),
                Some("1"),
                Some("yes"),
                Some("true "),
            ] {
                assert!(!exactly_true(other), "{other:?}");
            }
        }

        #[test]
        fn auto_compact_is_off_only_for_exactly_false() {
            assert!(!auto_compact(Some("false")));
            for other in [
                None,
                Some("true"),
                Some("FALSE"),
                Some(""),
                Some("0"),
                Some("garbage"),
            ] {
                assert!(auto_compact(other), "{other:?}");
            }
        }

        #[test]
        fn the_permission_default_is_always_ask_unless_always_allow_is_stored_exactly() {
            assert_eq!(permission_default(Some("always_allow")), "always_allow");
            for other in [
                None,
                Some("ALWAYS_ALLOW"),
                Some(""),
                Some("always_ask"),
                Some("allow"),
            ] {
                assert_eq!(permission_default(other), "always_ask", "{other:?}");
            }
        }
    }

    #[cfg(test)]
    mod tab_list_tests {
        use super::*;

        fn entry(profile: ProfileId, space: &str, private: bool, url: &str) -> TabEntry {
            TabEntry {
                profile,
                space: Some(space.to_owned()),
                private,
                url: Some(url.to_owned()),
                title: "Title".to_owned(),
                loading: false,
                viewer: false,
                epoch: 1,
            }
        }

        #[test]
        fn only_normal_tabs_of_the_profile_are_listed_in_space_and_tab_order() {
            let mine = ProfileId::generate();
            let other = ProfileId::generate();
            let mut spaces = SpaceTabs::new();
            spaces.insert("sp-b".into(), (mine, vec!["t3".into()]));
            spaces.insert("sp-a".into(), (mine, vec!["t2".into(), "t1".into()]));
            spaces.insert("sp-x".into(), (other, vec!["t9".into()]));
            let mut tabs = HashMap::new();
            tabs.insert(
                "t1".into(),
                entry(mine, "sp-a", false, "https://one.example/a"),
            );
            tabs.insert(
                "t2".into(),
                entry(mine, "sp-a", false, "https://two.example/b"),
            );
            tabs.insert(
                "t3".into(),
                entry(mine, "sp-b", false, "https://three.example/"),
            );
            tabs.insert(
                "t9".into(),
                entry(other, "sp-x", false, "https://other.example/"),
            );
            let ids: Vec<_> = visible_tabs(&spaces, &tabs, &mine)
                .into_iter()
                .map(|tab| (tab.id, tab.space, tab.host))
                .collect();
            assert_eq!(
                ids,
                [
                    ("t2".into(), "sp-a".into(), "two.example".into()),
                    ("t1".into(), "sp-a".into(), "one.example".into()),
                    ("t3".into(), "sp-b".into(), "three.example".into()),
                ]
            );
        }

        #[test]
        fn a_private_tab_a_foreign_tab_and_a_moved_tab_are_never_listed() {
            let mine = ProfileId::generate();
            let other = ProfileId::generate();
            let mut spaces = SpaceTabs::new();
            spaces.insert(
                "sp-a".into(),
                (
                    mine,
                    vec![
                        "priv".into(),
                        "foreign".into(),
                        "moved".into(),
                        "gone".into(),
                    ],
                ),
            );
            spaces.insert("sp-b".into(), (mine, vec!["moved".into()]));
            let mut tabs = HashMap::new();
            tabs.insert(
                "priv".into(),
                entry(mine, "sp-a", true, "https://p.example/"),
            );
            tabs.insert(
                "foreign".into(),
                entry(other, "sp-a", false, "https://f.example/"),
            );
            tabs.insert(
                "moved".into(),
                entry(mine, "sp-b", false, "https://m.example/"),
            );
            let listed = visible_tabs(&spaces, &tabs, &mine);
            assert_eq!(listed.len(), 1, "{listed:?}");
            assert_eq!(listed[0].id, "moved");
            assert_eq!(listed[0].space, "sp-b");
            assert!(visible_tabs(&spaces, &tabs, &ProfileId::generate()).is_empty());
        }

        #[test]
        fn a_tab_without_an_address_has_an_empty_host() {
            let mine = ProfileId::generate();
            let mut spaces = SpaceTabs::new();
            spaces.insert("sp-a".into(), (mine, vec!["t1".into(), "t2".into()]));
            let mut tabs = HashMap::new();
            let mut none = entry(mine, "sp-a", false, "");
            none.url = None;
            tabs.insert("t1".into(), none);
            tabs.insert("t2".into(), entry(mine, "sp-a", false, "not a url"));
            let listed = visible_tabs(&spaces, &tabs, &mine);
            assert_eq!(listed.len(), 2);
            assert!(listed.iter().all(|tab| tab.host.is_empty()));
        }
    }

    #[cfg(test)]
    mod tab_group_tests {
        use super::*;
        use zephium_ipc::{SidebarNodeKindView, SidebarNodeView, SidebarSectionView};

        fn node(
            id: &str,
            parent: Option<&str>,
            section: SidebarSectionView,
            kind: SidebarNodeKindView,
        ) -> SidebarNodeView {
            SidebarNodeView {
                id: id.into(),
                parent_id: parent.map(str::to_owned),
                section,
                kind,
            }
        }

        #[test]
        fn a_group_is_a_folder_at_the_top_of_today_with_the_tabs_in_it() {
            let nodes = vec![
                node(
                    "f1",
                    None,
                    SidebarSectionView::Today,
                    SidebarNodeKindView::Folder {
                        name: "Work".into(),
                    },
                ),
                node(
                    "t1",
                    Some("f1"),
                    SidebarSectionView::Today,
                    SidebarNodeKindView::Tab {
                        tab_id: "t1".into(),
                    },
                ),
                node(
                    "t2",
                    None,
                    SidebarSectionView::Today,
                    SidebarNodeKindView::Tab {
                        tab_id: "t2".into(),
                    },
                ),
                node(
                    "f2",
                    None,
                    SidebarSectionView::Pinned,
                    SidebarNodeKindView::Folder {
                        name: "Pinned".into(),
                    },
                ),
                node(
                    "t3",
                    Some("f2"),
                    SidebarSectionView::Pinned,
                    SidebarNodeKindView::Tab {
                        tab_id: "t3".into(),
                    },
                ),
            ];
            let groups = listed_groups(&nodes);
            assert_eq!(groups.len(), 1);
            assert_eq!(groups[0].id, "f1");
            assert_eq!(groups[0].name, "Work");
            assert_eq!(groups[0].tabs, vec!["t1".to_owned()]);
        }
    }

    #[cfg(test)]
    mod label_tests {
        use super::*;

        #[test]
        fn chat_labels_record_pin_rename_and_forget_through_the_store() {
            let dir = tempfile::tempdir().unwrap();
            let store = Arc::new(zephium_store::SqliteStore::open(dir.path()).unwrap());
            let labels = ChatLabels(store);
            let profile = ProfileId::generate();
            let ids = vec!["c1-1".to_owned()];
            assert!(labels.meta(&profile, &ids).is_empty());
            labels.record(&profile, "c1-1", "claude_code", "sonnet");
            let found = labels.meta(&profile, &ids);
            assert_eq!(found.len(), 1);
            assert_eq!(found[0].app, "claude_code");
            assert_eq!(found[0].model, "sonnet");
            assert!(!found[0].pinned);
            assert!(labels.pin(&profile, "c1-1", true));
            assert!(labels.rename(&profile, "c1-1", "Pricing"));
            let found = labels.meta(&profile, &ids);
            assert!(found[0].pinned);
            assert_eq!(found[0].title, "Pricing");
            assert_eq!(found[0].app, "claude_code");
            assert!(!labels.rename(&profile, "c1-1", &"x".repeat(201)));
            assert!(!labels.pin(&profile, "bad id", true));
            labels.forget(&profile, "c1-1");
            assert!(labels.meta(&profile, &ids).is_empty());
        }

        #[test]
        fn chat_labels_archive_survives_reopening_the_store() {
            let dir = tempfile::tempdir().unwrap();
            let profile = ProfileId::generate();
            let ids = vec!["c1-1".to_owned()];
            {
                let store = Arc::new(zephium_store::SqliteStore::open(dir.path()).unwrap());
                let labels = ChatLabels(store);
                labels.record(&profile, "c1-1", "claude_code", "sonnet");
                assert!(!labels.meta(&profile, &ids)[0].archived);
                assert!(labels.archive(&profile, "c1-1", true));
                assert!(!labels.archive(&profile, "bad id", true));
            }
            // A restart reads the flag back from fork.sqlite.
            let store = Arc::new(zephium_store::SqliteStore::open(dir.path()).unwrap());
            let labels = ChatLabels(store);
            let found = labels.meta(&profile, &ids);
            assert!(found[0].archived);
            assert_eq!(found[0].app, "claude_code");
            assert!(labels.archive(&profile, "c1-1", false));
            assert!(!labels.meta(&profile, &ids)[0].archived);
        }
    }
}

#[cfg(all(test, feature = "work-product"))]
pub(crate) use product::note_front;
#[cfg(feature = "work-product")]
pub(crate) use product::{
    all_groups, all_tabs, front_space, install, is_today_tab, observe_items, observe_tab,
    page_port, preference_changed, read_tab_text, GroupInfo, TabInfo,
};

#[cfg(not(feature = "work-product"))]
pub(crate) fn observe_items(_state: &zephium_ipc::ItemsState) {}
#[cfg(not(feature = "work-product"))]
pub(crate) fn front_space(_profile: &zephium_core::ids::ProfileId) -> String {
    String::new()
}
#[cfg(not(feature = "work-product"))]
pub(crate) fn observe_tab(_tab: &zephium_ipc::TabView) {}
#[cfg(not(feature = "work-product"))]
pub(crate) fn preference_changed(_key: &str, _value: &str) {}

macro_rules! with_service {
    ($none:expr, |$service:ident| $body:expr) => {{
        #[cfg(feature = "work-product")]
        {
            match product::service() {
                Some($service) => $body,
                None => $none,
            }
        }
        #[cfg(not(feature = "work-product"))]
        {
            $none
        }
    }};
}

pub(crate) fn valid_space(space: &str) -> bool {
    valid_tab(space)
}

/// The service, for the chat-tab commands in `assist_v2.rs`.
#[cfg(feature = "work-product")]
pub(crate) fn service() -> Option<&'static zephium_work_composition::page_assist::PageAssist> {
    product::service()
}

/// The assistant for a Space with `tab` in front: availability, the page chip and
/// the whole conversation.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_status(
    caller: WebviewWindow,
    space: String,
    tab: Option<String>,
) -> PageAssistStatusV1 {
    if !allowed(&caller, "page_assist_status")
        || !valid_space(&space)
        || tab.as_deref().is_some_and(|tab| !valid_tab(tab))
    {
        return unavailable_status(space, tab);
    }
    with_service!(unavailable_status(space, tab), |service| service
        .status(&space, tab.as_deref())
        .await)
}

/// Closed ids on every attachment; a Mail attach names one to fifty bounded
/// references (exactly one for a message), refused as invalid before the
/// service sees it.
fn attachments_valid(attachments: &[PageAssistAttachV1]) -> bool {
    attachments.iter().all(|attachment| match attachment {
        PageAssistAttachV1::Page { tab } | PageAssistAttachV1::Selection { tab } => valid_tab(tab),
        PageAssistAttachV1::Element { tab, pick } => valid_tab(tab) && valid_id(pick),
        PageAssistAttachV1::Mail { scope, refs } => mail_refs_ok(*scope, refs),
    })
}

/// Sends a message. Admission only; the reply arrives as events.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_ask(
    caller: WebviewWindow,
    request: PageAssistAskV1,
) -> PageAssistAskResponseV1 {
    let refused = |fault| PageAssistAskResponseV1 {
        reply: None,
        fault: Some(fault),
    };
    if !allowed(&caller, "page_assist_ask") {
        return refused(PageAssistFaultV1::Unavailable);
    }
    if !valid_space(&request.space)
        || !valid_id(&request.conversation)
        || !attachments_valid(&request.attachments)
        || request.text.len() > PAGE_ASSIST_MAX_QUESTION_BYTES
    {
        return refused(PageAssistFaultV1::Invalid);
    }
    with_service!(refused(PageAssistFaultV1::Unavailable), |service| {
        match service.ask(request).await {
            Ok((reply, task)) => {
                tauri::async_runtime::spawn(task);
                PageAssistAskResponseV1 {
                    reply: Some(reply),
                    fault: None,
                }
            }
            Err(fault) => refused(fault),
        }
    })
}

static CLI_STOP_HOOKS: std::sync::Mutex<Vec<std::sync::Arc<dyn Fn() + Send + Sync>>> =
    std::sync::Mutex::new(Vec::new());

/// Registers a callback invoked on Global Stop, private-window activation, and app exit
/// to terminate any live CLI `SessionProcess` trees.
#[allow(dead_code)]
pub(crate) fn register_cli_stop_hook(hook: std::sync::Arc<dyn Fn() + Send + Sync>) {
    CLI_STOP_HOOKS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push(hook);
}

/// Terminates all live warm CLI `SessionProcess` trees immediately.
pub(crate) fn kill_all_cli_sessions() {
    let hooks: Vec<_> = CLI_STOP_HOOKS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone();
    for hook in hooks {
        hook();
    }
}

/// Ends all active assist sessions and warm CLI processes when a private window activates.
pub(crate) fn on_private_window_active() {
    #[cfg(feature = "work-product")]
    if let Some(service) = product::service() {
        service.global_stop();
    }
    kill_all_cli_sessions();
}

/// Shuts down all assist services and warm CLI processes on app exit.
pub(crate) fn shutdown_sessions() {
    #[cfg(feature = "work-product")]
    if let Some(service) = product::service() {
        service.end_all();
    }
    kill_all_cli_sessions();
}

/// Removes any external Claude Code session file (`~/.claude/projects/*/<id>.jsonl`)
/// for `session_id`, refusing invalid or path-traversal ids.
fn cleanup_claude_sessions_in(projects_dir: &std::path::Path, session_id: &str) -> usize {
    if !valid_id(session_id) || session_id.contains('.') {
        return 0;
    }
    let Ok(entries) = std::fs::read_dir(projects_dir) else {
        return 0;
    };
    let filename = format!("{session_id}.jsonl");
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            let candidate = path.join(&filename);
            if candidate.is_file() && std::fs::remove_file(&candidate).is_ok() {
                removed += 1;
            }
        }
    }
    removed
}

fn user_home_dir() -> Option<std::path::PathBuf> {
    #[cfg(windows)]
    {
        std::env::var_os("USERPROFILE").map(std::path::PathBuf::from)
    }
    #[cfg(not(windows))]
    {
        std::env::var_os("HOME").map(std::path::PathBuf::from)
    }
}

/// Best-effort cleanup of external CLI session files for a deleted conversation.
pub(crate) fn cleanup_cli_session_files(session_id: &str) {
    if let Some(home) = user_home_dir() {
        let projects = home.join(".claude").join("projects");
        let _ = cleanup_claude_sessions_in(&projects, session_id);
    }
}

/// Global Stop: cancels every active assist run, clears queued messages,
/// and terminates all live CLI `SessionProcess` trees immediately.
#[tauri::command]
#[specta::specta]
pub(crate) async fn assist_global_stop(caller: WebviewWindow) -> bool {
    if !allowed(&caller, "assist_global_stop") {
        return false;
    }
    #[cfg(feature = "work-product")]
    if let Some(service) = product::service() {
        service.global_stop();
    }
    kill_all_cli_sessions();
    true
}

/// Stops the Space's running reply; nothing more is sent or applied.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_stop(caller: WebviewWindow, space: String) -> bool {
    allowed(&caller, "page_assist_stop") && with_service!(false, |service| service.stop(&space))
}

/// Whether a Mail notice answer may be recorded: never while a private window
/// is in front, and only for a bounded app name.
fn mail_notice_admitted(private: bool, notice: &PageAssistMailNoticeV1) -> bool {
    !private && notice.is_valid()
}

/// The person said yes to the Mail notice for this AI app (once per session,
/// T-491). Rust keeps the answer; until it is given a Mail attach for that app
/// is refused with `mail_notice_required` and nothing is read.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_mail_notice_accept(
    caller: WebviewWindow,
    notice: PageAssistMailNoticeV1,
) -> bool {
    allowed(&caller, "page_assist_mail_notice_accept")
        && mail_notice_admitted(crate::private_window::private_in_front(), &notice)
        && with_service!(false, |service| {
            service.accept_mail_notice(&notice.app);
            true
        })
}

/// Brings cite `n` of a reply into view on its page.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_cite(
    caller: WebviewWindow,
    conversation: String,
    reply: u32,
    n: u8,
) -> bool {
    allowed(&caller, "page_assist_cite")
        && valid_id(&conversation)
        && with_service!(false, |service| service.cite(&conversation, reply, n))
}

/// Emphasises an item's mark on its page while its card is hovered; none clears it.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_focus(
    caller: WebviewWindow,
    conversation: String,
    reply: u32,
    block: u16,
    n: Option<u8>,
) -> bool {
    allowed(&caller, "page_assist_focus")
        && valid_id(&conversation)
        && with_service!(false, |service| service.focus(
            &conversation,
            reply,
            block,
            n
        ))
}

/// Answers a waiting confirm, a proposed style or an offered handoff.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_decide(
    caller: WebviewWindow,
    conversation: String,
    reply: u32,
    block: u16,
    decision: PageAssistDecisionV1,
) -> bool {
    allowed(&caller, "page_assist_decide")
        && valid_id(&conversation)
        && with_service!(false, |service| service.decide(
            &conversation,
            reply,
            block,
            decision
        ))
}

/// Continues a paused reply after the person used the page; it reads again.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_resume(
    caller: WebviewWindow,
    conversation: String,
    reply: u32,
) -> bool {
    allowed(&caller, "page_assist_resume")
        && valid_id(&conversation)
        && with_service!(false, |service| service.resume(&conversation, reply))
}

/// Starts the Work a reply offered.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_continue(
    caller: WebviewWindow,
    conversation: String,
    reply: u32,
    block: u16,
) -> PageAssistContinueV1 {
    let unavailable = PageAssistContinueV1 {
        work: None,
        fault: Some(PageAssistFaultV1::Unavailable),
    };
    if !allowed(&caller, "page_assist_continue") || !valid_id(&conversation) {
        return unavailable;
    }
    with_service!(unavailable, |service| service
        .continue_work(&conversation, reply, block)
        .await)
}

/// Starts a new conversation in the Space; the old one stays in history.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_new(caller: WebviewWindow, space: String) -> bool {
    allowed(&caller, "page_assist_new")
        && valid_space(&space)
        && with_service!(false, |service| service.new_conversation(&space))
}

/// Past conversations of the Space's profile, newest first.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_history(
    caller: WebviewWindow,
    space: String,
) -> PageAssistHistoryV1 {
    let empty = PageAssistHistoryV1 {
        version: VERSION,
        conversations: Vec::new(),
    };
    if !allowed(&caller, "page_assist_history") || !valid_space(&space) {
        return empty;
    }
    with_service!(empty, |service| service.history(&space))
}

/// Shows a past conversation in the Space.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_open(
    caller: WebviewWindow,
    space: String,
    conversation: String,
) -> bool {
    allowed(&caller, "page_assist_open")
        && valid_space(&space)
        && valid_id(&conversation)
        && with_service!(false, |service| service.open(&space, &conversation))
}

/// Deletes a conversation.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_delete(
    caller: WebviewWindow,
    space: String,
    conversation: String,
) -> bool {
    let deleted = allowed(&caller, "page_assist_delete")
        && valid_space(&space)
        && valid_id(&conversation)
        && with_service!(false, |service| service.delete(&space, &conversation));
    if deleted {
        cleanup_cli_session_files(&conversation);
    }
    deleted
}

/// Longest title a rename may carry, in bytes: 60 characters of up to four
/// bytes each. The service trims it and checks the characters again.
const MAX_RENAME_BYTES: usize = 60 * 4;

/// A saved conversation is named or pinned only outside a private window
/// (a private window saves nothing) and with closed ids.
fn history_edit_admitted(private: bool, space: &str, conversation: &str) -> bool {
    !private && valid_space(space) && valid_id(conversation)
}

fn rename_admitted(private: bool, space: &str, conversation: &str, title: &str) -> bool {
    history_edit_admitted(private, space, conversation)
        && !title.trim().is_empty()
        && title.len() <= MAX_RENAME_BYTES
        && !title.chars().any(char::is_control)
}

/// Gives a saved conversation the person's own title (1 to 60 characters).
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_rename(
    caller: WebviewWindow,
    space: String,
    conversation: String,
    title: String,
) -> bool {
    allowed(&caller, "page_assist_rename")
        && rename_admitted(
            crate::private_window::private_in_front(),
            &space,
            &conversation,
            &title,
        )
        && with_service!(false, |service| service.rename(
            &space,
            &conversation,
            &title
        ))
}

/// Pins or unpins a saved conversation; at most ten stay pinned.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_pin(
    caller: WebviewWindow,
    space: String,
    conversation: String,
    pinned: bool,
) -> bool {
    allowed(&caller, "page_assist_pin")
        && history_edit_admitted(
            crate::private_window::private_in_front(),
            &space,
            &conversation,
        )
        && with_service!(false, |service| service.pin(&space, &conversation, pinned))
}

/// Archives or unarchives a saved conversation (T-792). Archiving closes its
/// tab; it stays in History under Archived until unarchived or deleted.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_archive(
    caller: WebviewWindow,
    space: String,
    conversation: String,
    archived: bool,
) -> bool {
    allowed(&caller, "page_assist_archive")
        && history_edit_admitted(
            crate::private_window::private_in_front(),
            &space,
            &conversation,
        )
        && with_service!(false, |service| service.archive(
            &space,
            &conversation,
            archived
        ))
}

/// The person picks an element on the tab; resolves when they pick or cancel.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_pick(
    caller: WebviewWindow,
    space: String,
    tab: String,
) -> PageAssistPickResponseV1 {
    let unavailable = PageAssistPickResponseV1 {
        pick: None,
        fault: Some(PageAssistFaultV1::Unavailable),
    };
    if !allowed(&caller, "page_assist_pick") || !valid_space(&space) || !valid_tab(&tab) {
        return unavailable;
    }
    with_service!(unavailable, |service| service.pick(&space, &tab).await)
}

/// Ends a pick in progress.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_pick_cancel(caller: WebviewWindow, tab: String) -> bool {
    allowed(&caller, "page_assist_pick_cancel")
        && valid_tab(&tab)
        && with_service!(false, |service| {
            service.pick_cancel(&tab);
            true
        })
}

/// Detaches a picked element and removes its outline.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_detach(caller: WebviewWindow, tab: String, pick: String) -> bool {
    allowed(&caller, "page_assist_detach")
        && valid_tab(&tab)
        && valid_id(&pick)
        && with_service!(false, |service| service.detach(&tab, &pick))
}

/// The panel closed: marks and picks leave the Space's pages.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_assist_close(caller: WebviewWindow, space: String) -> bool {
    allowed(&caller, "page_assist_close")
        && valid_space(&space)
        && with_service!(false, |service| {
            service.close(&space);
            true
        })
}

/// The page styles of the site in `tab`.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_styles(caller: WebviewWindow, tab: String) -> PageStylesV1 {
    if !allowed(&caller, "page_styles") {
        return no_styles(tab);
    }
    with_service!(no_styles(tab), |service| service.styles(&tab))
}

/// Turns one of the site's styles on or off.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_style_toggle(
    caller: WebviewWindow,
    tab: String,
    style: String,
    enabled: bool,
) -> PageStylesV1 {
    if !allowed(&caller, "page_style_toggle") || !valid_id(&style) {
        return no_styles(tab);
    }
    with_service!(no_styles(tab), |service| service
        .toggle_style(&tab, &style, enabled))
}

/// Deletes one of the site's styles.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_style_remove(
    caller: WebviewWindow,
    tab: String,
    style: String,
) -> PageStylesV1 {
    if !allowed(&caller, "page_style_remove") || !valid_id(&style) {
        return no_styles(tab);
    }
    with_service!(no_styles(tab), |service| service.remove_style(&tab, &style))
}

#[cfg(feature = "work-product")]
fn profile_of(profile: &str) -> Option<zephium_core::ids::ProfileId> {
    zephium_core::ids::ProfileId::parse(profile).filter(|id| id.to_string() == profile)
}

/// Every site's page styles in `profile`, for Settings.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_styles_all(caller: WebviewWindow, profile: String) -> PageStylesAllV1 {
    if !allowed(&caller, "page_styles_all") {
        return no_profile_styles(profile);
    }
    with_service!(no_profile_styles(profile), |service| {
        match profile_of(&profile) {
            Some(id) => service.all_styles(&id),
            None => no_profile_styles(profile),
        }
    })
}

/// Turns one of a site's styles on or off from Settings.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_style_toggle_for(
    caller: WebviewWindow,
    profile: String,
    site: String,
    style: String,
    enabled: bool,
) -> PageStylesAllV1 {
    if !allowed(&caller, "page_style_toggle_for") || !valid_id(&style) || site.len() > 253 {
        return no_profile_styles(profile);
    }
    with_service!(no_profile_styles(profile), |service| {
        match profile_of(&profile) {
            Some(id) => service.toggle_style_for(&id, &site, &style, enabled),
            None => no_profile_styles(profile),
        }
    })
}

/// Deletes one of a site's styles from Settings.
#[tauri::command]
#[specta::specta]
pub(crate) async fn page_style_remove_for(
    caller: WebviewWindow,
    profile: String,
    site: String,
    style: String,
) -> PageStylesAllV1 {
    if !allowed(&caller, "page_style_remove_for") || !valid_id(&style) || site.len() > 253 {
        return no_profile_styles(profile);
    }
    with_service!(no_profile_styles(profile), |service| {
        match profile_of(&profile) {
            Some(id) => service.remove_style_for(&id, &site, &style),
            None => no_profile_styles(profile),
        }
    })
}

#[cfg(feature = "work-product")]
pub(crate) fn store() -> Option<std::sync::Arc<zephium_store::SqliteStore>> {
    product::store()
}

#[cfg(feature = "work-product")]
pub(crate) fn engine() -> Option<std::sync::Arc<zephium_engine::WebviewEngine>> {
    product::engine()
}

/// The page-assist service, for page translation (fork T-959).
#[cfg(feature = "work-product")]
pub(crate) fn translate_service(
) -> Option<&'static zephium_work_composition::page_assist::PageAssist> {
    product::service()
}

#[cfg(feature = "work-product")]
pub(crate) fn tab_epoch_and_meta(tab: &str) -> Option<(u64, String, Option<String>)> {
    product::tab_epoch_and_meta(tab)
}

#[cfg(feature = "work-product")]
pub(crate) fn tab_site_style(
    tab: &str,
    id: &str,
) -> Option<(zephium_core::ids::ProfileId, String, bool)> {
    product::service()?.tab_site_style(tab, id)
}

#[cfg(feature = "work-product")]
pub(crate) fn upsert_reserved_style(
    tab: &str,
    id: &str,
    summary: &str,
    css: Option<&str>,
) -> Option<(zephium_core::ids::ProfileId, String)> {
    product::service()?.upsert_reserved_style(tab, id, summary, css)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tab_and_style_ids_are_closed() {
        assert!(valid_tab("01HZX3J5Q4F0Y8N9W2E6R7T1M3"));
        for bad in ["", "a b", "../x", &"a".repeat(65)] {
            assert!(!valid_tab(bad), "{bad}");
        }
        assert!(valid_id("s123-4"));
        assert!(!valid_id("s1\"};"));
    }

    #[test]
    fn cleanup_claude_sessions_removes_matching_file_and_refuses_traversal() {
        let dir = tempfile::tempdir().unwrap();
        let proj = dir.path().join("proj-a");
        std::fs::create_dir_all(&proj).unwrap();
        let target = proj.join("conv-123.jsonl");
        let other = proj.join("conv-999.jsonl");
        std::fs::write(&target, b"{}").unwrap();
        std::fs::write(&other, b"{}").unwrap();

        assert_eq!(cleanup_claude_sessions_in(dir.path(), "../conv-123"), 0);
        assert_eq!(cleanup_claude_sessions_in(dir.path(), "conv.123"), 0);
        assert!(target.exists());

        assert_eq!(cleanup_claude_sessions_in(dir.path(), "conv-123"), 1);
        assert!(!target.exists());
        assert!(other.exists());
    }

    #[test]
    fn private_window_and_global_stop_invoke_cli_stop_hooks() {
        let stopped = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let flag = stopped.clone();
        register_cli_stop_hook(std::sync::Arc::new(move || {
            flag.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        }));
        on_private_window_active();
        assert_eq!(stopped.load(std::sync::atomic::Ordering::SeqCst), 1);
        shutdown_sessions();
        assert_eq!(stopped.load(std::sync::atomic::Ordering::SeqCst), 2);
    }

    fn mail_ref(uid: u32) -> MailRefV1 {
        MailRefV1 {
            account: "m01".to_owned(),
            folder: "INBOX".to_owned(),
            uid,
        }
    }

    fn mail(scope: MailScopeV1, refs: Vec<MailRefV1>) -> Vec<PageAssistAttachV1> {
        vec![PageAssistAttachV1::Mail { scope, refs }]
    }

    #[test]
    fn a_mail_attach_with_bad_references_is_refused_before_the_service() {
        assert!(attachments_valid(&mail(
            MailScopeV1::Message,
            vec![mail_ref(1)]
        )));
        assert!(attachments_valid(&mail(
            MailScopeV1::Selection,
            (1..=50).map(mail_ref).collect()
        )));
        assert!(!attachments_valid(&mail(MailScopeV1::Thread, Vec::new())));
        assert!(!attachments_valid(&mail(
            MailScopeV1::Selection,
            (1..=51).map(mail_ref).collect()
        )));
        assert!(!attachments_valid(&mail(
            MailScopeV1::Message,
            vec![mail_ref(1), mail_ref(2)]
        )));
        for (account, folder) in [("", "INBOX"), ("m01", "IN\u{0}BOX"), ("a\nb", "INBOX")] {
            let refs = vec![MailRefV1 {
                account: account.to_owned(),
                folder: folder.to_owned(),
                uid: 1,
            }];
            assert!(
                !attachments_valid(&mail(MailScopeV1::Message, refs)),
                "{account:?} {folder:?}"
            );
        }
        let long = vec![MailRefV1 {
            account: "a".repeat(65),
            folder: "INBOX".to_owned(),
            uid: 1,
        }];
        assert!(!attachments_valid(&mail(MailScopeV1::Message, long)));
        // One bad attachment among good ones refuses the whole message.
        let mut mixed = vec![PageAssistAttachV1::Page {
            tab: "t1".to_owned(),
        }];
        mixed.extend(mail(MailScopeV1::Thread, Vec::new()));
        assert!(!attachments_valid(&mixed));
    }

    #[test]
    fn rename_and_pin_are_refused_in_a_private_window_and_for_bad_input() {
        let (space, chat) = ("space-1", "c1-1");
        assert!(history_edit_admitted(false, space, chat));
        assert!(!history_edit_admitted(true, space, chat));
        assert!(!history_edit_admitted(false, "", chat));
        assert!(!history_edit_admitted(false, "a b", chat));
        assert!(!history_edit_admitted(false, space, "c1\"};"));
        assert!(!history_edit_admitted(false, space, ""));

        assert!(rename_admitted(false, space, chat, "Pricing questions"));
        assert!(rename_admitted(false, space, chat, &"ж".repeat(60)));
        assert!(!rename_admitted(true, space, chat, "Pricing"));
        assert!(!rename_admitted(false, space, chat, ""));
        assert!(!rename_admitted(false, space, chat, "   "));
        assert!(!rename_admitted(false, space, chat, "two\nlines"));
        assert!(!rename_admitted(false, space, chat, &"x".repeat(241)));
        assert!(!rename_admitted(false, space, "bad id", "Pricing"));
    }

    #[test]
    fn the_mail_notice_is_never_accepted_in_a_private_window_or_for_a_bad_name() {
        let notice = |app: &str| PageAssistMailNoticeV1 {
            app: app.to_owned(),
        };
        assert!(mail_notice_admitted(false, &notice("claude_code")));
        assert!(!mail_notice_admitted(true, &notice("claude_code")));
        assert!(!mail_notice_admitted(false, &notice("")));
        assert!(!mail_notice_admitted(false, &notice(&"a".repeat(65))));
        assert!(!mail_notice_admitted(false, &notice("claude\ncode")));
    }

    #[cfg(feature = "work-product")]
    #[test]
    fn the_mail_port_refuses_in_a_private_window_and_maps_mail_errors_without_text() {
        use super::product::{ask_scope, mail_refusal, owned_refs, private_gate};
        use crate::mail::MailErrorV1 as E;
        use zephium_work_composition::page_assist::port::MailRefusal;
        assert_eq!(private_gate(true), Err(MailRefusal::Private));
        assert_eq!(private_gate(false), Ok(()));
        assert_eq!(mail_refusal(E::Private), MailRefusal::Private);
        assert_eq!(mail_refusal(E::Disabled), MailRefusal::Disabled);
        assert_eq!(mail_refusal(E::NotFound), MailRefusal::NotFound);
        for other in [
            E::InvalidInput,
            E::Offline,
            E::AuthFailed,
            E::Busy,
            E::Internal,
        ] {
            assert_eq!(mail_refusal(other), MailRefusal::Invalid, "{other:?}");
        }
        assert_eq!(
            ask_scope(MailScopeV1::Thread),
            zephium_mail::ask_text::AskScope::Thread
        );
        assert_eq!(
            owned_refs(&[mail_ref(7)]),
            vec![("m01".to_owned(), "INBOX".to_owned(), 7)]
        );
    }

    #[cfg(feature = "work-product")]
    #[tokio::test]
    async fn the_mail_port_answers_disabled_when_mail_is_off_and_private_first() {
        use super::product::{ask_scope, mail_refusal, owned_refs};
        use zephium_work_composition::page_assist::port::MailRefusal;
        let refs = owned_refs(&[mail_ref(1)]);
        let scope = ask_scope(MailScopeV1::Message);
        let off = crate::mail::ask_text_with(false, false, scope, &refs).await;
        assert_eq!(off.map_err(mail_refusal), Err(MailRefusal::Disabled));
        let private = crate::mail::ask_text_with(true, false, scope, &refs).await;
        assert_eq!(private.map_err(mail_refusal), Err(MailRefusal::Private));
    }
}

/// "Run in Work" from the Ask panel: the same Work documents and operation
/// owner the panel's own Work flow uses, in order.
#[cfg(feature = "work-product")]
mod handoff {
    use super::*;
    use std::time::Duration;
    use zephium_core::ids::{ItemId, ProfileId, SpaceId};
    use zephium_core::work::authoring::WorkAuthoringIntent;
    use zephium_core::work::context::{
        url_revision, WorkContextSelectionItem, WorkContextSelectionV1,
    };
    use zephium_core::work::environment::{
        WorkEnvironmentCall, WorkEnvironmentEdit, WorkEnvironmentIntent, WorkEnvironmentReference,
        WorkEnvironmentReply, WorkEnvironmentSnapshot,
    };
    use zephium_core::work::runtime::WorkRuntimeIntent;
    use zephium_core::work::{WorkCommandId, WorkError};
    use zephium_ipc::work::{
        WorkAuthoringCommandV1, WorkCallV1, WorkCommandV1, WorkOperationStateV1, WorkOperationV1,
        WorkReplyV1,
    };

    const TIMEOUT: Duration = Duration::from_secs(8);
    const MAX_TITLE_CHARS: usize = 80;

    async fn call(
        app: &tauri::AppHandle,
        profile: ProfileId,
        call: WorkCallV1,
    ) -> Result<WorkReplyV1, WorkError> {
        let request = app
            .state::<zephium_app::Handle>()
            .work_call(profile, call)?;
        let response = tokio::time::timeout(TIMEOUT, request.response(profile))
            .await
            .map_err(|_| WorkError::OutcomeUnknown)?;
        match response.reply {
            WorkReplyV1::Error { .. } => Err(WorkError::Unavailable),
            reply => Ok(reply),
        }
    }

    fn environment(intent: WorkEnvironmentIntent) -> WorkCallV1 {
        WorkCallV1::Environment {
            version: 1,
            request: WorkEnvironmentCall::Command {
                command: WorkCommandId::generate(),
                intent,
            },
        }
    }

    fn added(
        snapshot: &WorkEnvironmentSnapshot,
        reference: WorkEnvironmentReference,
    ) -> WorkEnvironmentIntent {
        WorkEnvironmentIntent::Edit {
            id: snapshot.id,
            expected: snapshot.revision,
            edit: WorkEnvironmentEdit::Add {
                reference,
                area: None,
            },
        }
    }

    fn applied(reply: WorkReplyV1) -> Result<Box<WorkEnvironmentSnapshot>, WorkError> {
        match reply {
            WorkReplyV1::Environment {
                reply: WorkEnvironmentReply::Applied { snapshot, .. },
            } => Ok(snapshot),
            _ => Err(WorkError::Unavailable),
        }
    }

    /// The panel's own routine grant and limits (`AGENT_GRANT`, `AGENT_LIMITS`
    /// in `frame/src/domain/work/work-model.ts`).
    pub(super) fn begin_agent() -> Result<WorkRuntimeIntent, WorkError> {
        serde_json::from_value(serde_json::json!({
            "kind": "begin_agent",
            "grant": {
                "provider": "open_ai",
                "model": "gpt-6-luna",
                "max_turns": 10,
                "max_steps": 32,
                "browse_hops": 4
            },
            "limits": {
                "model_tokens": 1_000_000,
                "cost_micro_usd": 3_000_000,
                "operations": 256,
                "timeout_seconds": 1800,
                "max_workers": 4
            }
        }))
        .map_err(|_| WorkError::Invalid)
    }

    /// Creates a Work in the Space with the handoff's tabs and objective on
    /// its canvas, then begins a run with those tabs as context.
    pub(super) async fn start(
        app: &tauri::AppHandle,
        profile: ProfileId,
        space: &str,
        start: &zephium_work_composition::page_assist::port::WorkStart,
        tabs: &[(String, String)],
    ) -> Result<String, WorkError> {
        let space = SpaceId::parse(space).ok_or(WorkError::Invalid)?;
        let intent = begin_agent()?;
        let title = zephium_work_composition::page_assist::core::text::bounded(
            &zephium_work_composition::page_assist::core::text::clean(&start.title),
            MAX_TITLE_CHARS,
        );
        let mut snapshot = applied(
            call(
                app,
                profile,
                environment(WorkEnvironmentIntent::Create { space, title }),
            )
            .await?,
        )?;
        let mut items = Vec::new();
        for (tab, url) in tabs {
            let Some(tab) = ItemId::parse(tab) else {
                continue;
            };
            let browser = WorkEnvironmentReference::Browser { tab };
            snapshot =
                applied(call(app, profile, environment(added(&snapshot, browser.clone()))).await?)?;
            if let Some(element) = snapshot
                .elements
                .iter()
                .find(|element| element.reference == browser)
            {
                items.push(WorkContextSelectionItem {
                    element: element.id,
                    revision: url_revision(url),
                });
            }
        }
        let WorkReplyV1::AuthoringApplied { receipt } = call(
            app,
            profile,
            WorkCallV1::Author {
                command: WorkAuthoringCommandV1 {
                    version: 1,
                    command: WorkCommandId::generate(),
                    intent: WorkAuthoringIntent::Create {
                        objective: start.objective.clone(),
                    },
                },
            },
        )
        .await?
        else {
            return Err(WorkError::Unavailable);
        };
        // The objective joins the canvas beside its tabs; the run does not
        // depend on it, so a refusal here does not stop the run.
        let objective = WorkEnvironmentReference::Objective {
            objective: receipt.work,
        };
        let _ = call(app, profile, environment(added(&snapshot, objective))).await;
        let operation = WorkCommandId::generate();
        let input = WorkOperationV1::Run {
            command: WorkCommandV1 {
                version: 1,
                work: receipt.work,
                expected_revision: receipt.applied_revision,
                command: WorkCommandId::generate(),
                intent,
            },
            context: (!items.is_empty()).then_some(WorkContextSelectionV1 {
                environment: snapshot.id,
                items,
                tabs: false,
                blocks: false,
            }),
            signed_in: Default::default(),
        };
        match super::super::work_product::admit_run(app, profile, operation, input)? {
            WorkOperationStateV1::Refused { .. } => Err(WorkError::Unavailable),
            _ => Ok(receipt.work.to_string()),
        }
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn the_grant_matches_the_panels_own() {
            assert!(super::begin_agent().is_ok());
            let frame = include_str!("../../frame/src/domain/work/work-model.ts");
            for pinned in [
                "provider: \"open_ai\"",
                "model: \"gpt-6-luna\"",
                "max_turns: 10",
                "max_steps: 32",
                "browse_hops: 4",
                "model_tokens: 1_000_000",
                "cost_micro_usd: 3_000_000",
                "operations: 256",
                "timeout_seconds: 1800",
                "max_workers: 4",
            ] {
                assert!(
                    frame.contains(pinned),
                    "{pinned} drifted from the panel's grant"
                );
            }
        }
    }
}
