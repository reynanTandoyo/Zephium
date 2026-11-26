//! Fork-owned migration list for Mail and Calendar cache tables.
//!
//! Upstream `META` owns versions 0..=28 (and upstream v29+ in future merges).
//! Keeping the fork's Mail and Calendar tables on a separate `FORK_META` list
//! in their own database file prevents version number collisions with upstream
//! while retaining the exact same SQL schemas and validation guarantees.

use crate::migrations::Migration;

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

#[cfg(test)]
mod tests {
    use rusqlite::Connection;

    use super::*;
    use crate::migrations::{apply, tests::schema_fingerprint, validate_current};

    const FORK_SCHEMA_FINGERPRINTS: &[(i64, u64)] = &[
        (1, 0x1bb1_7d12_073d_607d),
        (2, 0x4487_cab6_9ea1_01fd),
        (3, 0xcc11_c815_7776_34b6),
        (4, 0x18f9_269e_4caa_1c11),
    ];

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
}
