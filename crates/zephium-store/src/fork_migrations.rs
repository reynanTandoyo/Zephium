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
//! `META` is validated. Because SQLite WAL mode does not provide cross-file
//! atomicity across `ATTACH`ed databases, conversion runs in two phases:
//!
//! 1. **Phase 1 (`fork.sqlite` only):** read all legacy `meta.sqlite` tables
//!    inside one read transaction (`BEGIN`) so the copy is a single snapshot,
//!    then inside a `BEGIN IMMEDIATE` transaction on `fork.sqlite`, clear the
//!    fork tables, copy every row, and verify per-table row counts before
//!    committing. If interrupted before Phase 2 commits, the next open repeats
//!    Phase 1 safely.
//! 2. **Phase 2 (`meta.sqlite` only):** inside a `BEGIN IMMEDIATE` transaction
//!    on `meta.sqlite`, re-check `PRAGMA user_version`, the pinned fingerprint,
//!    and every legacy table's row count against Phase 1's snapshot; drop the
//!    legacy fork tables and indexes; set `user_version = 28`; commit; and run
//!    `PRAGMA wal_checkpoint(TRUNCATE)` (which shortens the WAL file, though it
//!    does not overwrite freed bytes on disk). Finally, `mark_authoritative`
//!    records `PRAGMA application_id` in `fork.sqlite` (and also sets it on
//!    every normal `Hub` open after the conversion check).
//!
//! If an already-converted profile (marked in `fork.sqlite`) is later opened by
//! an older fork build that recreates empty legacy tables in `meta.sqlite`,
//! reopening the new build skips Phase 1 (preserving `fork.sqlite`) and runs
//! only Phase 2 to drop the empty legacy objects. If any recreated legacy
//! table contains rows, opening is refused without modifying either file so
//! neither side's data is silently lost.

use std::path::Path;

use rusqlite::types::Value;
use rusqlite::{params_from_iter, Connection, OpenFlags, Transaction, TransactionBehavior};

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
    Migration {
        version: 5,
        up: |tx| tx.execute_batch(include_str!("mail_seal_v5.sql")),
    },
    Migration {
        version: 6,
        up: |tx| tx.execute_batch(include_str!("assist_meta_v6.sql")),
    },
    Migration {
        version: 7,
        up: |tx| tx.execute_batch(include_str!("mail_search_v7.sql")),
    },
    Migration {
        version: 8,
        up: |tx| tx.execute_batch(include_str!("assist_sessions_v8.sql")),
    },
    Migration {
        version: 9,
        up: |tx| tx.execute_batch(include_str!("assist_cli_session_v9.sql")),
    },
    Migration {
        version: 10,
        up: |tx| tx.execute_batch(include_str!("mail_scheduled_v10.sql")),
    },
    Migration {
        version: 11,
        up: |tx| tx.execute_batch(include_str!("mail_body_search_v11.sql")),
    },
    Migration {
        version: 12,
        up: |tx| tx.execute_batch(include_str!("site_media_devices_v12.sql")),
    },
    Migration {
        version: 13,
        up: |tx| tx.execute_batch(include_str!("assist_chat_archived_v13.sql")),
    },
    Migration {
        version: 14,
        up: |tx| tx.execute_batch(include_str!("archived_tabs_v14.sql")),
    },
    Migration {
        version: 15,
        up: |tx| tx.execute_batch(include_str!("reading_list_v15.sql")),
    },
    Migration {
        version: 16,
        up: |tx| tx.execute_batch(include_str!("mcp_server_v16.sql")),
    },
    Migration {
        version: 17,
        up: |tx| tx.execute_batch(include_str!("mcp_server_past.sql")),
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

/// Marker stored in `fork.sqlite`'s `PRAGMA application_id` ("ZFK1") once
/// `fork.sqlite` is authoritative (after Phase 2 or on normal `Hub` open).
const FORK_CONVERTED_APP_ID: i32 = 0x5A46_4B31;

/// Marks `fork.sqlite` as authoritative so future opens never replace its rows
/// from a recreated legacy `meta.sqlite`. Must only be called after
/// `convert_legacy_meta_if_needed` has passed.
pub(crate) fn mark_authoritative(fork: &Connection) -> rusqlite::Result<()> {
    let app_id: i32 = fork.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    if app_id != FORK_CONVERTED_APP_ID {
        fork.pragma_update(None, "application_id", FORK_CONVERTED_APP_ID)?;
    }
    Ok(())
}

const MAIL_ACCOUNT_COLS: &[&str] = &[
    "id",
    "position",
    "display_name",
    "email",
    "imap_host",
    "imap_port",
    "imap_security",
    "smtp_host",
    "smtp_port",
    "smtp_security",
    "username",
    "colour",
    "signature",
    "save_sent_copy",
];

const MAIL_FOLDER_COLS: &[&str] = &[
    "account_id",
    "path",
    "name",
    "delimiter",
    "role",
    "unread",
    "total",
    "uid_validity",
    "uid_next",
    "highest_modseq",
    "selectable",
];

const MAIL_MESSAGE_COLS: &[&str] = &[
    "account_id",
    "folder",
    "uid",
    "message_id",
    "subject",
    "from_json",
    "to_json",
    "cc_json",
    "date",
    "flags",
    "size",
    "has_attachments",
    "snippet",
    "in_reply_to",
    "references_json",
    "body_text",
    "body_html",
    "body_attachments_json",
    "body_truncated",
    "body_bytes",
    "body_cached_at",
];

const CALENDAR_ACCOUNT_V2_COLS: &[&str] =
    &["id", "position", "kind", "name", "server_url", "username"];

const CALENDAR_ACCOUNT_V3_COLS: &[&str] = &[
    "id",
    "position",
    "kind",
    "name",
    "server_url",
    "username",
    "oauth_provider",
    "oauth_client_id",
    "oauth_tenant",
];

const CALENDAR_COLS: &[&str] = &[
    "id",
    "account_id",
    "position",
    "href",
    "display_name",
    "colour",
    "read_only",
    "visible",
    "ctag",
    "sync_token",
    "synced_at",
];

const CALENDAR_EVENT_COLS: &[&str] = &[
    "calendar_id",
    "href",
    "etag",
    "uid",
    "ical",
    "start_utc",
    "end_utc",
    "last_seen",
];

#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FaultPoint {
    None,
    Phase1CountMismatch,
    BeforePhase2,
    Phase2BeforeCommit,
}

#[cfg(test)]
thread_local! {
    static INJECTED_FAULT: std::cell::Cell<FaultPoint> = const { std::cell::Cell::new(FaultPoint::None) };
}

#[cfg(test)]
fn check_fault(point: FaultPoint) -> rusqlite::Result<()> {
    let hit = INJECTED_FAULT.with(|cell| {
        if cell.get() == point {
            cell.set(FaultPoint::None);
            true
        } else {
            false
        }
    });
    if hit {
        Err(conversion_error("injected conversion fault"))
    } else {
        Ok(())
    }
}

fn conversion_error(message: &str) -> rusqlite::Error {
    rusqlite::Error::ToSqlConversionFailure(Box::new(std::io::Error::new(
        std::io::ErrorKind::InvalidData,
        message,
    )))
}

fn conn_schema_fingerprint(conn: &Connection) -> rusqlite::Result<u64> {
    let manifest = migrations::schema_manifest(conn)?;
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for object in &manifest {
        for part in [
            object.kind.as_str(),
            object.name.as_str(),
            object.table.as_str(),
            object.sql.as_deref().unwrap_or("\u{0}"),
        ] {
            for byte in part.as_bytes().iter().chain(std::iter::once(&0x1f)) {
                hash ^= u64::from(*byte);
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    Ok(hash)
}

fn legacy_fork_target(version: i64, fingerprint: u64) -> Option<usize> {
    LEGACY_FORK_META_FINGERPRINTS
        .iter()
        .find(|&&(v, fp, _)| v == version && fp == fingerprint)
        .map(|&(_, _, target)| target)
}

fn legacy_table_names(target_fork_version: usize) -> &'static [&'static str] {
    if target_fork_version >= 2 {
        &[
            "mail_accounts",
            "mail_folders",
            "mail_messages",
            "calendar_accounts",
            "calendars",
            "calendar_events",
        ]
    } else {
        &["mail_accounts", "mail_folders", "mail_messages"]
    }
}

fn count_legacy_tables(
    conn: &Connection,
    target_fork_version: usize,
) -> rusqlite::Result<Vec<(&'static str, i64)>> {
    let mut counts = Vec::new();
    for &table in legacy_table_names(target_fork_version) {
        let count: i64 =
            conn.query_row(&format!("SELECT count(*) FROM {table}"), [], |r| r.get(0))?;
        counts.push((table, count));
    }
    Ok(counts)
}

fn fork_already_converted(fork_path: &Path) -> rusqlite::Result<bool> {
    if !regular_file_exists(fork_path)? {
        return Ok(false);
    }
    let (fork, _) = open_existing_database(
        fork_path,
        OpenFlags::SQLITE_OPEN_READ_ONLY
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    configure_validation(&fork)?;
    let app_id: i32 = fork.query_row("PRAGMA application_id", [], |r| r.get(0))?;
    Ok(app_id == FORK_CONVERTED_APP_ID)
}

fn copy_table(
    src: &Connection,
    dst: &Transaction<'_>,
    table: &str,
    columns: &[&str],
) -> rusqlite::Result<i64> {
    let col_list = columns.join(", ");
    let placeholders = vec!["?"; columns.len()].join(", ");
    let select_sql = format!("SELECT {col_list} FROM {table}");
    let insert_sql = format!("INSERT INTO {table} ({col_list}) VALUES ({placeholders})");

    let mut select_stmt = src.prepare(&select_sql)?;
    let mut insert_stmt = dst.prepare(&insert_sql)?;
    let mut rows = select_stmt.query([])?;
    let mut copied: i64 = 0;
    while let Some(row) = rows.next()? {
        let mut values = Vec::with_capacity(columns.len());
        for idx in 0..columns.len() {
            values.push(row.get::<_, Value>(idx)?);
        }
        insert_stmt.execute(params_from_iter(values))?;
        copied += 1;
    }

    let count_sql = format!("SELECT count(*) FROM {table}");
    let src_count: i64 = src.query_row(&count_sql, [], |r| r.get(0))?;
    let dst_count: i64 = dst.query_row(&count_sql, [], |r| r.get(0))?;
    if src_count != copied || dst_count != copied {
        return Err(conversion_error(&format!(
            "fork conversion row count mismatch for {table}: src={src_count}, copied={copied}, dst={dst_count}"
        )));
    }
    Ok(copied)
}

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
    let fingerprint = conn_schema_fingerprint(&validation)?;
    let Some(target_fork_version) = legacy_fork_target(version, fingerprint) else {
        return Ok(());
    };

    let fork_path = dir.join("fork.sqlite");
    let already_converted = fork_already_converted(&fork_path)?;

    let recorded_counts = {
        let _read_tx = validation.unchecked_transaction()?;
        let counts = count_legacy_tables(&validation, target_fork_version)?;
        if already_converted {
            if counts.iter().any(|&(_, count)| count > 0) {
                return Err(conversion_error(
                    "profile was opened by an older Zephium Custom after conversion and must be resolved by hand",
                ));
            }
            counts
        } else {
            // Phase 1: write all rows to fork.sqlite only (re-runnable if
            // interrupted before Phase 2 commits). Meta is read inside a single
            // read transaction; fork.sqlite is opened through the same protected
            // path as normal operation.
            let mut fork = open_fork_database(&fork_path)?;
            configure(&fork)?;
            migrations::apply(&mut fork, &FORK_META[..target_fork_version])?;
            let fork_version: i64 = fork.query_row("PRAGMA user_version", [], |r| r.get(0))?;
            {
                let fork_tx = fork.transaction_with_behavior(TransactionBehavior::Immediate)?;
                if fork_version >= 2 {
                    fork_tx.execute_batch(
                        "DELETE FROM calendar_events;
                         DELETE FROM calendars;
                         DELETE FROM calendar_accounts;",
                    )?;
                }
                fork_tx.execute_batch(
                    "DELETE FROM mail_messages;
                     DELETE FROM mail_folders;
                     DELETE FROM mail_accounts;",
                )?;

                copy_table(&validation, &fork_tx, "mail_accounts", MAIL_ACCOUNT_COLS)?;
                copy_table(&validation, &fork_tx, "mail_folders", MAIL_FOLDER_COLS)?;
                copy_table(&validation, &fork_tx, "mail_messages", MAIL_MESSAGE_COLS)?;
                if target_fork_version >= 2 {
                    let cal_account_cols = if target_fork_version >= 3 {
                        CALENDAR_ACCOUNT_V3_COLS
                    } else {
                        CALENDAR_ACCOUNT_V2_COLS
                    };
                    copy_table(&validation, &fork_tx, "calendar_accounts", cal_account_cols)?;
                    copy_table(&validation, &fork_tx, "calendars", CALENDAR_COLS)?;
                    copy_table(
                        &validation,
                        &fork_tx,
                        "calendar_events",
                        CALENDAR_EVENT_COLS,
                    )?;
                }
                #[cfg(test)]
                check_fault(FaultPoint::Phase1CountMismatch)?;
                fork_tx.commit()?;
            }
            migrations::validate_current(&fork, FORK_META)?;
            counts
        }
    };
    drop(validation);

    #[cfg(test)]
    check_fault(FaultPoint::BeforePhase2)?;

    // Phase 2: in a meta-only BEGIN IMMEDIATE transaction, re-verify version,
    // fingerprint, and per-table row counts, drop the legacy fork objects, set
    // user_version = 28, commit, and checkpoint the WAL.
    let (mut meta, writable_identity) = open_existing_database(
        &meta_path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NO_MUTEX
            | OpenFlags::SQLITE_OPEN_NOFOLLOW,
    )?;
    if !same_file_identity(&validation_identity, &writable_identity) {
        return Err(rusqlite::Error::InvalidPath(meta_path));
    }
    configure(&meta)?;
    {
        let meta_tx = meta.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let tx_version: i64 = meta_tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let tx_fingerprint = conn_schema_fingerprint(&meta_tx)?;
        if legacy_fork_target(tx_version, tx_fingerprint) != Some(target_fork_version) {
            return Err(conversion_error("meta schema changed before phase 2"));
        }
        let tx_counts = count_legacy_tables(&meta_tx, target_fork_version)?;
        if tx_counts != recorded_counts {
            return Err(conversion_error(
                "meta legacy table row counts changed before phase 2",
            ));
        }
        meta_tx.execute_batch(
            "DROP INDEX IF EXISTS idx_mail_messages_body_age;
             DROP TABLE IF EXISTS mail_messages;
             DROP TABLE IF EXISTS mail_folders;
             DROP TABLE IF EXISTS mail_accounts;
             DROP INDEX IF EXISTS idx_calendar_events_uid;
             DROP INDEX IF EXISTS idx_calendar_events_range;
             DROP INDEX IF EXISTS idx_calendars_account;
             DROP TABLE IF EXISTS calendar_events;
             DROP TABLE IF EXISTS calendars;
             DROP TABLE IF EXISTS calendar_accounts;",
        )?;
        meta_tx.pragma_update(None, "user_version", 28)?;
        #[cfg(test)]
        check_fault(FaultPoint::Phase2BeforeCommit)?;
        meta_tx.commit()?;
    }
    let (busy, log, checkpointed): (i64, i64, i64) =
        meta.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get(2)?))
        })?;
    if busy != 0 {
        eprintln!(
            "store: meta wal_checkpoint(TRUNCATE) busy={busy}, log={log}, checkpointed={checkpointed}"
        );
    }
    migrations::validate_current(&meta, migrations::META)?;

    if !already_converted {
        let fork = open_fork_database(&fork_path)?;
        configure(&fork)?;
        mark_authoritative(&fork)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;
    use crate::actor::SqliteStore;
    use crate::migrations::{apply, validate_current, META};

    const FORK_SCHEMA_FINGERPRINTS: &[(i64, u64)] = &[
        (1, 0x1bb1_7d12_073d_607d),
        (2, 0x4487_cab6_9ea1_01fd),
        (3, 0xcc11_c815_7776_34b6),
        (4, 0x18f9_269e_4caa_1c11),
        (5, 0xc3fc_628d_01b8_e521),
        (6, 0x13e5_66d9_94ae_69cb),
        (7, 0x1df5_c468_443d_0573),
        (8, 0xce39_6650_0f27_81e4),
        (9, 0x2046_d630_db7e_8b7b),
        (10, 0x91a3_96d2_cfa9_c1c1),
        (11, 0xcff4_247e_b966_b520),
        (12, 0x3df1_9de7_fe4e_6201),
        (13, 0xe49c_11fc_6d5e_023c),
        (14, 0xadc5_0f05_e3ed_2316),
        (15, 0x25a4_de19_4cf0_279c),
        (16, 0xf5d1_b9c9_9010_2737),
        (17, 0xe387_38ca_5f5d_03bb),
    ];

    struct FaultGuard;
    impl FaultGuard {
        fn arm(point: FaultPoint) -> Self {
            INJECTED_FAULT.with(|cell| cell.set(point));
            Self
        }
    }
    impl Drop for FaultGuard {
        fn drop(&mut self) {
            INJECTED_FAULT.with(|cell| cell.set(FaultPoint::None));
        }
    }

    fn fork_schema_fingerprint(version: i64) -> u64 {
        let mut conn = Connection::open_in_memory().unwrap();
        apply(&mut conn, &FORK_META[..version as usize]).unwrap();
        conn_schema_fingerprint(&conn).unwrap()
    }

    fn build_legacy_fork_meta(dir: &Path, up_to_fork_step: usize) -> Connection {
        let mut conn = Connection::open(dir.join("meta.sqlite")).unwrap();
        configure(&conn).unwrap();
        apply(&mut conn, &META[..28]).unwrap();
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
                 1700000000, 1, 100, 0, 'hi', NULL, '[]', 'hi', NULL, NULL, 1, 2, 1700000000);",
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
    fn fork_meta_versions_are_1_through_13_in_order() {
        let versions: Vec<i64> = FORK_META.iter().map(|m| m.version).collect();
        assert_eq!(
            versions,
            vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17]
        );
    }

    #[test]
    fn fresh_database_migrated_with_fork_meta_has_mail_and_calendar_tables_and_indexes() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        apply(&mut conn, FORK_META).unwrap();
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 17);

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
                "archived_tabs",
                "archived_tabs_fts",
                "archived_tabs_fts_config",
                "archived_tabs_fts_data",
                "archived_tabs_fts_docsize",
                "archived_tabs_fts_idx",
                "assist_chat_meta",
                "assist_compactions",
                "assist_messages",
                "assist_sessions",
                "calendar_accounts",
                "calendar_events",
                "calendars",
                "mail_accounts",
                "mail_body_search",
                "mail_body_search_config",
                "mail_body_search_data",
                "mail_body_search_docsize",
                "mail_body_search_idx",
                "mail_folders",
                "mail_messages",
                "mail_scheduled",
                "mail_search",
                "mail_search_config",
                "mail_search_data",
                "mail_search_docsize",
                "mail_search_idx",
                "mail_search_map",
                "mcp_server_activity",
                "mcp_server_apps",
                "reading_list",
                "site_media_devices",
                "sqlite_sequence",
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
                "idx_assist_sessions_tabs",
                "idx_assist_sessions_updated",
                "idx_calendar_events_range",
                "idx_calendar_events_uid",
                "idx_calendars_account",
                "idx_mail_messages_body_age",
                "idx_mail_scheduled_due",
            ]
        );
    }

    #[test]
    fn mcp_app_row_written_before_v17_reads_as_ask() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        apply(&mut conn, &FORK_META[..16]).unwrap();
        conn.execute(
            "INSERT INTO mcp_server_apps (id, profile_id, kind, label, key_check, mail,
                 calendar, browse, created_at, last_used_at)
             VALUES ('0123456789abcdef01234567', '1', 'claude_code', 'Claude Code',
                 '0123456789abcdef', 'read', 'off', 'change', 5, NULL)",
            [],
        )
        .unwrap();

        apply(&mut conn, FORK_META).unwrap();
        let past: String = conn
            .query_row(
                "SELECT past FROM mcp_server_apps WHERE id = '0123456789abcdef01234567'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(past, "ask");
        assert!(conn
            .execute("UPDATE mcp_server_apps SET past = 'on'", [])
            .is_err());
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
                fork_schema_fingerprint(*version),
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
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 17);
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
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 17);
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
        assert_eq!(fork_ver, 17);
        let app_id: i32 = fork
            .query_row("PRAGMA application_id", [], |r| r.get(0))
            .unwrap();
        assert_eq!(app_id, FORK_CONVERTED_APP_ID);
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
        assert_eq!(fork_ver, 17);
    }

    #[test]
    fn fork_profile_at_meta_v31_converts_without_losing_rows() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 3);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, true);
        }

        convert_legacy_meta_if_needed(dir.path()).unwrap();
        let fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
        let fork_ver: i64 = fork
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fork_ver, 3);
        drop(fork);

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
        let fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
        let fork_ver: i64 = fork
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fork_ver, 17);
    }

    #[test]
    fn converted_rows_and_column_lists_match_legacy_fixture_exactly() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 4);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, true);
        }

        // Keep an untouched legacy copy for row-by-row EXCEPT comparison and
        // column-list verification against pragma_table_info.
        let legacy_copy = dir.path().join("legacy_copy.sqlite");
        std::fs::copy(dir.path().join("meta.sqlite"), &legacy_copy).unwrap();

        convert_legacy_meta_if_needed(dir.path()).unwrap();

        let legacy = Connection::open(&legacy_copy).unwrap();
        let table_cols = |table: &str| -> Vec<String> {
            legacy
                .prepare(&format!(
                    "SELECT name FROM pragma_table_info('{table}') ORDER BY cid"
                ))
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap()
        };
        assert_eq!(table_cols("mail_accounts"), MAIL_ACCOUNT_COLS);
        assert_eq!(table_cols("mail_folders"), MAIL_FOLDER_COLS);
        assert_eq!(table_cols("mail_messages"), MAIL_MESSAGE_COLS);
        assert_eq!(table_cols("calendar_accounts"), CALENDAR_ACCOUNT_V3_COLS);
        assert_eq!(table_cols("calendars"), CALENDAR_COLS);
        assert_eq!(table_cols("calendar_events"), CALENDAR_EVENT_COLS);
        drop(legacy);

        let fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
        fork.execute(
            "ATTACH DATABASE ?1 AS legacy",
            [legacy_copy.to_str().unwrap()],
        )
        .unwrap();
        for table in legacy_table_names(4) {
            let diff_fwd: i64 = fork
                .query_row(
                    &format!(
                        "SELECT count(*) FROM (SELECT * FROM main.{table} EXCEPT SELECT * FROM legacy.{table})"
                    ),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            let diff_rev: i64 = fork
                .query_row(
                    &format!(
                        "SELECT count(*) FROM (SELECT * FROM legacy.{table} EXCEPT SELECT * FROM main.{table})"
                    ),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(diff_fwd, 0, "{table} forward EXCEPT");
            assert_eq!(diff_rev, 0, "{table} reverse EXCEPT");
        }
    }

    #[test]
    fn fault_in_phase_1_rolls_back_fork_and_leaves_meta_untouched() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 4);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, true);
        }

        let _guard = FaultGuard::arm(FaultPoint::Phase1CountMismatch);
        assert!(convert_legacy_meta_if_needed(dir.path()).is_err());

        let fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
        assert_eq!(
            fork.query_row("SELECT count(*) FROM mail_accounts", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            0
        );
        let app_id: i32 = fork
            .query_row("PRAGMA application_id", [], |r| r.get(0))
            .unwrap();
        assert_eq!(app_id, 0);
        drop(fork);

        let meta = Connection::open(dir.path().join("meta.sqlite")).unwrap();
        let meta_ver: i64 = meta
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(meta_ver, 32);
        assert_eq!(
            meta.query_row("SELECT count(*) FROM mail_messages", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        drop(meta);

        let store = SqliteStore::open(dir.path()).unwrap();
        assert_eq!(
            store
                .with_mail_cache(|cache| cache.accounts().unwrap().len())
                .unwrap(),
            1
        );
    }

    #[test]
    fn fault_between_phase_1_and_phase_2_preserves_meta_and_next_open_completes() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 4);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, true);
        }

        let _guard = FaultGuard::arm(FaultPoint::BeforePhase2);
        assert!(convert_legacy_meta_if_needed(dir.path()).is_err());

        let meta = Connection::open(dir.path().join("meta.sqlite")).unwrap();
        let meta_ver: i64 = meta
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(meta_ver, 32);
        assert_eq!(
            meta.query_row("SELECT count(*) FROM mail_messages", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        assert_eq!(
            meta.query_row("SELECT count(*) FROM calendar_events", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        drop(meta);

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
        assert_eq!(
            store
                .with_calendar_cache(|cache| cache.events("C1").unwrap().len())
                .unwrap(),
            1
        );
    }

    #[test]
    fn fault_in_phase_2_before_commit_preserves_meta_and_next_open_completes() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 4);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, true);
        }

        let _guard = FaultGuard::arm(FaultPoint::Phase2BeforeCommit);
        assert!(convert_legacy_meta_if_needed(dir.path()).is_err());

        let meta = Connection::open(dir.path().join("meta.sqlite")).unwrap();
        let meta_ver: i64 = meta
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(meta_ver, 32);
        assert_eq!(
            meta.query_row("SELECT count(*) FROM mail_messages", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        drop(meta);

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

    #[test]
    fn fork_sqlite_at_partial_prefix_with_legacy_meta_converges() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 4);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, true);
        }
        {
            let mut fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
            configure(&fork).unwrap();
            apply(&mut fork, &FORK_META[..1]).unwrap();
        }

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
        let fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
        let fork_ver: i64 = fork
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fork_ver, 17);
    }

    #[test]
    fn pre_existing_unconverted_fork_sqlite_is_replaced_when_legacy_meta_still_exists() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 4);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, true);
        }
        {
            // Simulate an unconverted fork.sqlite (application_id == 0) with stale PKs.
            let mut fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
            configure(&fork).unwrap();
            apply(&mut fork, &FORK_META[..4]).unwrap();
            fork.execute(
                "INSERT INTO mail_accounts(id, position, display_name, email, imap_host, imap_port,
                     imap_security, smtp_host, smtp_port, smtp_security, username, colour, signature,
                     save_sent_copy)
                 VALUES ('a1', 0, 'Stale', 'stale@example.com', 'imap.stale.com', 993, 'tls',
                     'smtp.stale.com', 465, 'tls', 'stale', '#000000', '', 0)",
                [],
            )
            .unwrap();
            fork.execute(
                "INSERT INTO mail_accounts(id, position, display_name, email, imap_host, imap_port,
                     imap_security, smtp_host, smtp_port, smtp_security, username, colour, signature,
                     save_sent_copy)
                 VALUES ('stale-only', 1, 'Extra', 'extra@example.com', 'imap.stale.com', 993, 'tls',
                     'smtp.stale.com', 465, 'tls', 'extra', '#000000', '', 0)",
                [],
            )
            .unwrap();
        }

        let store = SqliteStore::open(dir.path()).unwrap();
        let accounts = store
            .with_mail_cache(|cache| cache.accounts().unwrap())
            .unwrap();
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].id, "a1");
        assert_eq!(accounts[0].email, "ann@example.com");
    }

    #[test]
    fn fresh_profile_downgrade_with_empty_legacy_tables_keeps_fork_rows() {
        let dir = tempfile::tempdir().unwrap();
        {
            let mut meta = Connection::open(dir.path().join("meta.sqlite")).unwrap();
            configure(&meta).unwrap();
            apply(&mut meta, &META[..28]).unwrap();
            let mut fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
            configure(&fork).unwrap();
            apply(&mut fork, FORK_META).unwrap();
            mark_authoritative(&fork).unwrap();
            let mut cache = crate::mail_cache::MailCache::new(&mut fork);
            let account = crate::mail_cache::MailAccountRecord {
                id: "fresh-a1".into(),
                display_name: "Ann".into(),
                email: "ann@example.com".into(),
                imap_host: "imap.example.com".into(),
                imap_port: 993,
                imap_security: "tls".into(),
                smtp_host: "smtp.example.com".into(),
                smtp_port: 465,
                smtp_security: "tls".into(),
                username: "ann".into(),
                colour: "#336699".into(),
                signature: String::new(),
                save_sent_copy: true,
            };
            assert!(cache.save_account(&account).unwrap());
        }

        // Simulate an older fork build (v28 era) migrating meta 28 -> 32 with empty legacy tables.
        {
            let mut meta = Connection::open(dir.path().join("meta.sqlite")).unwrap();
            configure(&meta).unwrap();
            for (idx, migration) in FORK_META[..4].iter().enumerate() {
                let tx = meta.transaction().unwrap();
                (migration.up)(&tx).unwrap();
                tx.pragma_update(None, "user_version", 29 + idx as i64)
                    .unwrap();
                tx.commit().unwrap();
            }
        }

        let store = SqliteStore::open(dir.path()).unwrap();
        let accounts = store
            .with_mail_cache(|cache| cache.accounts().unwrap())
            .unwrap();
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts[0].id, "fresh-a1");
        drop(store);

        let meta = Connection::open(dir.path().join("meta.sqlite")).unwrap();
        assert_eq!(
            meta.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            META.len() as i64
        );
    }

    #[test]
    fn crash_between_phase_2_and_marker_recovers_on_next_normal_open() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 4);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, true);
        }
        convert_legacy_meta_if_needed(dir.path()).unwrap();

        // Simulate a crash after Phase 2 commit before the marker was written.
        {
            let fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
            fork.pragma_update(None, "application_id", 0).unwrap();
        }

        // Normal open sets the authoritative marker.
        drop(SqliteStore::open(dir.path()).unwrap());
        {
            let fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
            assert_eq!(
                fork.query_row("PRAGMA application_id", [], |r| r.get::<_, i32>(0))
                    .unwrap(),
                FORK_CONVERTED_APP_ID
            );
        }

        // Subsequent downgrade (v28 era) with empty legacy tables keeps fork rows intact.
        {
            for suffix in ["meta.sqlite", "meta.sqlite-wal", "meta.sqlite-shm"] {
                let _ = std::fs::remove_file(dir.path().join(suffix));
            }
            drop(build_legacy_fork_meta(dir.path(), 4));
        }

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

    #[test]
    fn downgrade_after_conversion_with_empty_legacy_tables_keeps_fork_rows() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 4);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, true);
        }
        // Simulate an older fork build (v28 era) recreating empty legacy tables in meta at v32.
        {
            convert_legacy_meta_if_needed(dir.path()).unwrap();
            let mut fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
            configure(&fork).unwrap();
            apply(&mut fork, FORK_META).unwrap();
            mark_authoritative(&fork).unwrap();
            let mut meta = Connection::open(dir.path().join("meta.sqlite")).unwrap();
            configure(&meta).unwrap();
            for (idx, migration) in FORK_META[..4].iter().enumerate() {
                let tx = meta.transaction().unwrap();
                (migration.up)(&tx).unwrap();
                tx.pragma_update(None, "user_version", 29 + idx as i64)
                    .unwrap();
                tx.commit().unwrap();
            }
        }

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
        drop(store);

        let meta = Connection::open(dir.path().join("meta.sqlite")).unwrap();
        let meta_ver: i64 = meta
            .query_row("PRAGMA user_version", [], |r| r.get(0))
            .unwrap();
        assert_eq!(meta_ver, META.len() as i64);
    }

    #[test]
    fn downgrade_after_conversion_with_legacy_rows_refuses_and_preserves_both() {
        let dir = tempfile::tempdir().unwrap();
        {
            let conn = build_legacy_fork_meta(dir.path(), 4);
            insert_mail_sample(&conn);
            insert_calendar_sample(&conn, true);
        }
        // Simulate an older fork build (v28 era) recreating legacy tables AND writing a new row.
        {
            convert_legacy_meta_if_needed(dir.path()).unwrap();
            let mut fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
            configure(&fork).unwrap();
            apply(&mut fork, FORK_META).unwrap();
            mark_authoritative(&fork).unwrap();
            let mut meta = Connection::open(dir.path().join("meta.sqlite")).unwrap();
            configure(&meta).unwrap();
            for (idx, migration) in FORK_META[..4].iter().enumerate() {
                let tx = meta.transaction().unwrap();
                (migration.up)(&tx).unwrap();
                tx.pragma_update(None, "user_version", 29 + idx as i64)
                    .unwrap();
                tx.commit().unwrap();
            }
            meta.execute(
                "INSERT INTO mail_accounts(id, position, display_name, email, imap_host, imap_port,
                     imap_security, smtp_host, smtp_port, smtp_security, username, colour, signature,
                     save_sent_copy)
                 VALUES ('downgrade-a1', 0, 'Old', 'old@example.com', 'imap.old.com', 993, 'tls',
                     'smtp.old.com', 465, 'tls', 'old', '#112233', '', 1)",
                [],
            )
            .unwrap();
        }

        let Err(err) = SqliteStore::open(dir.path()) else {
            panic!("expected downgrade with legacy rows to be refused");
        };
        assert!(err.to_string().contains("older Zephium Custom"));

        // Both files are untouched.
        let meta = Connection::open(dir.path().join("meta.sqlite")).unwrap();
        assert_eq!(
            meta.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            32
        );
        assert_eq!(
            meta.query_row("SELECT count(*) FROM mail_accounts", [], |r| r
                .get::<_, i64>(0))
                .unwrap(),
            1
        );
        let fork = Connection::open(dir.path().join("fork.sqlite")).unwrap();
        assert_eq!(
            fork.query_row("SELECT email FROM mail_accounts WHERE id='a1'", [], |r| {
                r.get::<_, String>(0)
            })
            .unwrap(),
            "ann@example.com"
        );
    }

    #[test]
    fn altered_legacy_v30_and_v31_are_refused() {
        for step in [2usize, 3usize] {
            let dir = tempfile::tempdir().unwrap();
            {
                let conn = build_legacy_fork_meta(dir.path(), step);
                conn.execute(
                    "CREATE TABLE rogue_table (id INTEGER PRIMARY KEY) STRICT",
                    [],
                )
                .unwrap();
            }
            convert_legacy_meta_if_needed(dir.path()).unwrap();
            assert!(!dir.path().join("fork.sqlite").exists());
            assert!(SqliteStore::open(dir.path()).is_err());
        }
    }

    #[test]
    fn upstream_meta_v29_is_not_touched_and_opens_normally() {
        let dir = tempfile::tempdir().unwrap();
        {
            let mut conn = Connection::open(dir.path().join("meta.sqlite")).unwrap();
            configure(&conn).unwrap();
            apply(&mut conn, META).unwrap();
        }

        convert_legacy_meta_if_needed(dir.path()).unwrap();
        assert!(!dir.path().join("fork.sqlite").exists());
        let _store = SqliteStore::open(dir.path()).unwrap();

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

    #[test]
    fn mail_seal_migration_upgrades_a_v4_fork_database_and_drops_plain_bodies() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        apply(&mut conn, &FORK_META[..4]).unwrap();
        conn.execute_batch(
            "INSERT INTO mail_accounts(id, position, display_name, email, imap_host, imap_port,
                 imap_security, smtp_host, smtp_port, smtp_security, username, colour, signature,
                 save_sent_copy)
             VALUES ('a1', 0, 'Ann', 'ann@example.com', 'imap.example.com', 993, 'tls',
                 'smtp.example.com', 465, 'tls', 'ann', '#336699', '', 1);
             INSERT INTO mail_messages(account_id, folder, uid, message_id, subject, from_json,
                 to_json, cc_json, date, flags, size, has_attachments, snippet, in_reply_to,
                 references_json, body_text, body_bytes, body_cached_at)
             VALUES ('a1', 'INBOX', 1, '<m1@example.com>', 'Hello', '[]', '[]', '[]',
                 1700000000, 1, 100, 0, 'secret snippet', NULL, '[]', 'secret body', 11, 1);",
        )
        .unwrap();

        apply(&mut conn, FORK_META).unwrap();
        apply(&mut conn, FORK_META).unwrap();
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 17);

        let (snippet, body_bytes): (String, i64) = conn
            .query_row(
                "SELECT snippet, body_bytes FROM mail_messages
                 WHERE account_id = 'a1' AND folder = 'INBOX' AND uid = 1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert_eq!(snippet, "");
        assert_eq!(body_bytes, 0);

        let cols: Vec<String> = conn
            .prepare("SELECT name FROM pragma_table_info('mail_messages')")
            .unwrap()
            .query_map([], |r| r.get(0))
            .unwrap()
            .collect::<Result<_, _>>()
            .unwrap();
        assert!(cols.iter().any(|c| c == "body_sealed"));
        for dropped in [
            "body_text",
            "body_html",
            "body_attachments_json",
            "body_truncated",
        ] {
            assert!(
                !cols.iter().any(|c| c == dropped),
                "unexpected column {dropped}"
            );
        }
    }

    #[test]
    fn mail_seal_migration_leaves_no_plain_body_in_the_file() {
        const MARKER: &str = "T055PLAINMARK";
        let dir = tempfile::tempdir().unwrap();
        let db_path = dir.path().join("fork.sqlite");
        {
            let mut conn = Connection::open(&db_path).unwrap();
            conn.execute_batch("PRAGMA journal_mode=WAL; PRAGMA secure_delete=ON;")
                .unwrap();
            apply(&mut conn, &FORK_META[..4]).unwrap();
            let big_body = MARKER.repeat(4096 / MARKER.len());
            conn.execute_batch(
                "INSERT INTO mail_accounts(id, position, display_name, email, imap_host, imap_port,
                     imap_security, smtp_host, smtp_port, smtp_security, username, colour,
                     signature, save_sent_copy)
                 VALUES ('a1', 0, 'Ann', 'ann@example.com', 'imap.example.com', 993, 'tls',
                     'smtp.example.com', 465, 'tls', 'ann', '#336699', '', 1);",
            )
            .unwrap();
            conn.execute(
                "INSERT INTO mail_messages(account_id, folder, uid, message_id, subject, from_json,
                     to_json, cc_json, date, flags, size, has_attachments, snippet, in_reply_to,
                     references_json, body_text, body_bytes, body_cached_at)
                 VALUES ('a1', 'INBOX', 1, '<m1@example.com>', 'Hello', '[]', '[]', '[]',
                     1700000000, 1, 100, 0, ?1, NULL, '[]', ?2, ?3, 1)",
                rusqlite::params![MARKER, big_body, big_body.len() as i64],
            )
            .unwrap();
            apply(&mut conn, FORK_META).unwrap();
            conn.execute_batch("PRAGMA wal_checkpoint(TRUNCATE);")
                .unwrap();
        }
        let needle = MARKER.as_bytes();
        let main_bytes = std::fs::read(&db_path).unwrap();
        assert!(
            !main_bytes.windows(needle.len()).any(|w| w == needle),
            "plain marker remained in fork.sqlite"
        );
        let wal_path = dir.path().join("fork.sqlite-wal");
        if wal_path.exists() {
            let wal_bytes = std::fs::read(&wal_path).unwrap();
            assert!(
                !wal_bytes.windows(needle.len()).any(|w| w == needle),
                "plain marker remained in fork.sqlite-wal"
            );
        }
    }

    #[test]
    fn sqlite_version_supports_fts5_contentless_delete_and_fingerprint_matches_upgrade() {
        let mut fresh = Connection::open_in_memory().unwrap();
        let version_str: String = fresh
            .query_row("SELECT sqlite_version()", [], |r| r.get(0))
            .unwrap();
        let parts: Vec<u32> = version_str
            .split('.')
            .filter_map(|p| p.parse().ok())
            .collect();
        assert!(
            parts.len() >= 2 && (parts[0] > 3 || (parts[0] == 3 && parts[1] >= 43)),
            "SQLite >= 3.43 required for contentless_delete=1, got {version_str}"
        );

        apply(&mut fresh, FORK_META).unwrap();
        let fresh_fp = conn_schema_fingerprint(&fresh).unwrap();

        let mut upgraded = Connection::open_in_memory().unwrap();
        apply(&mut upgraded, &FORK_META[..6]).unwrap();
        apply(&mut upgraded, FORK_META).unwrap();
        let upgraded_fp = conn_schema_fingerprint(&upgraded).unwrap();
        assert_eq!(fresh_fp, upgraded_fp);

        for shadow in [
            "mail_search_data",
            "mail_search_idx",
            "mail_search_docsize",
            "mail_search_config",
        ] {
            let count: i64 = fresh
                .query_row(
                    "SELECT count(*) FROM sqlite_schema WHERE type='table' AND name=?1",
                    [shadow],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(count, 1, "missing FTS shadow table {shadow}");
        }
    }

    #[test]
    fn mail_search_migration_upgrades_v6_without_losing_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        apply(&mut conn, &FORK_META[..6]).unwrap();
        conn.execute_batch(
            "INSERT INTO mail_accounts(id, position, display_name, email, imap_host, imap_port,
                 imap_security, smtp_host, smtp_port, smtp_security, username, colour, signature,
                 save_sent_copy)
             VALUES ('a1', 0, 'Ann', 'ann@example.com', 'imap.example.com', 993, 'tls',
                 'smtp.example.com', 465, 'tls', 'ann', '#336699', '', 1);
             INSERT INTO mail_messages(account_id, folder, uid, message_id, subject, from_json,
                 to_json, cc_json, date, flags, size, has_attachments, snippet, in_reply_to,
                 references_json, body_bytes, body_cached_at)
             VALUES ('a1', 'INBOX', 1, '<m1@example.com>', 'Hello', '[]', '[]', '[]',
                 1700000000, 1, 100, 0, '', NULL, '[]', 0, NULL);",
        )
        .unwrap();

        apply(&mut conn, FORK_META).unwrap();
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 17);
        let subject: String = conn
            .query_row(
                "SELECT subject FROM mail_messages WHERE account_id='a1' AND folder='INBOX' AND uid=1",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(subject, "Hello");
    }

    #[test]
    fn assist_sessions_migration_upgrades_a_v7_fork_database_without_losing_rows() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        apply(&mut conn, &FORK_META[..7]).unwrap();
        conn.execute_batch(
            "INSERT INTO mail_accounts(id, position, display_name, email, imap_host, imap_port,
                 imap_security, smtp_host, smtp_port, smtp_security, username, colour, signature,
                 save_sent_copy)
             VALUES ('a1', 0, 'Ann', 'ann@example.com', 'imap.example.com', 993, 'tls',
                 'smtp.example.com', 465, 'tls', 'ann', '#336699', '', 1);
             INSERT INTO assist_chat_meta(profile_id, chat_id, app, model, pinned, title)
             VALUES ('p1', 'chat-1', 'claude', 'opus', 1, 'Plan');",
        )
        .unwrap();

        apply(&mut conn, FORK_META).unwrap();
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 17);
        let accounts: i64 = conn
            .query_row("SELECT count(*) FROM mail_accounts", [], |r| r.get(0))
            .unwrap();
        let title: String = conn
            .query_row(
                "SELECT title FROM assist_chat_meta WHERE profile_id = 'p1' AND chat_id = 'chat-1'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!((accounts, title.as_str()), (1, "Plan"));

        apply(&mut conn, FORK_META).unwrap();
        assert_eq!(validate_current(&conn, FORK_META).unwrap(), 17);
    }

    #[test]
    fn assist_session_bounds_are_refused_by_the_schema() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        apply(&mut conn, FORK_META).unwrap();
        conn.execute(
            "INSERT INTO assist_sessions(profile_id, chat_id, created_ms, updated_ms)
             VALUES ('p1', 'chat-1', 1, 1)",
            [],
        )
        .unwrap();

        let oversized_body = "x".repeat(1_048_576 + 1);
        let oversized_summary = "s".repeat(16_385);
        let long_profile = "p".repeat(65);
        let refused = [
            conn.execute(
                "INSERT INTO assist_messages(profile_id, chat_id, idx, body)
                 VALUES ('p1', 'chat-1', 0, ?1)",
                [&oversized_body],
            ),
            conn.execute(
                "INSERT INTO assist_messages(profile_id, chat_id, idx, body)
                 VALUES ('p1', 'chat-1', 200000, 'hi')",
                [],
            ),
            conn.execute(
                "INSERT INTO assist_sessions(profile_id, chat_id, created_ms, updated_ms)
                 VALUES ('p1', 'a/b', 1, 1)",
                [],
            ),
            conn.execute(
                "INSERT INTO assist_sessions(profile_id, chat_id, created_ms, updated_ms)
                 VALUES (?1, 'chat-2', 1, 1)",
                [&long_profile],
            ),
            conn.execute(
                "INSERT INTO assist_sessions(profile_id, chat_id, created_ms, updated_ms, tab_pos)
                 VALUES ('p1', 'chat-3', 1, 1, 1024)",
                [],
            ),
            conn.execute(
                "INSERT INTO assist_sessions(profile_id, chat_id, created_ms, updated_ms, permission_mode)
                 VALUES ('p1', 'chat-4', 1, 1, 'x')",
                [],
            ),
            conn.execute(
                "INSERT INTO assist_compactions(profile_id, chat_id, up_to_idx, summary, created_ms)
                 VALUES ('p1', 'chat-1', 1, ?1, 1)",
                [&oversized_summary],
            ),
        ];
        for result in refused {
            assert!(result.is_err());
        }

        // The edges are accepted: 1 MiB exactly, index 199,999, a 64-byte profile.
        conn.execute(
            "INSERT INTO assist_messages(profile_id, chat_id, idx, body)
             VALUES ('p1', 'chat-1', 199999, ?1)",
            [&"x".repeat(1_048_576)],
        )
        .unwrap();
        conn.execute(
            "INSERT INTO assist_sessions(profile_id, chat_id, created_ms, updated_ms, tab_pos,
                 permission_mode)
             VALUES (?1, 'chat-5', 1, 1, 1023, 'always_allow')",
            [&"p".repeat(64)],
        )
        .unwrap();
    }

    #[test]
    fn deleting_a_session_removes_its_messages_and_compactions() {
        let mut conn = Connection::open_in_memory().unwrap();
        conn.pragma_update(None, "foreign_keys", true).unwrap();
        apply(&mut conn, FORK_META).unwrap();
        conn.execute_batch(
            "INSERT INTO assist_sessions(profile_id, chat_id, created_ms, updated_ms)
             VALUES ('p1', 'chat-1', 1, 1), ('p1', 'chat-2', 1, 1);
             INSERT INTO assist_messages(profile_id, chat_id, idx, body)
             VALUES ('p1', 'chat-1', 0, 'one'), ('p1', 'chat-1', 1, 'two'),
                 ('p1', 'chat-2', 0, 'other');
             INSERT INTO assist_compactions(profile_id, chat_id, up_to_idx, summary, created_ms)
             VALUES ('p1', 'chat-1', 1, 'summary', 1);",
        )
        .unwrap();

        conn.execute(
            "DELETE FROM assist_sessions WHERE profile_id = 'p1' AND chat_id = 'chat-1'",
            [],
        )
        .unwrap();
        let (messages, compactions, others): (i64, i64, i64) = conn
            .query_row(
                "SELECT (SELECT count(*) FROM assist_messages WHERE chat_id = 'chat-1'),
                    (SELECT count(*) FROM assist_compactions WHERE chat_id = 'chat-1'),
                    (SELECT count(*) FROM assist_messages WHERE chat_id = 'chat-2')",
                [],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .unwrap();
        assert_eq!((messages, compactions, others), (0, 0, 1));
    }
}
