//! Validated UI preferences shared by desktop admission and the application actor.
pub const KEYS: &[&str] = &[
    "appearance",
    "search.engine",
    "search.shortcuts",
    "search.custom-url",
    "search.suggestions",
    "sidebar.mode",
    "sidebar.width",
    "ui.accent",
    "ui.material",
    "ui.reduce-motion",
    "ui.newtab-greeting",
    "ui.newtab-name",
    "ui.newtab-clock",
    "ui.newtab-clock-format",
    "ui.newtab-tasks",
    "ui.newtab-background",
    "ui.newtab-image",
    "ui.newtab-dim",
    "ui.newtab-wordmark",
    "ui.newtab-trackers",
    "ui.newtab-banners",
    "ui.newtab-focus",
    "ui.tab-layout",
    "onboarding",
    "ai.enabled",
    "work.enabled",
    "work.screenshots",
    "ui.language",
    "ui.density",
    "ui.text-size",
    "ui.contrast",
    "search.history",
    "tabs.new-position",
    "tabs.after-close",
    "tabs.switch-to-open",
    "tabs.mouse-gestures",
    "tabs.automatic-pip",
    "tabs.startup",
    "tabs.startup-pages",
    "tabs.home",
    "tabs.new-page",
    "network.proxy",
    "network.proxy-address",
    "time.track",
    "time.retention",
    "focus.minutes",
    "focus.breaks",
    "focus.goal",
    "focus.blocked",
    "performance.sleep",
    "performance.after",
    "performance.memory",
    "performance.exceptions",
    "updates.auto-check",
    "notice.seen-version",
    "notice.security-dismissed",
    "ui.theme",
    "ui.theme-custom",
    "ui.window-tint",
    "ui.font",
    "ui.font-size",
    "ui.code-font",
    "tabs.archive",
    "tabs.external-position",
    "tabs.close-button",
    "ui.theme-contrast",
    "mail.enabled",
    "calendar.enabled",
    "notes.enabled",
    "tasks.enabled",
    "time.enabled",
    "work.favourite-models",
    "zoom.default",
    "privacy.smartscreen",
    "privacy.strip-tracking",
    "privacy.clear-on-quit",
    "mail.notifications",
    "assist.keep_attachments",
    "assist.permission_mode",
    "assist.auto_compact",
    "assist.auto_compact_tokens",
    "assist.sandbox_python",
    "assist.auto_send_email",
    "assist.auto_send_accounts",
    "assist.font-size",
    "calendar.reminders",
    "calendar.quick_create",
    "calendar.default_reminder",
    "calendar.custom_days",
    "notifications.enabled",
    "focus.notifications",
    "work.notifications",
    "calendar.invitation_decline",
    "calendar.invitation_cancel",
    "mail.remote_images",
    "mail.default_account",
    "mail.undo_send",
    "calendar.time_zone",
    "calendar.secondary_time_zone",
    "calendar.teams_join_target",
    "calendar.meeting_url",
    "permissions.default.camera",
    "permissions.default.microphone",
    "permissions.default.geolocation",
    "permissions.default.notifications",
    "permissions.default.clipboard_read",
    "permissions.default.midi",
    "permissions.default.sensors",
    "permissions.default.local_fonts",
    "permissions.default.automatic_downloads",
    "permissions.default.popups",
    "permissions.default.downloads",
    "permissions.default.app_links",
    "blocker.list.annoyances",
    "blocker.list.cookies",
    "blocker.cookie_banners",
    "blocker.list.social",
    "blocker.list.malware",
    "blocker.list.adguard_extra",
    "blocker.list.ublock_extra",
    "ui.time-format",
    "ui.date-format",
    "ui.week-start",
    "calendar.work_days",
    "calendar.work_start",
    "calendar.work_end",
    "essentials.keep_alive",
    "ui.custom-colours",
    "ui.remembered",
    "work.note_hues",
];

/// Fork (T-1405): Work notes whose chosen colour is kept.
pub const MAX_NOTE_HUES: usize = 500;
/// Longest note id in `work.note_hues`, in bytes.
const MAX_NOTE_ID_BYTES: usize = 64;
/// Longest whole `work.note_hues` value, in bytes.
const MAX_NOTE_HUES_BYTES: usize = 48 * 1024;

/// Fork: whether a stored `work.note_hues` value is acceptable: empty, or a
/// JSON object of at most 500 entries from note id to one of the six colours.
pub fn note_hues_allowed(value: &str) -> bool {
    if value.is_empty() {
        return true;
    }
    if value.len() > MAX_NOTE_HUES_BYTES {
        return false;
    }
    let Ok(serde_json::Value::Object(entries)) = serde_json::from_str(value) else {
        return false;
    };
    entries.len() <= MAX_NOTE_HUES
        && entries.iter().all(|(id, hue)| {
            !id.is_empty()
                && id.len() <= MAX_NOTE_ID_BYTES
                && id.bytes().all(|byte| byte.is_ascii_graphic())
                && matches!(
                    hue.as_str(),
                    Some("lemon" | "sky" | "mint" | "peach" | "lilac" | "rose")
                )
        })
}

/// SmartScreen ships on. Only an explicit persisted false disables the
/// Windows controller requirement; malformed or missing settings keep it on.
pub fn smartscreen_required(value: Option<&str>) -> bool {
    value != Some("false")
}

/// Fork (T-955): stripping tracking parameters ships on. Only an explicit
/// persisted false disables it.
pub fn strip_tracking_enabled(value: Option<&str>) -> bool {
    value != Some("false")
}

/// Fork: the value `blocker.list.cookies` holds for a stored
/// `blocker.cookie_banners` value, so the engine's list switch follows the
/// person's choice. Refuse and hide switch the cookie list on, off switches it
/// off; a missing or unknown value means refuse, which is on.
pub fn cookie_list_switch(banners: Option<&str>) -> &'static str {
    if banners == Some("off") {
        "false"
    } else {
        "true"
    }
}

/// Fork: Essentials that may be kept running in the background at once.
pub const MAX_KEEP_ALIVE_ESSENTIALS: usize = 4;

/// Fork: the sites a stored `essentials.keep_alive` value names, one host per
/// line. A value that is not allowed names none, so a hand-edited store can
/// only shorten the list.
pub fn keep_alive_sites(value: &str) -> Vec<String> {
    if value_allowed("essentials.keep_alive", value) {
        value.lines().map(str::to_owned).collect()
    } else {
        Vec::new()
    }
}

/// Fork: at most twenty mail accounts may send without a card.
pub const MAX_AUTO_SEND_ACCOUNTS: usize = 20;

/// Fork: the mail accounts a stored `assist.auto_send_accounts` value names,
/// one account id per line. A value that is not allowed names none, so a
/// hand-edited store can only shorten the list.
pub fn auto_send_accounts(value: &str) -> Vec<String> {
    if value_allowed("assist.auto_send_accounts", value) {
        value.lines().map(str::to_owned).collect()
    } else {
        Vec::new()
    }
}

/// Pages "Open specific pages" may hold.
pub const MAX_STARTUP_PAGES: usize = 10;

/// The addresses of a stored startup list, as web pages and without
/// repeats. Text that is not an address is dropped, so a hand-edited store
/// can only shorten the list.
pub fn startup_pages(value: &str) -> Vec<String> {
    let mut pages = Vec::new();
    for line in value.lines() {
        let Some(page) = crate::navigation::web_address(line) else {
            continue;
        };
        let page = page.to_string();
        if !pages.contains(&page) {
            pages.push(page);
        }
    }
    pages.truncate(MAX_STARTUP_PAGES);
    pages
}

/// The home page a stored value names, if it is a web address.
pub fn home_page(value: &str) -> Option<String> {
    crate::navigation::web_address(value).map(|page| page.to_string())
}

/// The person's own video meeting room: an `https` address of at most 2,000
/// bytes with a host and no credentials.
pub fn meeting_room(value: &str) -> Option<url::Url> {
    if value.len() > 2_000 || value.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let url = url::Url::parse(value).ok()?;
    (url.scheme() == "https"
        && url.host_str().is_some_and(|host| !host.is_empty())
        && url.username().is_empty()
        && url.password().is_none())
    .then_some(url)
}

/// A bounded new-tab preference, without treating invalid input as a search.
pub fn new_tab_page(value: &str) -> Option<String> {
    (value.len() <= 2048).then(|| home_page(value)).flatten()
}

/// Interface languages a person may choose, by BCP 47 tag. One without a
/// translation yet shows English; a translation lands by adding its locale to
/// `project.inlang`. Mirrors `INTERFACE_LANGUAGES` in the frame.
pub const LANGUAGES: &[&str] = &[
    "system", "en", "ar", "bg", "bn", "ca", "cs", "da", "de", "el", "es", "es-419", "et", "fa",
    "fi", "fil", "fr", "he", "hi", "hr", "hu", "id", "it", "ja", "ko", "lt", "lv", "ms", "nb",
    "nl", "pl", "pt-BR", "pt-PT", "ro", "ru", "sk", "sl", "sr", "sv", "sw", "ta", "te", "th", "tr",
    "uk", "vi", "zh-CN", "zh-TW",
];

/// Monospaced faces for code, by id. The system's own on each platform, or
/// one the person has installed; the frame offers only those it can find.
pub const CODE_FONTS: &[&str] = &[
    "system",
    "menlo",
    "jetbrains-mono",
    "fira-code",
    "ibm-plex-mono",
    "cascadia-code",
    "source-code-pro",
    "consolas",
];

/// Interface faces, by id: the system's own, then eight open-source faces the
/// frame bundles and loads when one is chosen. Mirrors `INTERFACE_FONTS` in
/// the frame.
pub const INTERFACE_FONTS: &[&str] = &[
    "system",
    "inter",
    "source-sans",
    "ibm-plex-sans",
    "atkinson",
    "nunito",
    "source-serif",
    "lexend",
    "jetbrains-mono",
];

/// Interface sizes in px; 13 is the default. Mirrors `FONT_SIZES` in the frame.
pub const INTERFACE_SIZES: &[&str] = &["12", "13", "14", "15", "16", "17", "18"];

/// The face an earlier release's interface font became (the system's rounded,
/// serif and monospaced faces are replaced by bundled ones).
fn retired_font(id: &str) -> Option<&'static str> {
    match id {
        "rounded" => Some("nunito"),
        "serif" => Some("source-serif"),
        "mono" => Some("jetbrains-mono"),
        _ => None,
    }
}

/// Settings from an earlier release carried into their replacements, as the
/// writes to make. Run once at startup: each retired value is reset as it is
/// carried, so a second run finds nothing to do.
pub fn migrations(stored: impl Fn(&str) -> Option<String>) -> Vec<(&'static str, String)> {
    let mut writes = Vec::new();
    if let Some(value) = stored("search.shortcuts").filter(|value| !value.is_empty()) {
        if let Some(registry) = crate::search::ShortcutRegistry::from_setting(&value) {
            if let Some(filtered) = registry.to_setting() {
                if filtered != value {
                    writes.push(("search.shortcuts", filtered));
                }
            }
        }
    }
    match stored("ui.text-size").as_deref() {
        Some("large") => {
            if stored("ui.font-size").is_none() {
                writes.push(("ui.font-size", "15".to_owned()));
            }
            writes.push(("ui.text-size", "default".to_owned()));
        }
        Some("small") => writes.push(("ui.text-size", "default".to_owned())),
        _ => {}
    }
    // The system's rounded, serif and monospaced faces are gone; a stored one
    // becomes the bundled face of the same kind.
    if let Some(font) = stored("ui.font").as_deref().and_then(retired_font) {
        writes.push(("ui.font", font.to_owned()));
    }
    // The quick accents are gone; a chosen one becomes the theme's accent.
    if let Some(accent) = stored("ui.accent").as_deref().and_then(retired_accent) {
        let theme = stored("ui.theme").unwrap_or_else(|| crate::theme::DEFAULT.to_owned());
        let custom = stored("ui.theme-custom");
        if let Some(carried) = crate::theme::with_accent(&theme, custom.as_deref(), accent) {
            writes.push(("ui.theme", crate::theme::CUSTOM.to_owned()));
            writes.push(("ui.theme-custom", carried));
        }
        writes.push(("ui.accent", "graphite".to_owned()));
    }
    if stored("ui.time-format").is_none() {
        if let Some(format) = stored("ui.newtab-clock-format") {
            if value_allowed("ui.time-format", &format) {
                writes.push(("ui.time-format", format));
            }
        }
    }
    writes
}

fn valid_work_days(value: &str) -> bool {
    if value.is_empty() || value.len() > 13 {
        return false;
    }
    let mut seen = [false; 7];
    let mut count = 0usize;
    for part in value.split(',') {
        if part.len() != 1 {
            return false;
        }
        let b = part.as_bytes()[0];
        if !(b'1'..=b'7').contains(&b) {
            return false;
        }
        let idx = (b - b'1') as usize;
        if seen[idx] {
            return false;
        }
        seen[idx] = true;
        count += 1;
    }
    (1..=7).contains(&count)
}

fn valid_hhmm(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 5 || bytes[2] != b':' {
        return false;
    }
    if !bytes[0].is_ascii_digit()
        || !bytes[1].is_ascii_digit()
        || !bytes[3].is_ascii_digit()
        || !bytes[4].is_ascii_digit()
    {
        return false;
    }
    let hour = (bytes[0] - b'0') * 10 + (bytes[1] - b'0');
    let minute = (bytes[3] - b'0') * 10 + (bytes[4] - b'0');
    hour <= 23 && minute <= 59
}

/// A retired quick accent as (light, dark) colours.
fn retired_accent(id: &str) -> Option<(crate::theme::Rgb, crate::theme::Rgb)> {
    Some(match id {
        "sky" => ([0x3b, 0x82, 0xe6], [0x7f, 0xb3, 0xf5]),
        "sage" => ([0x2f, 0x8a, 0x5e], [0x86, 0xc9, 0xa4]),
        "rose" => ([0xd2, 0x54, 0x5e], [0xee, 0x8f, 0x95]),
        "amber" => ([0xa5, 0x68, 0x0f], [0xe9, 0xb8, 0x72]),
        "teal" => ([0x18, 0x8a, 0x84], [0x6f, 0xc6, 0xc1]),
        "lavender" => ([0x6e, 0x5b, 0xd6], [0xb3, 0xa4, 0xf2]),
        "orchid" => ([0xb1, 0x4f, 0xa9], [0xdc, 0x9a, 0xd8]),
        _ => return None,
    })
}

/// AI: models, agents and dictation. Off, nothing model-backed runs and
/// no AI surface is shown; keys and data stay.
pub fn ai_enabled(stored: impl Fn(&str) -> Option<String>) -> bool {
    stored("ai.enabled").as_deref() != Some("false")
}

/// Whether a feature switch (`work`, `mail`, `calendar`, `notes`, `tasks`, `time`) is on.
pub fn feature_enabled(stored: impl Fn(&str) -> Option<String>, feature: &str) -> bool {
    match feature {
        "ai" => ai_enabled(stored),
        "work" => stored("work.enabled").as_deref() != Some("false"),
        "mail" => stored("mail.enabled").as_deref() != Some("false"),
        "calendar" => stored("calendar.enabled").as_deref() != Some("false"),
        "notes" => stored("notes.enabled").as_deref() != Some("false"),
        "tasks" => stored("tasks.enabled").as_deref() != Some("false"),
        "time" => stored("time.enabled").as_deref() != Some("false"),
        _ => true,
    }
}

/// Default automatic compaction threshold of an Ask Zephium chat, in estimated
/// tokens.
pub const ASSIST_COMPACT_TOKENS_DEFAULT: u32 = 500_000;
/// Smallest compaction threshold a setting may hold, in estimated tokens.
pub const ASSIST_COMPACT_TOKENS_MIN: u32 = 50_000;
/// Largest compaction threshold a setting may hold, in estimated tokens.
pub const ASSIST_COMPACT_TOKENS_MAX: u32 = 2_000_000;

/// The compaction threshold for a stored `assist.auto_compact_tokens` value: the
/// value when [`value_allowed`] accepts it, otherwise
/// [`ASSIST_COMPACT_TOKENS_DEFAULT`].
pub fn assist_compact_tokens(value: Option<&str>) -> u32 {
    value
        .filter(|value| value_allowed("assist.auto_compact_tokens", value))
        .and_then(|value| value.parse::<u32>().ok())
        .unwrap_or(ASSIST_COMPACT_TOKENS_DEFAULT)
}

/// True only for the exact stored value `always_allow`; anything else, including
/// a missing value, asks.
pub fn assist_always_allow(value: Option<&str>) -> bool {
    value == Some("always_allow")
}

pub fn value_allowed(key: &str, value: &str) -> bool {
    match key {
        "search.shortcuts" => crate::search::ShortcutRegistry::from_setting(value).is_some(),
        "search.custom-url" => value.is_empty() || crate::search::valid_template(value),
        "search.engine" => crate::search::SearchEngine::from_id(value).is_some(),
        "appearance" => matches!(value, "system" | "light" | "dark"),
        "sidebar.mode" => matches!(value, "default" | "compact" | "hidden"),
        "sidebar.width" => value
            .parse::<u16>()
            .is_ok_and(|width| (180..=460).contains(&width) && value == width.to_string()),
        "ui.accent" => matches!(
            value,
            "graphite" | "sky" | "sage" | "rose" | "amber" | "teal" | "lavender" | "orchid"
        ),
        // What the window is made of. `auto` is the system's best glass; a
        // system material the system cannot install falls back on its own.
        "ui.material" => matches!(
            value,
            "auto" | "liquid_glass" | "vibrancy" | "acrylic" | "mica" | "mica_alt" | "none"
        ),
        "ui.newtab-background" => matches!(value, "sky" | "image"),
        // An admitted local blob, never a URL or a filesystem path. The media
        // protocol resolves it only inside the current profile's store.
        "ui.newtab-image" => {
            value.is_empty()
                || (value.len() == 64
                    && value
                        .bytes()
                        .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)))
        }
        "ui.newtab-clock-format" => matches!(value, "system" | "12h" | "24h"),
        "ui.time-format" => matches!(value, "system" | "12h" | "24h"),
        "ui.date-format" => matches!(value, "system" | "dmy" | "mdy" | "ymd"),
        "ui.week-start" => matches!(value, "system" | "sunday" | "monday" | "saturday"),
        "calendar.work_days" => valid_work_days(value),
        "calendar.work_start" | "calendar.work_end" => valid_hhmm(value),
        "ui.tab-layout" => matches!(value, "vertical" | "horizontal"),
        "ui.language" => LANGUAGES.contains(&value),
        "ui.density" => matches!(value, "comfortable" | "compact"),
        // Retired for `ui.font-size`; still read once, by `migrations`.
        "ui.text-size" => matches!(value, "small" | "default" | "large"),
        "ui.theme" => crate::theme::theme_allowed(value),
        "ui.theme-custom" => value.is_empty() || crate::theme::parse_custom(value).is_some(),
        "ui.window-tint" => value
            .parse::<u8>()
            .is_ok_and(|tint| tint <= 100 && value == tint.to_string()),
        "ui.font" => INTERFACE_FONTS.contains(&value) || retired_font(value).is_some(),
        "ui.font-size" => INTERFACE_SIZES.contains(&value),
        "ui.code-font" => CODE_FONTS.contains(&value),
        "ui.theme-contrast" => crate::theme::contrast_allowed(value),
        "tabs.new-position" => matches!(value, "end" | "after-current"),
        // Where a link handed over by another application opens.
        "tabs.external-position" => {
            matches!(value, "new-tab" | "end" | "after-current" | "mini")
        }
        // How long a Today tab may sit unused before it closes into History.
        "tabs.archive" => matches!(value, "never" | "12h" | "1d" | "3d" | "7d" | "30d"),
        "tabs.close-button" => matches!(value, "hover" | "always"),
        "tabs.after-close" => matches!(value, "next" | "previous" | "recent"),
        // A new tab in front at launch; everything restored stays in the sidebar.
        "tabs.startup" => matches!(value, "continue" | "new-tab" | "pages"),
        // One web address per line, at most ten, none repeated.
        "tabs.startup-pages" => {
            let lines: Vec<&str> = value.lines().collect();
            lines.len() <= MAX_STARTUP_PAGES
                && !value.ends_with('\n')
                && lines.iter().enumerate().all(|(index, line)| {
                    crate::navigation::web_address(line).is_some_and(|page| {
                        !lines[..index].iter().any(|earlier| {
                            crate::navigation::web_address(earlier).as_ref() == Some(&page)
                        })
                    })
                })
        }
        // The system's proxy, or one proxy of a kind at one address.
        "network.proxy" => matches!(value, "system" | "http" | "socks5"),
        "network.proxy-address" => value.is_empty() || crate::proxy::parse_address(value).is_some(),
        "tabs.home" => value.is_empty() || home_page(value).is_some(),
        "tabs.new-page" => value.is_empty() || new_tab_page(value).is_some(),
        // Native writes `pending` on a fresh install; chrome only ever
        // finishes it, or asks for it again to replay.
        "onboarding" => matches!(value, "pending" | "done"),
        "time.retention" => matches!(value, "30" | "90" | "365"),
        "focus.minutes" => value.parse::<u16>().is_ok_and(|minutes| {
            value == minutes.to_string()
                && (crate::time::MIN_FOCUS_MINUTES..=crate::time::MAX_FOCUS_MINUTES)
                    .contains(&minutes)
        }),
        "focus.goal" => matches!(value, "30" | "60" | "120" | "180" | "240" | "360"),
        "performance.after" => matches!(value, "5" | "15" | "30" | "60"),
        "performance.memory" => matches!(value, "balanced" | "save-memory" | "keep-ready"),
        // One site per line, each already in the form the shell matches on.
        "focus.blocked" | "performance.exceptions" => {
            let sites: Vec<&str> = value.lines().collect();
            sites.len() <= crate::time::MAX_BLOCKED_SITES
                && !value.ends_with('\n')
                && sites.iter().enumerate().all(|(index, site)| {
                    crate::time::normalize_site(site).as_deref() == Some(*site)
                        && !sites[..index].contains(site)
                })
        }
        // Fork: at most four Essentials kept running, one normalised host per
        // line, none repeated.
        "essentials.keep_alive" => {
            let sites: Vec<&str> = value.lines().collect();
            sites.len() <= MAX_KEEP_ALIVE_ESSENTIALS
                && !value.ends_with('\n')
                && sites.iter().enumerate().all(|(index, site)| {
                    crate::time::normalize_site(site).as_deref() == Some(*site)
                        && !sites[..index].contains(site)
                })
        }
        // The models the person starred in Work's picker, one id per line.
        "work.favourite-models" => {
            let ids: Vec<&str> = value.lines().collect();
            ids.len() <= 64
                && !value.ends_with('\n')
                && ids.iter().enumerate().all(|(index, id)| {
                    !id.is_empty()
                        && id.len() <= 160
                        && id.bytes().all(|byte| byte.is_ascii_graphic())
                        && !ids[..index].contains(id)
                })
        }
        // The page zoom a site shows at until it has a level of its own.
        "zoom.default" => value.parse::<u16>().is_ok_and(|percent| {
            value == percent.to_string() && crate::zoom::DEFAULTS.contains(&percent)
        }),
        // The Zephium version a notice was last acknowledged at.
        "notice.seen-version" | "notice.security-dismissed" => {
            !value.is_empty()
                && value.len() <= 64
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'+' | b'-'))
        }
        // Fork: refuse cookie banners, only hide them, or leave them alone.
        "blocker.cookie_banners" => matches!(value, "refuse" | "hide" | "off"),
        "search.suggestions"
        | "ui.reduce-motion"
        | "ui.newtab-greeting"
        | "ui.newtab-name"
        | "ui.newtab-clock"
        | "ui.newtab-tasks"
        | "ui.newtab-dim"
        | "ui.newtab-wordmark"
        | "ui.newtab-trackers"
        | "ui.newtab-banners"
        | "ui.newtab-focus"
        | "ai.enabled"
        | "work.enabled"
        | "mail.enabled"
        | "calendar.enabled"
        | "notes.enabled"
        | "tasks.enabled"
        | "time.enabled"
        | "work.screenshots"
        | "ui.contrast"
        | "search.history"
        | "tabs.switch-to-open"
        | "tabs.mouse-gestures"
        | "tabs.automatic-pip"
        | "time.track"
        | "performance.sleep"
        | "updates.auto-check"
        | "privacy.smartscreen"
        | "privacy.strip-tracking"
        | "mail.notifications"
        | "assist.keep_attachments"
        | "assist.auto_compact"
        | "assist.sandbox_python"
        | "assist.auto_send_email"
        | "calendar.reminders"
        | "calendar.quick_create"
        | "notifications.enabled"
        | "focus.notifications"
        | "work.notifications"
        | "blocker.list.annoyances"
        | "blocker.list.cookies"
        | "blocker.list.social"
        | "blocker.list.malware"
        | "blocker.list.adguard_extra"
        | "blocker.list.ublock_extra"
        | "focus.breaks" => {
            matches!(value, "true" | "false")
        }
        // Fork: the mail accounts that send without a card, one account id per
        // line: at most twenty, each 1 to 64 characters with no control
        // characters, none repeated. Empty means none.
        "assist.auto_send_accounts" => {
            value.is_empty() || {
                let ids: Vec<&str> = value.split('\n').collect();
                ids.len() <= MAX_AUTO_SEND_ACCOUNTS
                    && ids.iter().enumerate().all(|(index, id)| {
                        (1..=64).contains(&id.chars().count())
                            && !id.chars().any(char::is_control)
                            && !ids[..index].contains(id)
                    })
            }
        }
        "calendar.default_reminder" => matches!(value, "none" | "5" | "10" | "15" | "30"),
        // The span of Calendar's N-day view (T-720).
        "calendar.custom_days" => value
            .parse::<u8>()
            .is_ok_and(|days| (2..=14).contains(&days) && value == days.to_string()),
        "calendar.invitation_decline" => matches!(value, "keep" | "remove"),
        "calendar.invitation_cancel" => matches!(value, "mark" | "remove"),
        "calendar.teams_join_target" => matches!(value, "essential" | "new_tab" | "desktop_app"),
        "mail.remote_images" => matches!(value, "never" | "ask" | "always"),
        // Seconds Send waits before the message goes out (T-706); 0 is off.
        "mail.undo_send" => matches!(value, "0" | "5" | "10" | "20" | "30"),
        "assist.permission_mode" => matches!(value, "always_ask" | "always_allow"),
        // Ask Zephium's own text size (T-805): the app's size, or one of its steps.
        "assist.font-size" => value == "app" || INTERFACE_SIZES.contains(&value),
        // Digits only, no leading zero, 5 to 7 characters (so full-width digits
        // and signs fail), inside the allowed compaction range.
        "assist.auto_compact_tokens" => {
            (5..=7).contains(&value.len())
                && value.bytes().all(|byte| byte.is_ascii_digit())
                && !value.starts_with('0')
                && value.parse::<u32>().is_ok_and(|tokens| {
                    (ASSIST_COMPACT_TOKENS_MIN..=ASSIST_COMPACT_TOKENS_MAX).contains(&tokens)
                })
        }
        "permissions.default.camera"
        | "permissions.default.microphone"
        | "permissions.default.geolocation"
        | "permissions.default.notifications"
        | "permissions.default.clipboard_read"
        | "permissions.default.midi"
        | "permissions.default.sensors"
        | "permissions.default.local_fonts"
        | "permissions.default.automatic_downloads"
        | "permissions.default.popups"
        | "permissions.default.downloads"
        | "permissions.default.app_links" => matches!(value, "allow" | "ask" | "never"),
        // A mail account id (1 to 40 of `[A-Za-z0-9-]`) or empty for the first.
        "mail.default_account" => {
            value.len() <= 40
                && value
                    .bytes()
                    .all(|byte| byte.is_ascii_alphanumeric() || byte == b'-')
        }
        // The person's own meeting room (T-729): empty, or an https address.
        "calendar.meeting_url" => value.is_empty() || meeting_room(value).is_some(),
        // Fork (T-956): per-profile clear-on-quit JSON rules, empty when off.
        "privacy.clear-on-quit" => crate::clear_on_quit::clear_on_quit_allowed(value),
        // An IANA zone id (shape only; the calendar resolves it and falls back
        // to the machine's zone when it is unknown) or empty for the machine's.
        "calendar.time_zone" | "calendar.secondary_time_zone" => {
            value.len() <= 64
                && value.bytes().all(|byte| {
                    byte.is_ascii_alphanumeric() || matches!(byte, b'/' | b'_' | b'-' | b'+')
                })
        }
        // Fork (T-839): named custom colours, one '#rrggbb Name' per line.
        "ui.custom-colours" => crate::colours::custom_colours(value).is_some(),
        // Fork (T-936): small UI choices remembered across restarts, a bounded JSON object.
        "ui.remembered" => crate::remembered::remembered_allowed(value),
        "work.note_hues" => note_hues_allowed(value),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ask_zephium_settings_accept_only_their_values() {
        for key in [
            "assist.permission_mode",
            "assist.auto_compact",
            "assist.auto_compact_tokens",
            "assist.sandbox_python",
            "assist.auto_send_email",
            "assist.font-size",
        ] {
            assert!(KEYS.contains(&key), "{key} is not a known key");
        }
        for value in ["app", "12", "13", "18"] {
            assert!(value_allowed("assist.font-size", value), "{value:?}");
        }
        for value in ["App", "11", "19", "013", "15.5", " 15"] {
            assert!(!value_allowed("assist.font-size", value), "{value:?}");
        }
        assert!(value_allowed("assist.permission_mode", "always_ask"));
        assert!(value_allowed("assist.permission_mode", "always_allow"));
        for key in [
            "assist.auto_compact",
            "assist.sandbox_python",
            "assist.auto_send_email",
        ] {
            assert!(value_allowed(key, "true"), "{key} refuses true");
            assert!(value_allowed(key, "false"), "{key} refuses false");
        }
        for value in ["50000", "500000", "2000000"] {
            assert!(
                value_allowed("assist.auto_compact_tokens", value),
                "{value}"
            );
        }
        let refused = [
            "ASK",
            "",
            "always",
            "yes",
            "1",
            "49999",
            "2000001",
            "0500000",
            "500000.0",
            "-5",
            " 500000",
            "1e6",
            "4294967296",
            "５００００００",
        ];
        for value in refused {
            assert!(!value_allowed("assist.permission_mode", value), "{value:?}");
            assert!(!value_allowed("assist.auto_compact", value), "{value:?}");
            assert!(!value_allowed("assist.sandbox_python", value), "{value:?}");
            assert!(!value_allowed("assist.auto_send_email", value), "{value:?}");
            assert!(!value_allowed("assist.font-size", value), "{value:?}");
            assert!(
                !value_allowed("assist.auto_compact_tokens", value),
                "{value:?}"
            );
        }
        assert_eq!(assist_compact_tokens(None), ASSIST_COMPACT_TOKENS_DEFAULT);
        assert_eq!(
            assist_compact_tokens(Some("49999")),
            ASSIST_COMPACT_TOKENS_DEFAULT
        );
        assert_eq!(assist_compact_tokens(Some("1500000")), 1_500_000);
        assert!(!assist_always_allow(None));
        assert!(!assist_always_allow(Some("ALWAYS_ALLOW")));
        assert!(!assist_always_allow(Some("always_ask")));
        assert!(assist_always_allow(Some("always_allow")));
    }

    #[test]
    fn newtab_customization_accepts_only_local_images_and_closed_choices() {
        for key in [
            "ui.newtab-dim",
            "ui.newtab-wordmark",
            "ui.newtab-trackers",
            "ui.newtab-banners",
            "ui.newtab-focus",
        ] {
            assert!(KEYS.contains(&key));
            assert!(value_allowed(key, "true"));
            assert!(value_allowed(key, "false"));
            assert!(!value_allowed(key, "1"));
        }
        for value in ["sky", "image"] {
            assert!(value_allowed("ui.newtab-background", value));
        }
        assert!(!value_allowed("ui.newtab-background", "gradient"));
        assert!(KEYS.contains(&"ui.newtab-background"));
        assert!(KEYS.contains(&"ui.newtab-image"));
        assert!(value_allowed("ui.newtab-image", ""));
        assert!(value_allowed("ui.newtab-image", &"ab01".repeat(16)));
        for value in [
            "https://example.com/image.jpg",
            "../image",
            "/tmp/image",
            "zephium-media://localhost/image",
            &"A".repeat(64),
            &"g".repeat(64),
            &"a".repeat(63),
            &"a".repeat(65),
        ] {
            assert!(!value_allowed("ui.newtab-image", value));
        }
    }

    #[test]
    fn cookie_banner_choice_sets_the_cookie_list_switch() {
        assert!(KEYS.contains(&"blocker.cookie_banners"));
        assert!(KEYS.contains(&"blocker.list.cookies"));
        for value in ["refuse", "hide", "off"] {
            assert!(value_allowed("blocker.cookie_banners", value), "{value:?}");
        }
        for value in ["", "Refuse", "on", "true", " off", "off "] {
            assert!(!value_allowed("blocker.cookie_banners", value), "{value:?}");
        }
        assert_eq!(cookie_list_switch(Some("refuse")), "true");
        assert_eq!(cookie_list_switch(Some("hide")), "true");
        assert_eq!(cookie_list_switch(Some("off")), "false");
        // A wrong value and a missing one both mean refuse, so the list is on.
        for value in [Some("Off"), Some("on"), Some(""), None] {
            assert_eq!(cookie_list_switch(value), "true", "{value:?}");
        }
    }

    #[test]
    fn smartscreen_defaults_on_and_accepts_only_explicit_boolean_choices() {
        assert!(KEYS.contains(&"privacy.smartscreen"));
        for value in [None, Some("true"), Some("off"), Some("")] {
            assert!(smartscreen_required(value));
        }
        assert!(!smartscreen_required(Some("false")));
        assert!(value_allowed("privacy.smartscreen", "true"));
        assert!(value_allowed("privacy.smartscreen", "false"));
        assert!(!value_allowed("privacy.smartscreen", "off"));
    }

    #[test]
    fn performance_preferences_validate_modes_timing_and_normalized_exceptions() {
        for minutes in ["5", "15", "30", "60"] {
            assert!(value_allowed("performance.after", minutes));
        }
        for value in ["0", "1", "05", "15 minutes", "120"] {
            assert!(!value_allowed("performance.after", value));
        }
        for mode in ["balanced", "save-memory", "keep-ready"] {
            assert!(value_allowed("performance.memory", mode));
        }
        assert!(!value_allowed("performance.memory", "unlimited"));
        assert!(value_allowed("performance.sleep", "false"));
        assert!(value_allowed(
            "performance.exceptions",
            "example.com\nmail.example.org"
        ));
        assert!(value_allowed("performance.exceptions", ""));
        for value in [
            "https://example.com",
            "Example.com",
            "example.com\nexample.com",
            "example.com\n",
        ] {
            assert!(!value_allowed("performance.exceptions", value));
        }
        let oversized = (0..=crate::time::MAX_BLOCKED_SITES)
            .map(|n| format!("site{n}.example"))
            .collect::<Vec<_>>()
            .join("\n");
        assert!(!value_allowed("performance.exceptions", &oversized));
    }
    #[test]
    fn note_hues_hold_only_the_six_colours_within_bounds() {
        assert!(KEYS.contains(&"work.note_hues"));
        for value in ["", "{}", r#"{"a":"lemon","b":"sky","c":"mint"}"#] {
            assert!(value_allowed("work.note_hues", value), "{value:?}");
        }
        let long = format!("{{\"{}\":\"rose\"}}", "a".repeat(65));
        for value in [
            "{",
            "[]",
            r#"{"a":"red"}"#,
            r#"{"a":1}"#,
            r#"{"":"sky"}"#,
            r#"{"a b":"sky"}"#,
            long.as_str(),
        ] {
            assert!(!value_allowed("work.note_hues", value), "{value:?}");
        }
        let entries = |count: usize| {
            let body: Vec<String> = (0..count).map(|i| format!("\"n{i}\":\"peach\"")).collect();
            format!("{{{}}}", body.join(","))
        };
        assert!(value_allowed("work.note_hues", &entries(MAX_NOTE_HUES)));
        assert!(!value_allowed(
            "work.note_hues",
            &entries(MAX_NOTE_HUES + 1)
        ));
        let padded = format!("{{{}}}", " ".repeat(MAX_NOTE_HUES_BYTES));
        assert!(!value_allowed("work.note_hues", &padded));
    }
    #[test]
    fn essentials_keep_alive_holds_at_most_four_normalized_sites() {
        assert!(KEYS.contains(&"essentials.keep_alive"));
        assert!(value_allowed("essentials.keep_alive", ""));
        assert!(value_allowed(
            "essentials.keep_alive",
            "teams.microsoft.com\nweb.whatsapp.com\napp.slack.com\ndiscord.com"
        ));
        for value in [
            "teams.microsoft.com\n",
            "teams.microsoft.com\nteams.microsoft.com",
            "https://teams.microsoft.com",
            "www.teams.microsoft.com",
            "Teams.Microsoft.com",
            "localhost",
            "a.example\nb.example\nc.example\nd.example\ne.example",
        ] {
            assert!(!value_allowed("essentials.keep_alive", value), "{value:?}");
        }
        assert_eq!(
            keep_alive_sites("teams.microsoft.com\nweb.whatsapp.com"),
            ["teams.microsoft.com", "web.whatsapp.com"]
        );
        assert!(keep_alive_sites("teams.microsoft.com\nteams.microsoft.com").is_empty());
        assert!(keep_alive_sites("").is_empty());
    }
    #[test]
    fn auto_send_accounts_are_one_bounded_id_per_line() {
        let key = "assist.auto_send_accounts";
        assert!(KEYS.contains(&key));
        assert!(value_allowed(key, ""));
        assert!(auto_send_accounts("").is_empty());
        assert!(value_allowed(key, "acc-1\nacc-2"));
        assert_eq!(auto_send_accounts("acc-1\nacc-2"), ["acc-1", "acc-2"]);
        let many = (0..21).map(|n| format!("acc-{n}")).collect::<Vec<_>>();
        assert!(value_allowed(key, &many[..20].join("\n")));
        assert_eq!(auto_send_accounts(&many[..20].join("\n")).len(), 20);
        assert!(!value_allowed(key, &many.join("\n")));
        assert!(auto_send_accounts(&many.join("\n")).is_empty());
        for value in [
            "acc-1\n",
            "acc-1\n\nacc-2",
            "acc-1\nacc-1",
            "acc\t1",
            "acc\u{7}1",
            "acc-1\r\nacc-2",
            "\n",
            &"x".repeat(65),
        ] {
            assert!(!value_allowed(key, value), "{value:?}");
            assert!(auto_send_accounts(value).is_empty(), "{value:?}");
        }
        assert!(value_allowed(key, &"x".repeat(64)));
        assert!(value_allowed(key, "ünïcode-acc"));
    }
    #[test]
    fn focus_settings_hold_normalized_sites_and_bounded_numbers() {
        assert!(value_allowed("focus.blocked", ""));
        assert!(value_allowed("focus.blocked", "x.com\nyoutube.com"));
        for value in [
            "x.com\n",
            "x.com\nx.com",
            "https://x.com",
            "www.x.com",
            "X.com",
            "x",
        ] {
            assert!(!value_allowed("focus.blocked", value), "{value:?}");
        }
        assert!(value_allowed("focus.minutes", "25"));
        assert!(value_allowed("focus.minutes", "180"));
        for value in ["4", "181", "025", "25.0", ""] {
            assert!(!value_allowed("focus.minutes", value), "{value:?}");
        }
        assert!(value_allowed("time.retention", "365"));
        assert!(!value_allowed("time.retention", "7"));
        assert!(value_allowed("time.track", "false"));
    }

    #[test]
    fn the_default_zoom_is_one_of_the_offered_levels() {
        assert!(KEYS.contains(&"zoom.default"));
        for percent in crate::zoom::DEFAULTS {
            assert!(value_allowed("zoom.default", &percent.to_string()));
        }
        for value in [
            "", "0", "30", "100%", "1.25", "0100", "125 ", "250", "300", "49",
        ] {
            assert!(!value_allowed("zoom.default", value), "{value:?}");
        }
    }

    #[test]
    fn update_preferences_hold_a_switch_and_bounded_versions() {
        assert!(value_allowed("updates.auto-check", "false"));
        assert!(!value_allowed("updates.auto-check", "off"));
        for key in ["notice.seen-version", "notice.security-dismissed"] {
            assert!(KEYS.contains(&key));
            assert!(value_allowed(key, "1.0.0"));
            assert!(value_allowed(key, "1.0.0-beta.1+build.7"));
            assert!(value_allowed(key, &"9".repeat(64)));
            for value in ["", " 1.0.0", "1.0.0\n", "v1/0", "1.0.0_rc", "é"] {
                assert!(!value_allowed(key, value), "{value:?}");
            }
            assert!(!value_allowed(key, &"9".repeat(65)));
        }
    }

    #[test]
    fn mail_and_calendar_choices_are_closed_and_bounded() {
        for key in [
            "mail.remote_images",
            "mail.default_account",
            "calendar.time_zone",
            "calendar.teams_join_target",
        ] {
            assert!(KEYS.contains(&key), "{key}");
        }
        for value in ["essential", "new_tab", "desktop_app"] {
            assert!(value_allowed("calendar.teams_join_target", value));
        }
        for value in [
            "",
            "Essential",
            "new tab",
            "newtab",
            "app",
            "essential
",
        ] {
            assert!(
                !value_allowed("calendar.teams_join_target", value),
                "{value:?}"
            );
        }
        for value in ["never", "ask", "always"] {
            assert!(value_allowed("mail.remote_images", value));
        }
        for value in ["", "Always", "yes", "true", " ask"] {
            assert!(!value_allowed("mail.remote_images", value), "{value:?}");
        }
        assert!(KEYS.contains(&"mail.undo_send"));
        for value in ["0", "5", "10", "20", "30"] {
            assert!(value_allowed("mail.undo_send", value));
        }
        for value in ["", "1", "60", "-5", "5 ", "five"] {
            assert!(!value_allowed("mail.undo_send", value), "{value:?}");
        }
        assert!(value_allowed("mail.default_account", ""));
        assert!(value_allowed("mail.default_account", "acc-1"));
        for value in ["a b", "a\nb", "a/b", "é", &"a".repeat(41)] {
            assert!(!value_allowed("mail.default_account", value), "{value:?}");
        }
        assert!(value_allowed("calendar.custom_days", "2"));
        assert!(value_allowed("calendar.custom_days", "14"));
        for value in ["1", "15", "04", "+4", "", "four"] {
            assert!(!value_allowed("calendar.custom_days", value), "{value:?}");
        }
        assert!(value_allowed("calendar.meeting_url", ""));
        assert!(value_allowed(
            "calendar.meeting_url",
            "https://zoom.us/j/1234567890?pwd=abc"
        ));
        for refused in [
            "http://zoom.us/j/1",
            "zoom.us/j/1",
            "https://user:pw@zoom.us/j/1",
            "https:// zoom.us",
            "javascript:alert(1)",
            "https://",
        ] {
            assert!(
                !value_allowed("calendar.meeting_url", refused),
                "{refused:?}"
            );
        }
        assert!(!value_allowed(
            "calendar.meeting_url",
            &format!("https://a.example/{}", "x".repeat(2_000))
        ));
        assert!(value_allowed("calendar.secondary_time_zone", ""));
        assert!(value_allowed(
            "calendar.secondary_time_zone",
            "America/Argentina/Buenos_Aires"
        ));
        assert!(!value_allowed(
            "calendar.secondary_time_zone",
            "Europe/Berlin;x"
        ));
        assert!(value_allowed("calendar.time_zone", ""));
        assert!(value_allowed("calendar.time_zone", "Europe/Berlin"));
        assert!(value_allowed("calendar.time_zone", "Etc/GMT+5"));
        for value in ["Europe Berlin", "a\nb", "..\\x", "é", &"A".repeat(65)] {
            assert!(!value_allowed("calendar.time_zone", value), "{value:?}");
        }
    }

    #[test]
    fn time_format_and_week_start_are_closed() {
        for key in ["ui.time-format", "ui.week-start"] {
            assert!(KEYS.contains(&key), "{key}");
        }
        for value in ["system", "12h", "24h"] {
            assert!(value_allowed("ui.time-format", value), "{value:?}");
        }
        let long = "a".repeat(256);
        for value in ["", "13h", "24H", "System", " 12h", long.as_str()] {
            assert!(!value_allowed("ui.time-format", value), "{value:?}");
        }
        for value in ["system", "sunday", "monday", "saturday"] {
            assert!(value_allowed("ui.week-start", value), "{value:?}");
        }
        for value in ["", "Monday", "tuesday", "friday", "0", "1", long.as_str()] {
            assert!(!value_allowed("ui.week-start", value), "{value:?}");
        }
        assert!(KEYS.contains(&"ui.date-format"));
        for value in ["system", "dmy", "mdy", "ymd"] {
            assert!(value_allowed("ui.date-format", value), "{value:?}");
        }
        for value in ["", "DMY", "dd.mm.yyyy", "ydm", " dmy", long.as_str()] {
            assert!(!value_allowed("ui.date-format", value), "{value:?}");
        }
    }

    #[test]
    fn calendar_working_hours_are_closed_and_bounded() {
        for key in [
            "calendar.work_days",
            "calendar.work_start",
            "calendar.work_end",
        ] {
            assert!(KEYS.contains(&key), "{key}");
        }
        for value in ["1,2,3,4,5", "1", "7", "6,7", "1,2,3,4,5,6,7"] {
            assert!(value_allowed("calendar.work_days", value), "{value:?}");
        }
        let long = "1,".repeat(100);
        for value in ["", "8", "0", "1,1", "1, 2", "1,,2", "abc", long.as_str()] {
            assert!(!value_allowed("calendar.work_days", value), "{value:?}");
        }
        for key in ["calendar.work_start", "calendar.work_end"] {
            for value in ["00:00", "09:00", "17:00", "23:59"] {
                assert!(value_allowed(key, value), "{key}={value:?}");
            }
            for value in [
                "",
                "25:00",
                "24:00",
                "12:60",
                "9:5",
                "9:00",
                "09:5",
                "abc",
                long.as_str(),
            ] {
                assert!(!value_allowed(key, value), "{key}={value:?}");
            }
        }
    }

    #[test]
    fn settings_are_closed_and_values_are_bounded() {
        assert!(value_allowed("sidebar.mode", "compact"));
        assert!(KEYS.contains(&"sidebar.width"));
        for width in ["180", "240", "360", "460"] {
            assert!(value_allowed("sidebar.width", width));
        }
        for width in [
            "", "56", "179", "461", "NaN", "Infinity", "240.5", "0240", " 240", "+240",
        ] {
            assert!(!value_allowed("sidebar.width", width), "{width:?}");
        }
        assert!(value_allowed("ui.accent", "sage"));
        assert!(value_allowed("ui.accent", "orchid"));
        assert!(!value_allowed("ui.accent", "purple"));
        assert!(value_allowed("ui.material", "vibrancy"));
        assert!(value_allowed("ui.material", "mica"));
        assert!(value_allowed("ui.material", "mica_alt"));
        for value in ["MicaAlt", "mica-alt", " mica_alt", "mica_alt "] {
            assert!(!value_allowed("ui.material", value));
        }
        assert!(!value_allowed("ui.material", "sky"));
        assert!(value_allowed("ui.newtab-clock-format", "24h"));
        assert!(value_allowed("ui.newtab-tasks", "false"));
        assert!(value_allowed("ui.language", "en"));
        assert!(value_allowed("tabs.after-close", "recent"));
        assert!(value_allowed("tabs.startup", "new-tab"));
        assert!(value_allowed("tabs.startup", "pages"));
        assert!(!value_allowed("tabs.startup", "pagez"));
        assert!(value_allowed("ui.text-size", "large"));
        assert!(value_allowed("ui.tab-layout", "horizontal"));
        assert!(value_allowed("onboarding", "done"));
        for key in [
            "ai.enabled",
            "work.enabled",
            "work.screenshots",
            "tabs.mouse-gestures",
        ] {
            assert!(KEYS.contains(&key));
            assert!(value_allowed(key, "true"));
            assert!(value_allowed(key, "false"));
            for value in ["", "0", "1", "TRUE", " false", "false "] {
                assert!(!value_allowed(key, value));
            }
        }
        for (key, value) in [
            ("ui.custom-css", "body{}"),
            ("ui.accent", "url(evil)"),
            ("ui.newtab-style", "clock"),
            ("ui.newtab-clock-format", "12-hour"),
            ("ui.newtab-greeting", "yes"),
            ("ui.newtab-logo", "true"),
            ("appearance", "sepia"),
            ("ui.language", "klingon"),
            ("ui.density", "tight"),
            ("tabs.new-position", "start"),
            ("tabs.switch-to-open", "maybe"),
            ("ui.tab-layout", "diagonal"),
            ("onboarding", "skipped"),
        ] {
            assert!(!value_allowed(key, value));
        }
    }

    #[test]
    fn favourite_models_are_one_bounded_id_per_line() {
        let key = "work.favourite-models";
        assert!(KEYS.contains(&key));
        for value in ["", "anthropic/claude-opus-5-5", "a/b\nc/d:e.f"] {
            assert!(value_allowed(key, value), "{value:?}");
        }
        let many = (0..65).map(|n| format!("m/{n}")).collect::<Vec<_>>();
        for value in [
            "a\n",
            "a\n\nb",
            "a b",
            "a\na",
            "é",
            &"x".repeat(161),
            &many.join("\n"),
        ] {
            assert!(!value_allowed(key, value), "{value:?}");
        }
        assert!(value_allowed(key, &many[..64].join("\n")));
    }

    #[test]
    fn customization_preferences_are_closed_and_bounded() {
        for key in [
            "ui.theme",
            "ui.theme-custom",
            "ui.window-tint",
            "ui.font",
            "ui.font-size",
            "ui.code-font",
            "ui.theme-contrast",
        ] {
            assert!(KEYS.contains(&key));
        }
        assert!(value_allowed("ui.theme", "nord"));
        assert!(value_allowed("ui.theme", "custom"));
        assert!(!value_allowed("ui.theme", "monokai"));
        assert!(value_allowed("ui.theme-custom", ""));
        assert!(value_allowed(
            "ui.theme-custom",
            r##"{"light":{"bg":"#ffffff","fg":"#000000","accent":"#3366ff"},"dark":{"bg":"#000000","fg":"#ffffff","accent":"#88aaff"}}"##
        ));
        assert!(!value_allowed("ui.theme-custom", "{}"));
        assert!(value_allowed("ui.theme-contrast", "72"));
        assert!(!value_allowed("ui.theme-contrast", "101"));
        for tint in ["0", "35", "100"] {
            assert!(value_allowed("ui.window-tint", tint));
        }
        for tint in ["", "-1", "101", "050", "5.5", " 5"] {
            assert!(!value_allowed("ui.window-tint", tint), "{tint:?}");
        }
        // Retired ids still load; the migration rewrites them once.
        for font in ["rounded", "serif", "mono"] {
            assert!(value_allowed("ui.font", font));
        }
        for font in INTERFACE_FONTS {
            assert!(value_allowed("ui.font", font));
        }
        assert_eq!(INTERFACE_FONTS.len(), 9);
        for font in ["comic-sans", "", "Inter", "inter ", "nunito,serif"] {
            assert!(!value_allowed("ui.font", font), "{font:?}");
        }
        for size in ["12", "13", "14", "15", "16", "17", "18"] {
            assert!(value_allowed("ui.font-size", size));
        }
        for size in ["", "11", "19", "013", "15.5", " 15", "0", "-14"] {
            assert!(!value_allowed("ui.font-size", size), "{size:?}");
        }
        assert!(value_allowed("ui.code-font", "jetbrains-mono"));
        assert!(!value_allowed("ui.code-font", "\"Fira Code\", serif"));
    }

    #[test]
    fn tab_options_are_closed_choices() {
        for key in [
            "tabs.archive",
            "tabs.external-position",
            "tabs.close-button",
        ] {
            assert!(KEYS.contains(&key));
        }
        for value in ["never", "12h", "1d", "3d", "7d", "30d"] {
            assert!(value_allowed("tabs.archive", value));
        }
        for value in ["", "0", "2d", "90d", "12 hours", "Never"] {
            assert!(!value_allowed("tabs.archive", value), "{value:?}");
        }
        for value in ["new-tab", "end", "after-current", "mini"] {
            assert!(value_allowed("tabs.external-position", value));
        }
        assert!(!value_allowed("tabs.external-position", "window"));
        assert!(value_allowed("tabs.close-button", "always"));
        assert!(!value_allowed("tabs.close-button", "never"));
    }

    fn stored(pairs: &'static [(&'static str, &'static str)]) -> impl Fn(&str) -> Option<String> {
        move |key: &str| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
        }
    }

    fn carried(pairs: &'static [(&'static str, &'static str)]) -> Vec<(&'static str, String)> {
        let writes = migrations(stored(pairs));
        for (key, value) in &writes {
            assert!(
                KEYS.contains(key) && value_allowed(key, value),
                "{key}={value}"
            );
        }
        writes
    }

    #[test]
    fn saved_shortcuts_migrate_without_retired_entries_once() {
        let mut entries = crate::search::ShortcutRegistry::default()
            .entries()
            .to_vec();
        entries[0].enabled = false;
        let expected = serde_json::to_string(&entries).unwrap();
        let mut retired = entries[0].clone();
        retired.id = "npm".into();
        entries.push(retired);
        let raw = serde_json::to_string(&entries).unwrap();
        let writes = migrations(|key| (key == "search.shortcuts").then(|| raw.clone()));
        assert_eq!(writes, vec![("search.shortcuts", expected.clone())]);
        for value in [expected.as_str(), "", "not json", "null"] {
            assert!(migrations(|key| (key == "search.shortcuts").then(|| value.into())).is_empty());
        }
    }

    #[test]
    fn near_limit_shortcut_migration_remains_readable() {
        use crate::search::{ShortcutRegistry, MAX_SHORTCUT_SETTINGS_BYTES};
        let mut entries: Vec<_> = (0..8)
            .map(|index| {
                serde_json::json!({
                    "id": format!("custom:near-limit-{index}"),
                    "name": "Near limit",
                    "keywords": [format!("near{index}")],
                    "search_url": format!("https://example.com/{}?q={{query}}", "s".repeat(2018)),
                    "home_url": format!("https://example.com/{}", "h".repeat(2028)),
                    "domain": "example.com",
                    "enabled": false
                })
            })
            .collect();
        let excess =
            serde_json::to_string(&entries).unwrap().len() - (MAX_SHORTCUT_SETTINGS_BYTES - 1);
        let home = entries.last_mut().unwrap()["home_url"]
            .as_str()
            .unwrap()
            .to_owned();
        entries.last_mut().unwrap()["home_url"] = home[..home.len() - excess].into();
        let raw = serde_json::to_string(&entries).unwrap();
        assert_eq!(raw.len(), MAX_SHORTCUT_SETTINGS_BYTES - 1);
        let registry = ShortcutRegistry::from_setting(&raw).unwrap();
        let writes = migrations(|key| (key == "search.shortcuts").then(|| raw.clone()));
        let saved = writes.first().map_or(raw.as_str(), |(_, value)| value);
        assert!(saved.len() <= MAX_SHORTCUT_SETTINGS_BYTES);
        assert_eq!(
            ShortcutRegistry::from_setting(saved).unwrap().entries(),
            registry.entries()
        );
    }

    #[test]
    fn the_retired_text_size_carries_into_the_interface_size_once() {
        let w = |pairs: &[(&'static str, &str)]| -> Vec<(&'static str, String)> {
            pairs.iter().map(|(k, v)| (*k, (*v).to_owned())).collect()
        };
        assert_eq!(
            carried(&[("ui.text-size", "large")]),
            w(&[("ui.font-size", "15"), ("ui.text-size", "default")])
        );
        assert_eq!(
            carried(&[("ui.text-size", "large"), ("ui.font-size", "13")]),
            w(&[("ui.text-size", "default")])
        );
        assert_eq!(
            carried(&[("ui.text-size", "small")]),
            w(&[("ui.text-size", "default")])
        );
        assert!(carried(&[("ui.text-size", "default")]).is_empty());
        assert!(carried(&[]).is_empty());
    }

    #[test]
    fn a_retired_interface_font_becomes_its_bundled_face_once() {
        assert_eq!(
            carried(&[("ui.font", "rounded")]),
            vec![("ui.font", "nunito".to_owned())]
        );
        assert_eq!(
            carried(&[("ui.font", "serif")]),
            vec![("ui.font", "source-serif".to_owned())]
        );
        assert_eq!(
            carried(&[("ui.font", "mono")]),
            vec![("ui.font", "jetbrains-mono".to_owned())]
        );
        assert!(carried(&[("ui.font", "inter")]).is_empty());
        assert!(carried(&[("ui.font", "system")]).is_empty());
        // The migrated value is final: a second run finds nothing to do.
        assert!(carried(&[("ui.font", "nunito")]).is_empty());
    }

    #[test]
    fn newtab_clock_format_migrates_to_shared_time_format_once() {
        assert_eq!(
            carried(&[("ui.newtab-clock-format", "system")]),
            vec![("ui.time-format", "system".to_owned())]
        );
        assert_eq!(
            carried(&[("ui.newtab-clock-format", "12h")]),
            vec![("ui.time-format", "12h".to_owned())]
        );
        assert_eq!(
            carried(&[("ui.newtab-clock-format", "24h")]),
            vec![("ui.time-format", "24h".to_owned())]
        );
        // Once ui.time-format is stored, migration does not run again.
        assert!(
            carried(&[("ui.newtab-clock-format", "24h"), ("ui.time-format", "12h")]).is_empty()
        );
        assert!(
            carried(&[("ui.newtab-clock-format", "24h"), ("ui.time-format", "24h")]).is_empty()
        );
        // Invalid legacy values are refused.
        assert!(carried(&[("ui.newtab-clock-format", "13h")]).is_empty());
        assert!(carried(&[("ui.newtab-clock-format", "")]).is_empty());
    }

    #[test]
    fn a_retired_quick_accent_becomes_the_theme_accent_once() {
        let writes = carried(&[("ui.accent", "sky")]);
        assert_eq!(writes[0], ("ui.theme", "custom".to_owned()));
        let theme = crate::theme::parse_custom(&writes[1].1).expect("a valid custom theme");
        assert_eq!(theme.light.accent, [0x3b, 0x82, 0xe6]);
        assert_eq!(theme.dark.accent, [0x7f, 0xb3, 0xf5]);
        assert_eq!(theme.from.as_deref(), Some("zephium"));
        assert_eq!(writes[2], ("ui.accent", "graphite".to_owned()));

        let writes = carried(&[
            ("ui.accent", "rose"),
            ("ui.theme", "custom"),
            (
                "ui.theme-custom",
                r##"{"light":{"bg":"#ffffff","fg":"#000000","accent":"#111111"},"dark":{"bg":"#000000","fg":"#ffffff","accent":"#222222"}}"##,
            ),
        ]);
        let theme = crate::theme::parse_custom(&writes[1].1).unwrap();
        assert_eq!(theme.light.bg, [0xff, 0xff, 0xff]);
        assert_eq!(theme.dark.accent, [0xee, 0x8f, 0x95]);

        assert!(carried(&[("ui.accent", "graphite")]).is_empty());
        assert!(carried(&[("ui.accent", "graphite"), ("ui.theme", "nord")]).is_empty());
    }

    #[test]
    fn every_feature_switch_defaults_on_and_stands_alone() {
        for feature in ["ai", "work", "notes", "tasks", "time"] {
            let key: &'static str = Box::leak(format!("{feature}.enabled").into_boxed_str());
            assert!(KEYS.contains(&key) && value_allowed(key, "false"));
            assert!(feature_enabled(stored(&[]), feature));
            let off: &'static [(&'static str, &'static str)] =
                Box::leak(Box::new([(key, "false")]));
            assert!(!feature_enabled(stored(off), feature));
            for other in ["ai", "work", "notes", "tasks", "time"]
                .iter()
                .filter(|o| **o != feature)
            {
                assert!(
                    feature_enabled(stored(off), other),
                    "{feature} off turned {other} off"
                );
            }
        }
        assert!(carried(&[("work.enabled", "false"), ("ai.enabled", "false")]).is_empty());
    }

    #[test]
    fn startup_pages_are_a_short_list_of_distinct_web_addresses() {
        assert!(value_allowed("tabs.startup-pages", ""));
        assert!(value_allowed(
            "tabs.startup-pages",
            "example.com\nhttps://docs.example.org/a?b=1"
        ));
        let full: Vec<String> = (0..MAX_STARTUP_PAGES)
            .map(|n| format!("https://example.com/{n}"))
            .collect();
        assert!(value_allowed("tabs.startup-pages", &full.join("\n")));
        let over = [full.as_slice(), &["https://example.com/x".to_owned()]].concat();
        assert!(!value_allowed("tabs.startup-pages", &over.join("\n")));
        for refused in [
            "two words",
            "javascript:alert(1)",
            "file:///etc/passwd",
            "/Users/me/page.html",
            "https://user:pass@example.com",
            "https://example.com\n\nhttps://example.org",
            "https://example.com\n",
            "example.com\nhttps://example.com/",
            "about:blank",
        ] {
            assert!(!value_allowed("tabs.startup-pages", refused), "{refused:?}");
        }
    }

    #[test]
    fn a_stored_startup_list_yields_only_pages_it_can_open() {
        assert_eq!(
            startup_pages("example.com\nnot a page\nhttps://example.com/\nfile:///x"),
            ["https://example.com/"]
        );
        let many = (0..30)
            .map(|n| format!("https://example.com/{n}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(startup_pages(&many).len(), MAX_STARTUP_PAGES);
        assert!(startup_pages("").is_empty());
    }

    #[test]
    fn the_home_page_is_empty_or_a_web_address() {
        assert!(value_allowed("tabs.home", ""));
        assert!(value_allowed("tabs.home", "example.com"));
        assert!(value_allowed("tabs.home", "https://example.com/start"));
        for refused in [
            "two words",
            "javascript:alert(1)",
            "file:///etc/hosts",
            "about:blank",
        ] {
            assert!(!value_allowed("tabs.home", refused), "{refused:?}");
        }
        assert_eq!(
            home_page("example.com").as_deref(),
            Some("https://example.com/")
        );
        assert_eq!(home_page(""), None);
    }

    #[test]
    fn new_tab_destination_is_empty_or_a_web_address_without_search_fallback() {
        for value in [
            "",
            "example.com",
            "https://example.com/start?q=1",
            "http://localhost:8080/",
        ] {
            assert!(value_allowed("tabs.new-page", value), "{value:?}");
        }
        for value in [
            "two words",
            "javascript:alert(1)",
            "file:///etc/hosts",
            "/Users/me/home.html",
            "C:\\dev\\home.html",
            "about:blank",
            "https://user:pass@example.com",
            "https://tauri.localhost/",
        ] {
            assert!(!value_allowed("tabs.new-page", value), "{value:?}");
        }
        assert!(!value_allowed(
            "tabs.new-page",
            &format!("https://example.com/{}", "a".repeat(2048))
        ));
    }

    #[test]
    fn the_proxy_is_the_systems_or_one_validated_address() {
        for mode in ["system", "http", "socks5"] {
            assert!(value_allowed("network.proxy", mode));
        }
        for mode in ["", "manual", "SOCKS5", "https"] {
            assert!(!value_allowed("network.proxy", mode));
        }
        assert!(value_allowed("network.proxy-address", ""));
        assert!(value_allowed(
            "network.proxy-address",
            "Proxy.Example.com:3128"
        ));
        assert!(value_allowed("network.proxy-address", "[::1]:1080"));
        for refused in [
            "proxy.example.com",
            "http://proxy.example.com:80",
            "user@proxy.example.com:80",
            "proxy.example.com:80 --disable-web-security",
        ] {
            assert!(
                !value_allowed("network.proxy-address", refused),
                "{refused:?}"
            );
        }
    }
}
