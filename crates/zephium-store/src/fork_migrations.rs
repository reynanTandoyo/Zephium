//! Fork-owned migration list for Mail and Calendar cache tables.
//!
//! Upstream `META` owns versions 0..=28 (and upstream v29+ in future merges).
//! Keeping the fork's Mail and Calendar tables on a separate `FORK_META` list
//! in their own database file (`fork.sqlite`) prevents version number
//! collisions with upstream while retaining the exact same SQL schemas and
//! validation guarantees.
//!
//! Existing profiles at legacy fork `META` versions 29..=32 are detected by
//! their pinned schema fingerprints and converted once into `fork.sqlite` before
//! `META` is validated.

use std::path::Path;

use rusqlite::OpenFlags;

use crate::hub::filesystem::{
    configure, configure_validation, open_existing_database, open_fork_database,
    regular_file_exists, same_file_identity,
};
use crate::migrations::{self, Migration};

/// Fork-owned migrations for the Mail and Calendar database (`fork.sqlite`).
///
/// Versions 1..=4 correspond to the historical fork `META` versions 29..=32.
pub(crate) static FORK_META: &[Migration] = &[
    Migration {
        version: 1,
        up: |tx| tx.execute_batch(include_str!("mail_schema_v1.sql")),
    },
    Migration {
        version: 2,
        up: |tx| tx.execute_batch(include_str!("calendar_schema_v1.sql")),
    },
    Migration {
        version: 3,
        up: |tx| tx.execute_batch(include_str!("calendar_oauth_v31.sql")),
    },
    Migration {
        version: 4,
        up: |tx| tx.execute_batch(include_str!("calendar_indexes_v32.sql")),
    },
];

/// Pinned schema fingerprints of the historical fork `META` versions 29..=32
/// paired with the matching `FORK_META` target version (1..=4).
const LEGACY_FORK_META_FINGERPRINTS: &[(i64, u64, usize)] = &[
    (29, 0xa0b8_9578_3696_3987, 1),
    (30, 0x0156_c991_8a12_eed3, 2),
    (31, 0xe8fc_fdcd_10c7_be72, 3),
    (32, 0xdfd0_7dcc_1b53_33b1, 4),
];

/// Converts a legacy fork `meta.sqlite` (at old fork `META` 29..=32) once by
/// moving its Mail and Calendar tables and rows into `fork.sqlite`, dropping
/// them from `meta.sqlite`, and resetting `meta.sqlite` to `META` v28.
///
/// Databases at any other version or whose schema fingerprint does not match
/// the historical fork lineage (such as an upstream v29 database) are left
/// untouched for normal validation.
pub(crate) fn convert_legacy_meta_if_needed(dir: &Path) -> rusqlite::Result<()> {
    let meta_path = dir.join("meta.sqlite");
    if !regular_file_exists(&meta_path)? {
        return Ok(());
    }

    let (validation, validation_identity) = open_existing_database(
        &meta_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    configure_validation(&validation)?;
    let version: i64 = validation.query_row("PRAGMA user_version", [], |r| r.get(0))?;
    if !(29..=32).contains(&version) {
        return Ok(());
    }
    let fingerprint = migrations::conn_schema_fingerprint(&validation)?;
    let Some(&(_, _, target_fork_version)) = LEGACY_FORK_META_FINGERPRINTS
        .iter()
        .find(|&&(v, fp, _)| v == version && fp == fingerprint)
    else {
        return Ok(());
    };

    let fork_path = dir.join("fork.sqlite");
    let mut fork = open_fork_database(&fork_path)?;
    configure(&fork)?;
    migrations::apply(&mut fork, &FORK_META[..target_fork_version])?;
    drop(fork);

    let (mut meta, writable_identity) = open_existing_database(
        &meta_path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    if !same_file_identity(&validation_identity, &writable_identity) {
        return Err(rusqlite::Error::InvalidPath(meta_path));
    }
    drop(validation);
    configure(&meta)?;

    let fork_path_str = fork_path
        .to_str()
        .ok_or_else(|| rusqlite::Error::InvalidPath(fork_path.clone()))?;
    meta.execute("ATTACH DATABASE ?1 AS fork_db", [fork_path_str])?;

    let tx_result = (|| -> rusqlite::Result<()> {
        let tx = meta.transaction()?;
        tx.execute_batch(
            "INSERT INTO fork_db.mail_accounts SELECT * FROM main.mail_accounts;
             INSERT INTO fork_db.mail_folders SELECT * FROM main.mail_folders;
             INSERT INTO fork_db.mail_messages SELECT * FROM main.mail_messages;",
        )?;
        if target_fork_version >= 2 {
            tx.execute_batch(
                "INSERT INTO fork_db.calendar_accounts SELECT * FROM main.calendar_accounts;
                 INSERT INTO fork_db.calendars SELECT * FROM main.calendars;
                 INSERT INTO fork_db.calendar_events SELECT * FROM main.calendar_events;",
            )?;
        }
        tx.execute_batch(
            "DROP INDEX IF EXISTS main.idx_mail_messages_body_age;
             DROP TABLE IF EXISTS main.mail_messages;
             DROP TABLE IF EXISTS main.mail_folders;
             DROP TABLE IF EXISTS main.mail_accounts;
             DROP INDEX IF EXISTS main.idx_calendar_events_uid;
             DROP INDEX IF EXISTS main.idx_calendar_events_range;
             DROP INDEX IF EXISTS main.idx_calendars_account;
             DROP TABLE IF EXISTS main.calendar_events;
             DROP TABLE IF EXISTS main.calendars;
             DROP TABLE IF EXISTS main.calendar_accounts;",
        )?;
        tx.pragma_update(None, "user_version", 28)?;
        tx.commit()
    })();

    let detach_result = meta.execute("DETACH DATABASE fork_db", []);
    tx_result?;
    detach_result?;

    migrations::validate_current(&meta, migrations::META)?;
    let fork = open_fork_database(&fork_path)?;
    configure_validation(&fork)?;
    migrations::validate_current(&fork, FORK_META)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;
    use crate::actor::SqliteStore;
    use crate::migrations::{apply, tests::schema_fingerprint, validate_current, META};

    const FORK_SCHEMA_FINGERPRINTS: &[(i64, u64)] = &[
        (1, 0x1bb1_7d12_073d_607d),
        (2, 0x4487_cab6_9ea1_01fd),
        (3, 0xcc11_c815_7776_34b6),
        (4, 0x18f9_269e_4caa_1c11),
    ];

    fn build_legacy_fork_meta(dir: &Path, up_to_fork_step: usize) -> Connection {
        let mut conn = Connection::open(dir.join("meta.sqlite")).unwrap();
        configure(&conn).unwrap();
        apply(&mut conn, META).unwrap();
        for (idx, migration) in FORK_META[..up_to_fork_step].iter().enumerate() {
            let tx = conn.transaction().unwrap();
            (migration.up)(&tx).unwrap();
            tx.pragma_update(None, "user_version", 29 + idx as i64)
                .unwrap();
            tx.commit().unwrap();
        }
        conn
    }

    fn insert_mail_sample(conn: &Connection) {
        conn.execute_batch(
            "INSERT INTO mail_accounts(id, position, display_name, email, imap_host, imap_port,
                 imap_security, smtp_host, smtp_port, smtp_security, username, colour, signature,
                 save_sent_copy)
             VALUES ('a1', 0, 'Ann', 'ann@example.com', 'imap.example.com', 993, 'tls',
                 'smtp.example.com', 465, 'tls', 'ann', '#336699', 'sig', 1);
             INSERT INTO mail_folders(account_id, path, name, delimiter, role, unread, total,
                 uid_validity, uid_next, highest_modseq, selectable)
             VALUES ('a1', 'INBOX', 'Inbox', '/', 'inbox', 1, 1, 10, 2, 5, 1);
             INSERT INTO mail_messages(account_id, folder, uid, message_id, subject, from_json,
                 to_json, cc_json, date, flags, size, has_attachments, snippet, in_reply_to,
                 references_json, body_text, body_html, body_attachments_json, body_truncated,
                 body_bytes, body_cached_at)
             VALUES ('a1', 'INBOX', 1, '<m1@example.com>', 'Hello',
                 '[{\"name\":\"Ann\",\"email\":\"ann@example.com\"}]', '[]', '[]',
                 1700000000, 1, 100, 0, 'hi', NULL, '[]', 'hi', NULL, NULL, 0, 2, 1700000000);",
        )
        .unwrap();
    }

    fn insert_calendar_sample(conn: &Connection, include_oauth: bool) {
        conn.execute_batch(
            "INSERT INTO calendar_accounts(id, position, kind, name, server_url, username)
             VALUES ('A1', 0, 'caldav', 'Work', 'https://dav.example.com/', 'ann');
             INSERT INTO calendars(id, account_id, position, href, display_name, colour,
                 read_only, visible, ctag, sync_token, synced_at)
             VALUES ('C1', 'A1', 0, 'https://dav.example.com/work/', 'Work', '#336699',
                 0, 1, 'ct', 'tok', 1700000000);
             INSERT INTO calendar_events(calendar_id, href, etag, uid, ical, start_utc,
                 end_utc, last_seen)
             VALUES ('C1', 'a.ics', 'e1', 'u1', 'BEGIN:VCALENDAR', 10, 20, 30);",
        )
        .unwrap();
        if include_oauth {
            conn.execute(
                "INSERT INTO calendar_accounts(id, position, kind, name, server_url, username,
                     oauth_provider, oauth_client_id, oauth_tenant)
                 VALUES ('A2', 1, 'oauth', 'Google', 'https://www.googleapis.com/', 'ann@gmail.com',
                     'google', 'client-1', NULL)",
                [],
            )
            .unwrap();
        }
    }

    #[test]
    fn fork_meta_versions_are_1_through_4_in_order() {
        let versions: Vec<i64> = FORK_META.iter().map(|m| m.version).collect();
        assert_eq!(versions, vec![1, 2, 3, 4]);
    }

    #[test]
    fn fresh_database_migrated_with_fork_meta_has_mail_and_calendar_tables_and_indexes() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        apply(&mut conn, FORK_META).unwrap();
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 4);

        let tables: Vec<String> = conn
            .prepare("SELECT name FROM sqlite_schema WHERE type = 'table' ORDER BY name")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            tables,
            vec![
                "calendar_accounts",
                "calendar_events",
                "calendars",
                "mail_accounts",
                "mail_folders",
                "mail_messages",
            ]
        );

        let indexes: Vec<String> = conn
            .prepare(
                "SELECT name FROM sqlite_schema WHERE type = 'index' AND name LIKE 'idx_%' ORDER BY name",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert_eq!(
            indexes,
            vec![
                "idx_calendar_events_range",
                "idx_calendar_events_uid",
                "idx_calendars_account",
                "idx_mail_messages_body_age",
            ]
        );
    }

    #[test]
    fn fork_migrations_keep_the_exact_schema_text_they_shipped_with() {
        let versions: Vec<i64> = FORK_META.iter().map(|m| m.version).collect();
        assert_eq!(
            FORK_SCHEMA_FINGERPRINTS
                .iter()
                .map(|(v, _)| *v)
                .collect::<Vec<_>>(),
            versions
        );
        for (version, expected) in FORK_SCHEMA_FINGERPRINTS {
            assert_eq!(
                schema_fingerprint(FORK_META, *version),
                *expected,
                "fork migration {version} no longer produces the schema it shipped with"
            );
        }
    }

    #[test]
    fn calendar_cache_migration_upgrades_a_v1_fork_database_without_losing_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        apply(&mut conn, &FORK_META[..1]).unwrap();
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 1);
        conn.execute(
            "INSERT INTO mail_accounts(id, position, display_name, email, imap_host, imap_port,
                 imap_security, smtp_host, smtp_port, smtp_security, username, colour, signature,
                 save_sent_copy)
             VALUES ('keep', 0, 'Ann', 'ann@example.com', 'imap.example.com', 993, 'tls',
                 'smtp.example.com', 465, 'tls', 'ann', '#336699', '', 1)",
            [],
        )
        .unwrap();
        apply(&mut conn, FORK_META).unwrap();
        apply(&mut conn, FORK_META).unwrap();
        assert!(validate_current(&conn, FORK_META).unwrap() >= 2);
        for table in ["calendar_accounts", "calendars", "calendar_events"] {
            assert_eq!(
                conn.query_row(
                    "SELECT count(*) FROM sqlite_schema WHERE type='table' AND name=?1",
                    [table],
                    |r| r.get::<_, i64>(0)
                )
                .unwrap(),
                1,
                "{table}"
            );
        }
        assert_eq!(
            conn.query_row("SELECT email FROM mail_accounts WHERE id='keep'", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
            "ann@example.com"
        );
        let secrets: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('calendar_accounts')
                 WHERE name LIKE '%password%' OR name LIKE '%secret%' OR name LIKE '%token%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(secrets, 0);
    }

    #[test]
    fn calendar_index_migration_restores_the_event_indexes_on_a_v3_fork_database() {
        let mut conn = Connection::open_in_memory().unwrap();
        apply(&mut conn, &FORK_META[..3]).unwrap();
        let indexes = |conn: &Connection| -> Vec<String> {
            conn.prepare(
                "SELECT name FROM sqlite_master WHERE type = 'index' AND tbl_name = 'calendar_events'
                   AND name LIKE 'idx_calendar_events_%' ORDER BY name",
            )
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap()
        };
        assert!(indexes(&conn).is_empty(), "v3 drops both indexes");
        apply(&mut conn, FORK_META).unwrap();
        apply(&mut conn, FORK_META).unwrap();
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 4);
        assert_eq!(
            indexes(&conn),
            ["idx_calendar_events_range", "idx_calendar_events_uid"]
        );
    }

    #[test]
    fn calendar_oauth_migration_upgrades_a_v2_fork_database_without_losing_data() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        apply(&mut conn, &FORK_META[..2]).unwrap();
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 2);
        insert_calendar_sample(&conn, false);
        apply(&mut conn, FORK_META).unwrap();
        apply(&mut conn, FORK_META).unwrap();
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 4);
        let count = |sql: &str| -> i64 { conn.query_row(sql, [], |r| r.get(0)).unwrap() };
        assert_eq!(count("SELECT count(*) FROM calendar_accounts"), 1);
        assert_eq!(count("SELECT count(*) FROM calendars"), 1);
        assert_eq!(count("SELECT count(*) FROM calendar_events"), 1);
        assert_eq!(
            conn.query_row(
                "SELECT sync_token || ctag || synced_at FROM calendars WHERE id='C1'",
                [],
                |r| r.get::<_, String>(0)
            )
            .unwrap(),
            "tokct1700000000"
        );
        assert_eq!(
            count("SELECT count(*) FROM calendar_accounts WHERE oauth_provider IS NULL"),
            1
        );
        let violations: Vec<i64> = conn
            .prepare("PRAGMA foreign_key_check")
            .unwrap()
            .query_map([], |r| r.get(1))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(violations.is_empty());
        let insert = |kind: &str, provider: Option<&str>, client: Option<&str>| {
            conn.execute(
                "INSERT INTO calendar_accounts(id, position, kind, name, server_url,
                     oauth_provider, oauth_client_id, oauth_tenant)
                 VALUES (?1, 5, ?2, 'n', 'https://example.org/', ?3, ?4, NULL)",
                rusqlite::params![format!("N{}", kind.len()), kind, provider, client],
            )
        };
        assert!(insert("oauth", Some("google"), Some("client-1")).is_ok());
        assert!(insert("oauth", None, None).is_err());
        assert!(insert("oauth", Some("evil"), Some("client-1")).is_err());
        assert!(insert("caldav", Some("google"), Some("client-1")).is_err());
        assert!(insert("other", None, None).is_err());
        let secrets: i64 = conn
            .query_row(
                "SELECT count(*) FROM pragma_table_info('calendar_accounts')
                 WHERE name LIKE '%password%' OR name LIKE '%secret%' OR name LIKE '%token%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(secrets, 0);
    }

    #[test]
    fn fork_profile_at_meta_v32_converts_without_losing_rows() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 4);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, true);
        }

        {
            let store = SqliteStore::open(dir.path()).unwrap();
            let accounts = store
                .with_mail_cache(|cache| cache.accounts().unwrap())
                .unwrap();
            assert_eq!(accounts.len(), 1);
            assert_eq!(accounts[0].id, "a1");
            let cal_accounts = store
                .with_calendar_cache(|cache| cache.accounts().unwrap())
                .unwrap();
            assert_eq!(cal_accounts.len(), 2);
            let events = store
                .with_calendar_cache(|cache| cache.events("C1").unwrap())
                .unwrap();
            assert_eq!(events.len(), 1);
        }

        // Second open changes nothing.
        {
            let store = SqliteStore::open(dir.path()).unwrap();
            assert_eq!(
                store
                    .with_mail_cache(|cache| cache.accounts().unwrap().len())
                    .unwrap(),
                1
            );
            assert_eq!(
                store
                    .with_calendar_cache(|cache| cache.accounts().unwrap().len())
                    .unwrap(),
                2
            );
        }

        let meta = Connection::open(dir.path().join("meta.sqlite")).unwrap();
        let meta_ver: i64 = meta
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(meta_ver, META.last().unwrap().version);
        let fork_tables_in_meta: i64 = meta
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE name LIKE 'mail_%' OR name LIKE 'calendar_%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(fork_tables_in_meta, 0);

        let fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
        let fork_ver: i64 = fork
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fork_ver, 4);
        assert_eq!(
            fork.query_row("SELECT count(*) FROM mail_messages", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            fork.query_row("SELECT count(*) FROM calendar_events", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
    }

    #[test]
    fn fork_profile_at_meta_v29_converts_without_losing_rows() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 1);
            insert_mail_sample(&conn);
        }

        {
            let store = SqliteStore::open(dir.path()).unwrap();
            assert_eq!(
                store
                    .with_mail_cache(|cache| cache.accounts().unwrap().len())
                    .unwrap(),
                1
            );
            assert!(store
                .with_calendar_cache(|cache| cache.accounts().unwrap())
                .unwrap()
                .is_empty());
        }

        let store = SqliteStore::open(dir.path()).unwrap();
        assert_eq!(
            store
                .with_mail_cache(|cache| cache.accounts().unwrap().len())
                .unwrap(),
            1
        );
    }

    #[test]
    fn fork_profile_at_meta_v30_converts_without_losing_rows() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 2);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, false);
        }

        {
            let store = SqliteStore::open(dir.path()).unwrap();
            assert_eq!(
                store
                    .with_mail_cache(|cache| cache.accounts().unwrap().len())
                    .unwrap(),
                1
            );
            assert_eq!(
                store
                    .with_calendar_cache(|cache| cache.events("C1").unwrap().len())
                    .unwrap(),
                1
            );
        }

        let fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
        let fork_ver: i64 = fork
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fork_ver, 4);
    }

    #[test]
    fn upstream_shaped_meta_v29_is_not_touched_by_conversion() {
        let dir = tempfile::tempdir().unwrap();
        {
            let mut conn = Connection::open(dir.path().join("meta.sqlite")).unwrap();
            configure(&conn).unwrap();
            apply(&mut conn, META).unwrap();
            conn.execute_batch(
                "CREATE TABLE work_composer_drafts (id TEXT PRIMARY KEY) STRICT;
                 PRAGMA user_version = 29;",
            )
            .unwrap();
        }

        convert_legacy_meta_if_needed(dir.path()).unwrap();
        assert!(!dir.path().join("fork.sqlite").exists());

        let conn = Connection::open(dir.path().join("meta.sqlite")).unwrap();
        let ver: i64 = conn
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(ver, 29);
        let exists: i64 = conn
            .query_row(
                "SELECT count(*) FROM sqlite_schema WHERE type='table' AND name='work_composer_drafts'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(exists, 1);
    }
}
