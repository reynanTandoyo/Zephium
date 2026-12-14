use super::*;

use zephium_core::media::MediaSnapshot;
use zephium_ipc::{MediaPlayerAction, MediaPlayerView};

fn ready() -> (Shell, Arc<FakeEngine>, Screen, ItemId) {
    let (mut shell, engine, screen) = setup();
    shell.handle(Command::Bootstrap);
    let item = active_id(&screen);
    navigate_and_commit(&mut shell, item, "https://www.music.example/");
    (shell, engine, screen, item)
}

/// A second tab in front, leaving `item` playing behind it.
fn behind(shell: &mut Shell, screen: &Screen) -> ItemId {
    shell.handle(Command::Open);
    let front = active_id(screen);
    navigate_and_commit(shell, front, "https://other.example/");
    front
}

fn media(item: &str, playing: bool) -> MediaSnapshot {
    MediaSnapshot {
        title: String::new(),
        artist: String::new(),
        duration: Some(200.0),
        position: 30.0,
        rate: 1.0,
        playing,
        waiting: false,
        ended: false,
        can_pip: true,
        in_pip: false,
        can_previous: false,
        can_next: false,
        item: item.into(),
        artwork: String::new(),
    }
}

fn report(shell: &mut Shell, id: ItemId, media: Option<MediaSnapshot>) {
    shell.handle(Command::Engine(EngineEvent::MediaChanged {
        id,
        media: media.map(Box::new),
    }));
}

fn player(shell: &Shell) -> Option<MediaPlayerView> {
    shell
        .presentation
        .last_media_player
        .borrow()
        .clone()
        .flatten()
}

fn watches(engine: &FakeEngine, id: ItemId) -> usize {
    let call = format!("media watch {id}");
    engine.calls().iter().filter(|c| **c == call).count()
}

#[test]
fn a_tab_is_watched_when_it_starts_making_sound_and_not_on_every_sound() {
    let (mut shell, engine, _screen, item) = ready();
    assert_eq!(watches(&engine, item), 0);
    shell.handle(Command::Engine(EngineEvent::AudioChanged {
        id: item,
        audible: true,
    }));
    assert_eq!(watches(&engine, item), 1);
    shell.handle(Command::Engine(EngineEvent::AudioChanged {
        id: item,
        audible: false,
    }));
    shell.handle(Command::Engine(EngineEvent::AudioChanged {
        id: item,
        audible: true,
    }));
    assert_eq!(watches(&engine, item), 1);
}

#[test]
fn the_player_shows_a_tab_playing_behind_and_hides_when_it_comes_to_front() {
    let (mut shell, _engine, screen, item) = ready();
    report(&mut shell, item, Some(media("1", true)));
    assert_eq!(player(&shell), None, "the playing tab is in front");
    let front = behind(&mut shell, &screen);
    let shown = player(&shell).expect("a player for the tab behind");
    assert_eq!(shown.tab_id, item.to_string());
    assert_eq!(shown.artist, "music.example");
    assert!(shown.playing && shown.can_pip && shown.can_mute && !shown.muted);
    assert_eq!(shown.duration, Some(200.0));
    shell.handle(Command::Activate(item));
    assert_eq!(player(&shell), None);
    shell.handle(Command::Activate(front));
    assert!(player(&shell).is_some());
}

#[test]
fn the_player_follows_its_page_and_goes_when_the_media_or_the_tab_does() {
    let (mut shell, _engine, screen, item) = ready();
    report(&mut shell, item, Some(media("1", true)));
    behind(&mut shell, &screen);
    report(&mut shell, item, Some(media("1", false)));
    assert!(!player(&shell).unwrap().playing, "paused keeps the player");
    let mut ended = media("1", false);
    ended.ended = true;
    report(&mut shell, item, Some(ended));
    assert_eq!(player(&shell), None);
    report(&mut shell, item, Some(media("1", true)));
    assert!(player(&shell).is_some());
    report(&mut shell, item, None);
    assert_eq!(player(&shell), None);
    report(&mut shell, item, Some(media("1", true)));
    shell.handle(Command::Close(item));
    assert_eq!(player(&shell), None);
}

#[test]
fn closing_the_player_pauses_it_and_it_comes_back_when_played_or_visited() {
    let (mut shell, engine, screen, item) = ready();
    report(&mut shell, item, Some(media("1", true)));
    let front = behind(&mut shell, &screen);
    let closed = shell.operation_media_player(item, MediaPlayerAction::Close);
    assert_eq!(closed.outcome, OperationOutcome::Applied);
    assert_eq!(player(&shell), None);
    assert!(engine.calls().contains(&format!("media {item} Pause")));
    report(&mut shell, item, Some(media("1", false)));
    assert_eq!(player(&shell), None);
    report(&mut shell, item, Some(media("1", true)));
    assert!(player(&shell).is_some(), "playing again brings it back");
    shell.operation_media_player(item, MediaPlayerAction::Close);
    assert_eq!(player(&shell), None);
    report(&mut shell, item, Some(media("1", false)));
    shell.handle(Command::Activate(item));
    assert_eq!(player(&shell), None, "its own tab is in front");
    shell.handle(Command::Activate(front));
    assert!(!player(&shell).expect("visiting brought it back").playing);
}

#[test]
fn closing_a_paused_player_sends_no_pause() {
    let (mut shell, engine, screen, item) = ready();
    report(&mut shell, item, Some(media("1", true)));
    report(&mut shell, item, Some(media("1", false)));
    behind(&mut shell, &screen);
    shell.operation_media_player(item, MediaPlayerAction::Close);
    assert_eq!(player(&shell), None);
    assert!(!engine.calls().contains(&format!("media {item} Pause")));
}

#[test]
fn the_player_acts_only_on_the_tab_it_shows() {
    let (mut shell, engine, screen, item) = ready();
    report(&mut shell, item, Some(media("1", true)));
    let front = behind(&mut shell, &screen);
    let pause = shell.operation_media_player(front, MediaPlayerAction::Pause);
    assert_eq!(pause.outcome, OperationOutcome::Rejected);
    for (action, call) in [
        (MediaPlayerAction::Pause, "Pause"),
        (MediaPlayerAction::Play, "Play"),
        (MediaPlayerAction::Seek { seconds: 12.0 }, "Seek(12.0)"),
        (MediaPlayerAction::PictureInPicture, "PictureInPicture"),
        (MediaPlayerAction::Previous, "Previous"),
        (MediaPlayerAction::Next, "Next"),
    ] {
        let done = shell.operation_media_player(item, action);
        assert_eq!(done.outcome, OperationOutcome::Applied, "{call}");
        assert!(
            engine.calls().contains(&format!("media {item} {call}")),
            "{call}"
        );
    }
    let wild = shell.operation_media_player(item, MediaPlayerAction::Seek { seconds: f64::NAN });
    assert_eq!(wild.outcome, OperationOutcome::Rejected);
    assert!(!engine.calls().iter().any(|call| call.contains("NaN")));
}

#[test]
fn the_player_says_when_the_site_can_skip() {
    let (mut shell, _engine, screen, item) = ready();
    let mut song = media("1", true);
    song.can_next = true;
    report(&mut shell, item, Some(song));
    behind(&mut shell, &screen);
    let shown = player(&shell).expect("the player shows");
    assert!(shown.can_next && !shown.can_previous);
}

#[test]
fn the_player_mutes_its_tab_and_names_what_plays() {
    let (mut shell, engine, screen, item) = ready();
    let mut song = media("1", true);
    song.title = "Song".into();
    song.artist = "Band".into();
    report(&mut shell, item, Some(song));
    behind(&mut shell, &screen);
    let shown = player(&shell).unwrap();
    assert_eq!(
        (shown.title.as_str(), shown.artist.as_str()),
        ("Song", "Band")
    );
    let muted = shell.operation_set_tab_muted(item, true);
    assert_eq!(muted.outcome, OperationOutcome::Applied);
    assert!(engine.calls().contains(&format!("mute {item} true")));
    assert!(player(&shell).unwrap().muted);
}

#[test]
fn a_muted_tab_keeps_its_player_across_a_track_change() {
    // T-771: the tab is muted and stays "audible", so its sound never starts
    // again. The page's gap between two tracks must not lose the player for
    // good: the next track's report brings it back.
    let (mut shell, engine, screen, item) = ready();
    shell.handle(Command::Engine(EngineEvent::AudioChanged {
        id: item,
        audible: true,
    }));
    assert_eq!(watches(&engine, item), 1);
    let mut first = media("1", true);
    first.can_next = true;
    report(&mut shell, item, Some(first));
    behind(&mut shell, &screen);
    let muted = shell.operation_set_tab_muted(item, true);
    assert_eq!(muted.outcome, OperationOutcome::Applied);
    assert!(player(&shell).unwrap().muted);

    // Next: the page has no media for a moment, then plays the next track.
    let next = shell.operation_media_player(item, MediaPlayerAction::Next);
    assert_eq!(next.outcome, OperationOutcome::Applied);
    report(&mut shell, item, None);
    report(&mut shell, item, Some(media("2", true)));
    let shown = player(&shell).expect("the player is back for the next track");
    assert_eq!(shown.tab_id, item.to_string());
    assert!(shown.playing && shown.muted);

    // Twice back, still muted.
    for track in ["1", "0"] {
        let previous = shell.operation_media_player(item, MediaPlayerAction::Previous);
        assert_eq!(previous.outcome, OperationOutcome::Applied);
        report(&mut shell, item, None);
        report(&mut shell, item, Some(media(track, true)));
        assert!(player(&shell).is_some(), "track {track}");
    }
}

#[test]
fn muting_or_unmuting_a_sounding_tab_looks_for_its_media_again() {
    // A watch that ended while the tab kept sounding is started again by the
    // person's mute or unmute; the engine leaves a running watch alone.
    let (mut shell, engine, screen, item) = ready();
    shell.handle(Command::Engine(EngineEvent::AudioChanged {
        id: item,
        audible: true,
    }));
    behind(&mut shell, &screen);
    assert_eq!(watches(&engine, item), 1);
    shell.operation_set_tab_muted(item, true);
    assert_eq!(watches(&engine, item), 2);
    shell.operation_set_tab_muted(item, false);
    assert_eq!(watches(&engine, item), 3);
    // Unchanged mute is no new chance.
    let same = shell.operation_set_tab_muted(item, false);
    assert_eq!(same.outcome, OperationOutcome::NoOp);
    assert_eq!(watches(&engine, item), 3);
}

#[test]
fn muting_a_silent_tab_does_not_watch_its_page() {
    let (mut shell, engine, screen, item) = ready();
    behind(&mut shell, &screen);
    shell.handle(Command::Activate(item));
    let muted = shell.operation_set_tab_muted(item, true);
    assert_eq!(muted.outcome, OperationOutcome::Applied);
    assert_eq!(watches(&engine, item), 0);
}

#[test]
fn a_page_that_went_away_takes_its_player_with_it() {
    let (mut shell, _engine, screen, item) = ready();
    report(&mut shell, item, Some(media("1", true)));
    behind(&mut shell, &screen);
    assert!(player(&shell).is_some());
    shell.handle(Command::Engine(EngineEvent::Crashed { id: item }));
    assert_eq!(player(&shell), None);
    report(&mut shell, item, Some(media("1", true)));
    assert_eq!(player(&shell), None, "a report from a view that is gone");
}

#[test]
fn the_player_follows_its_tab_across_spaces_and_goes_to_it() {
    let (mut shell, _engine, _screen, item) = ready();
    let home = shell.windows.focused().unwrap().space;
    report(&mut shell, item, Some(media("1", true)));
    shell.handle(Command::Space(Box::new(crate::SpaceCommand::Create {
        name: "Work".into(),
        look: Default::default(),
    })));
    assert_ne!(shell.windows.focused().unwrap().space, home);
    assert_eq!(player(&shell).unwrap().tab_id, item.to_string());
    let muted = shell.operation_set_tab_muted(item, true);
    assert_eq!(
        muted.outcome,
        OperationOutcome::Applied,
        "the player mutes it from here"
    );
    let shown = shell.operation_media_player(item, MediaPlayerAction::Show);
    assert_ne!(shown.outcome, OperationOutcome::Rejected);
    let window = shell.windows.focused().unwrap();
    assert_eq!((window.space, window.active), (home, Some(item)));
    assert_eq!(player(&shell), None);
}

#[test]
fn showing_the_player_tab_leaves_mail_and_calendar_but_not_work() {
    for (mode, stays) in [
        (crate::BrowserPage::Work, true),
        (crate::BrowserPage::Mail, false),
        (crate::BrowserPage::Calendar, false),
    ] {
        let (mut shell, _engine, _screen, item) = ready();
        let home = shell.windows.focused().unwrap().space;
        report(&mut shell, item, Some(media("1", true)));
        shell.handle(Command::Space(Box::new(crate::SpaceCommand::Create {
            name: "Other".into(),
            look: Default::default(),
        })));
        shell.handle_operation(Command::ShowBrowserPage(Some(mode)));
        assert_eq!(shell.active_browser_page(), Some(mode));

        let shown = shell.operation_media_player(item, MediaPlayerAction::Show);
        assert_ne!(shown.outcome, OperationOutcome::Rejected, "{mode:?}");
        let window = shell.windows.focused().unwrap();
        assert_eq!(
            (window.space, window.active),
            (home, Some(item)),
            "{mode:?}"
        );
        assert_eq!(shell.active_browser_page() == Some(mode), stays, "{mode:?}");
    }
}

type CoverLog = Arc<Mutex<Vec<crate::MediaCoverRequest>>>;

fn attach_cover_fetcher(shell: &mut Shell) -> CoverLog {
    let log: CoverLog = Arc::new(Mutex::new(Vec::new()));
    let sink = log.clone();
    shell.handle(Command::AttachMediaCoverFetcher(
        crate::MediaCoverFetcherAttachment(Arc::new(move |request| {
            sink.lock().unwrap().push(request);
        })),
    ));
    log
}

fn with_cover(item: &str, playing: bool, artwork: &str) -> MediaSnapshot {
    MediaSnapshot {
        artwork: artwork.into(),
        ..media(item, playing)
    }
}

fn cover_raster(byte: u8) -> Vec<u8> {
    vec![byte; zephium_core::media::MEDIA_COVER_BYTES]
}

#[test]
fn a_cover_is_asked_for_once_per_address_and_shown_as_a_64_square_raster() {
    let (mut shell, _engine, screen, item) = ready();
    let asked = attach_cover_fetcher(&mut shell);
    report(
        &mut shell,
        item,
        Some(with_cover("1", true, "https://i.scdn.co/image/a")),
    );
    behind(&mut shell, &screen);
    assert_eq!(player(&shell).unwrap().cover, None, "the icon stands in");
    report(
        &mut shell,
        item,
        Some(with_cover("1", true, "https://i.scdn.co/image/a")),
    );
    let ticket = {
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 1, "the same address is not asked again");
        assert_eq!(asked[0].address, "https://i.scdn.co/image/a");
        asked[0].ticket
    };
    shell.handle(Command::MediaCoverFetched {
        ticket,
        rgba: Some(cover_raster(7)),
    });
    assert_eq!(player(&shell).unwrap().cover.unwrap().len(), 21848);
    // A new address asks again; the old ticket's late answer is ignored.
    report(
        &mut shell,
        item,
        Some(with_cover("2", true, "https://i.scdn.co/image/b")),
    );
    let next = {
        let asked = asked.lock().unwrap();
        assert_eq!(asked.len(), 2);
        asked[1].ticket
    };
    assert_ne!(next, ticket);
    shell.handle(Command::MediaCoverFetched {
        ticket,
        rgba: Some(cover_raster(9)),
    });
    let held = player(&shell).unwrap().cover.unwrap();
    shell.handle(Command::MediaCoverFetched {
        ticket: next,
        rgba: Some(cover_raster(9)),
    });
    assert_ne!(player(&shell).unwrap().cover.unwrap(), held);
    // No usable image: the site icon stands in again.
    report(
        &mut shell,
        item,
        Some(with_cover("3", true, "https://i.scdn.co/image/c")),
    );
    let last = asked.lock().unwrap()[2].ticket;
    shell.handle(Command::MediaCoverFetched {
        ticket: last,
        rgba: None,
    });
    assert_eq!(player(&shell).unwrap().cover, None);
}

#[test]
fn a_cover_that_failed_is_asked_again_on_a_later_report_a_bounded_number_of_times() {
    let (mut shell, _engine, screen, item) = ready();
    let asked = attach_cover_fetcher(&mut shell);
    let snapshot = with_cover("1", true, "https://i.ytimg.com/vi/a/mqdefault.jpg");
    report(&mut shell, item, Some(snapshot.clone()));
    behind(&mut shell, &screen);
    let first = asked.lock().unwrap()[0].ticket;
    shell.handle(Command::MediaCoverFetched {
        ticket: first,
        rgba: None,
    });
    assert_eq!(player(&shell).unwrap().cover, None);
    // A report right after the failure does not ask again: too soon.
    report(&mut shell, item, Some(snapshot.clone()));
    assert_eq!(asked.lock().unwrap().len(), 1);
    // Later reports, five seconds on, do: twice, then never.
    let mut later = std::time::Instant::now();
    for tries in 2..=3 {
        later += zephium_core::media::COVER_RETRY_AFTER;
        shell.request_media_cover(item, later);
        let ticket = {
            let asked = asked.lock().unwrap();
            assert_eq!(asked.len(), tries, "retry {tries}");
            assert_eq!(asked[tries - 1].address, asked[0].address);
            asked[tries - 1].ticket
        };
        shell.handle(Command::MediaCoverFetched { ticket, rgba: None });
    }
    later += zephium_core::media::COVER_RETRY_AFTER * 10;
    shell.request_media_cover(item, later);
    assert_eq!(asked.lock().unwrap().len(), 3, "no fourth request");
}

#[test]
fn a_retried_cover_that_decodes_replaces_the_site_icon() {
    let (mut shell, _engine, screen, item) = ready();
    let asked = attach_cover_fetcher(&mut shell);
    report(
        &mut shell,
        item,
        Some(with_cover(
            "1",
            true,
            "https://i.ytimg.com/vi/a/mqdefault.jpg",
        )),
    );
    behind(&mut shell, &screen);
    let first = asked.lock().unwrap()[0].ticket;
    shell.handle(Command::MediaCoverFetched {
        ticket: first,
        rgba: None,
    });
    assert_eq!(player(&shell).unwrap().cover, None);
    shell.request_media_cover(
        item,
        std::time::Instant::now() + zephium_core::media::COVER_RETRY_AFTER,
    );
    let second = asked.lock().unwrap()[1].ticket;
    shell.handle(Command::MediaCoverFetched {
        ticket: second,
        rgba: Some(cover_raster(7)),
    });
    assert_eq!(player(&shell).unwrap().cover.unwrap().len(), 21848);
    shell.request_media_cover(
        item,
        std::time::Instant::now() + zephium_core::media::COVER_RETRY_AFTER * 10,
    );
    assert_eq!(
        asked.lock().unwrap().len(),
        2,
        "a shown cover is not asked again"
    );
}

#[test]
fn a_page_without_artwork_asks_for_nothing() {
    let (mut shell, _engine, screen, item) = ready();
    let asked = attach_cover_fetcher(&mut shell);
    report(&mut shell, item, Some(media("1", true)));
    behind(&mut shell, &screen);
    assert!(asked.lock().unwrap().is_empty());
    assert_eq!(player(&shell).unwrap().cover, None);
}

#[test]
fn a_configured_proxy_fetches_no_cover() {
    let store = Arc::new(FakeStore::default());
    store.settings.lock().unwrap().extend([
        ("network.proxy".into(), "socks5".into()),
        ("network.proxy-address".into(), "proxy.example:1080".into()),
    ]);
    let (mut shell, _engine, screen) = setup_with(store);
    shell.handle(Command::Bootstrap);
    let item = active_id(&screen);
    navigate_and_commit(&mut shell, item, "https://www.music.example/");
    let asked = attach_cover_fetcher(&mut shell);
    report(
        &mut shell,
        item,
        Some(with_cover("1", true, "https://i.scdn.co/image/a")),
    );
    behind(&mut shell, &screen);
    assert!(asked.lock().unwrap().is_empty());
    assert_eq!(player(&shell).unwrap().cover, None);
}
