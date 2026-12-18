#![forbid(unsafe_code)]

pub mod accelerator;
/// Fork (T-954): auto-archived idle tabs.
pub mod archive;
/// Whether a tab is making sound, and whether the person muted it.
pub mod audio;
pub mod blocker;
pub mod bookmarks;
pub mod browsing_data;
pub mod certificates;
/// Fork (T-956): per-profile clear-on-quit configuration and validation.
pub mod clear_on_quit;
/// Fork (T-839): the person's own named colours.
pub mod colours;
pub mod commands;
pub mod downloads;
pub mod export;
pub mod extension_data;
pub mod extensions;
pub mod geometry;
pub mod http_auth;
pub mod icon;
pub mod ids;
pub mod injection;
pub mod item;
pub mod items;
pub mod layout;
pub mod macos;
/// What a tab's media is doing, and which tab the sidebar's player follows.
pub mod media;
/// Fork (T-787): the camera and microphone a person chose for a site.
pub mod media_devices;
pub mod navigation;
/// Markdown notes the person owns, described by an index built from the files.
pub mod notes;
/// Fork (T-812): bounded PDF bytes for Zephium's own reader.
pub mod pdf;
pub mod permissions;
pub mod ports;
pub mod profiles;
pub mod proxy;
pub mod runtime_security;
pub mod search;
pub mod session;
pub mod spaces;
pub mod split;
/// Time on the web and focus sessions.
pub mod time;
/// Fork (T-955): strip known tracking query parameters from navigations.
pub mod tracking;
// Fork (T-958): mouse gestures.
pub mod gestures;
pub mod userscripts;
/// Fork (T-987, DEC-106): which page videos get a Save video button.
pub mod video_save;
pub mod webkitgtk;
pub mod webview2;
pub mod windows;
pub mod work;
/// Page zoom levels and their bounds.
pub mod zoom;

/// Allowlisted application appearance preferences.
pub mod preferences;
/// Fork (T-953): reading list (save for later).
pub mod reading_list;
/// Fork (T-989): connected outside AI apps and their activity log.
pub mod mcp_server;
/// Fork (T-936): small UI choices remembered across restarts.
pub mod remembered;
/// Colour themes and the window ground native derives from them.
pub mod theme;

/// Durable user-authored resources shared by Browse and Work.
pub mod resources;
