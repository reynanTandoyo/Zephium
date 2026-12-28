//! Fork (T-989): outside AI apps connected to Zephium and the activity log of
//! their calls, in `fork.sqlite` (`mcp_server_apps` and `mcp_server_activity`,
//! `FORK_META` v16), keyed by profile. Apps are capped at
//! `MAX_MCP_APPS_PER_PROFILE` and the log at `MAX_MCP_ACTIVITY_PER_PROFILE`
//! per profile. Invalid input returns `None` without touching the database.

use super::*;

use zephium_core::mcp_server::{
    app_id_ok, code_ok, label_ok, McpActivity, McpApp, McpAppKind, McpPast, McpRight,
    MAX_MCP_ACTIVITY_PER_PROFILE, MAX_MCP_APPS_PER_PROFILE, MAX_MCP_UNDO_BYTES,
};

/// Longest list of activity entries one call returns.
const MAX_MCP_ACTIVITY_LIST_LIMIT: usize = 200;

/// Byte length of an app's key check value.
const MCP_KEY_CHECK_BYTES: usize = 16;

type AppRow = (
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    String,
    i64,
    Option<i64>,
);

type ActivityRow = (
    i64,
    String,
    i64,
    String,
    String,
    String,
    String,
    String,
    i64,
    Option<String>,
);

const APP_COLUMNS: &str = "id, profile_id, kind, label, key_check, mail, calendar, browse, past, \
     created_at, last_used_at";

fn read_app_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<AppRow> {
    Ok((
        row.get(0)?,
        row.get(1)?,
        row.get(2)?,
        row.get(3)?,
        row.get(4)?,
        row.get(5)?,
        row.get(6)?,
        row.get(7)?,
        row.get(8)?,
        row.get(9)?,
        row.get(10)?,
    ))
}

fn parse_app(row: AppRow) -> Option<McpApp> {
    let (
        id,
        profile_id,
        kind,
        label,
        key_check,
        mail,
        calendar,
        browse,
        past,
        created_at,
        last_used_at,
    ) = row;
    Some(McpApp {
        id,
        profile: ProfileId::parse(&profile_id)?,
        kind: McpAppKind::parse(&kind)?,
        label,
        key_check,
        mail: McpRight::parse(&mail)?,
        calendar: McpRight::parse(&calendar)?,
        browse: McpRight::parse(&browse)?,
        past: McpPast::parse(&past)?,
        created_at,
        last_used_at,
    })
}

fn parse_activity(row: ActivityRow) -> Option<McpActivity> {
    let (id, profile_id, at, app_id, area, tool, risk, result, duration_ms, undo) = row;
    Some(McpActivity {
        id,
        profile: ProfileId::parse(&profile_id)?,
        at,
        app_id,
        area,
        tool,
        risk,
        result,
        duration_ms,
        undo,
    })
}

fn key_check_ok(text: &str) -> bool {
    text.len() == MCP_KEY_CHECK_BYTES && text.bytes().all(|b| b.is_ascii_graphic())
}

fn undo_ok(text: &str) -> bool {
    text.len() <= MAX_MCP_UNDO_BYTES && !text.as_bytes().contains(&0)
}

fn app_ok(app: &McpApp) -> bool {
    app_id_ok(&app.id)
        && label_ok(&app.label)
        && key_check_ok(&app.key_check)
        && app.created_at >= 0
        && app.last_used_at.is_none_or(|t| t >= 0)
}

fn activity_ok(entry: &McpActivity) -> bool {
    app_id_ok(&entry.app_id)
        && code_ok(&entry.area, 16)
        && code_ok(&entry.tool, 64)
        && code_ok(&entry.risk, 16)
        && code_ok(&entry.result, 64)
        && entry.at >= 0
        && entry.duration_ms >= 0
        && entry.undo.as_deref().is_none_or(undo_ok)
}

impl Hub {
    fn mcp_server_available(&self, profile: ProfileId) -> bool {
        self.registry.contains(&profile) && self.recovery_required.is_none()
    }

    pub(crate) fn list_mcp_apps(&mut self, profile: ProfileId) -> Option<Vec<McpApp>> {
        if !self.mcp_server_available(profile) {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| -> rusqlite::Result<Vec<_>> {
            conn.prepare_cached(&format!(
                "SELECT {APP_COLUMNS} FROM mcp_server_apps
                 WHERE profile_id = ?1
                 ORDER BY created_at DESC, rowid DESC
                 LIMIT ?2"
            ))?
            .query_map(
                rusqlite::params![owner, MAX_MCP_APPS_PER_PROFILE as i64],
                read_app_row,
            )?
            .collect()
        })?;
        match result {
            Ok(rows) => Some(rows.into_iter().filter_map(parse_app).collect()),
            Err(e) => {
                eprintln!("store: list_mcp_apps failed for profile {profile}: {e}");
                None
            }
        }
    }

    /// Finds one app by id. The outer `None` means it could not be read.
    pub(crate) fn find_mcp_app(&mut self, id: &str) -> Option<Option<McpApp>> {
        if !app_id_ok(id) {
            return None;
        }
        let result = self.with_assist_meta(|conn| {
            conn.prepare_cached(&format!(
                "SELECT {APP_COLUMNS} FROM mcp_server_apps WHERE id = ?1"
            ))?
            .query_row([id], read_app_row)
            .optional()
        })?;
        match result {
            Ok(row) => Some(row.and_then(parse_app)),
            Err(e) => {
                eprintln!("store: find_mcp_app failed: {e}");
                None
            }
        }
    }

    /// Inserts or updates an app by id. `Some(false)` when a new row is
    /// refused because the profile is full or the id belongs to another profile.
    pub(crate) fn put_mcp_app(&mut self, app: &McpApp) -> Option<bool> {
        if !self.mcp_server_available(app.profile) || !app_ok(app) {
            return None;
        }
        let owner = app.profile.to_string();
        let result = self.with_assist_meta(|conn| -> rusqlite::Result<bool> {
            let tx = conn.unchecked_transaction()?;
            let existing: Option<String> = tx
                .prepare_cached("SELECT profile_id FROM mcp_server_apps WHERE id = ?1")?
                .query_row([&app.id], |r| r.get(0))
                .optional()?;
            match existing {
                Some(existing_owner) if existing_owner != owner => return Ok(false),
                Some(_) => {
                    tx.prepare_cached(
                        "UPDATE mcp_server_apps
                         SET kind = ?2, label = ?3, key_check = ?4, mail = ?5, calendar = ?6,
                             browse = ?7, past = ?8, created_at = ?9, last_used_at = ?10
                         WHERE id = ?1",
                    )?
                    .execute(rusqlite::params![
                        app.id,
                        app.kind.as_str(),
                        app.label,
                        app.key_check,
                        app.mail.as_str(),
                        app.calendar.as_str(),
                        app.browse.as_str(),
                        app.past.as_str(),
                        app.created_at,
                        app.last_used_at
                    ])?;
                }
                None => {
                    let count: i64 = tx
                        .prepare_cached(
                            "SELECT COUNT(*) FROM mcp_server_apps WHERE profile_id = ?1",
                        )?
                        .query_row([&owner], |r| r.get(0))?;
                    if count >= MAX_MCP_APPS_PER_PROFILE as i64 {
                        return Ok(false);
                    }
                    tx.prepare_cached(&format!(
                        "INSERT INTO mcp_server_apps ({APP_COLUMNS})
                         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
                    ))?
                    .execute(rusqlite::params![
                        app.id,
                        owner,
                        app.kind.as_str(),
                        app.label,
                        app.key_check,
                        app.mail.as_str(),
                        app.calendar.as_str(),
                        app.browse.as_str(),
                        app.past.as_str(),
                        app.created_at,
                        app.last_used_at
                    ])?;
                }
            }
            tx.commit()?;
            Ok(true)
        })?;
        match result {
            Ok(stored) => Some(stored),
            Err(e) => {
                eprintln!("store: put_mcp_app failed for profile {}: {e}", app.profile);
                None
            }
        }
    }

    pub(crate) fn set_mcp_app_rights(
        &mut self,
        profile: ProfileId,
        id: &str,
        mail: McpRight,
        calendar: McpRight,
        browse: McpRight,
    ) -> Option<bool> {
        if !self.mcp_server_available(profile) || !app_id_ok(id) {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| {
            conn.prepare_cached(
                "UPDATE mcp_server_apps SET mail = ?3, calendar = ?4, browse = ?5
                 WHERE profile_id = ?1 AND id = ?2",
            )?
            .execute(rusqlite::params![
                owner,
                id,
                mail.as_str(),
                calendar.as_str(),
                browse.as_str()
            ])
        })?;
        match result {
            Ok(changed) => Some(changed > 0),
            Err(e) => {
                eprintln!("store: set_mcp_app_rights failed for profile {profile}: {e}");
                None
            }
        }
    }

    pub(crate) fn set_mcp_app_past(
        &mut self,
        profile: ProfileId,
        id: &str,
        past: McpPast,
    ) -> Option<bool> {
        if !self.mcp_server_available(profile) || !app_id_ok(id) {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| {
            conn.prepare_cached(
                "UPDATE mcp_server_apps SET past = ?3 WHERE profile_id = ?1 AND id = ?2",
            )?
            .execute(rusqlite::params![owner, id, past.as_str()])
        })?;
        match result {
            Ok(changed) => Some(changed > 0),
            Err(e) => {
                eprintln!("store: set_mcp_app_past failed for profile {profile}: {e}");
                None
            }
        }
    }

    pub(crate) fn touch_mcp_app(&mut self, profile: ProfileId, id: &str, at: i64) -> Option<bool> {
        if !self.mcp_server_available(profile) || !app_id_ok(id) || at < 0 {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| {
            conn.prepare_cached(
                "UPDATE mcp_server_apps SET last_used_at = ?3 WHERE profile_id = ?1 AND id = ?2",
            )?
            .execute(rusqlite::params![owner, id, at])
        })?;
        match result {
            Ok(changed) => Some(changed > 0),
            Err(e) => {
                eprintln!("store: touch_mcp_app failed for profile {profile}: {e}");
                None
            }
        }
    }

    /// Removes one app. Its activity rows stay in the log.
    pub(crate) fn remove_mcp_app(&mut self, profile: ProfileId, id: &str) -> Option<bool> {
        if !self.mcp_server_available(profile) || !app_id_ok(id) {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| {
            conn.prepare_cached("DELETE FROM mcp_server_apps WHERE profile_id = ?1 AND id = ?2")?
                .execute(rusqlite::params![owner, id])
        })?;
        match result {
            Ok(changed) => Some(changed > 0),
            Err(e) => {
                eprintln!("store: remove_mcp_app failed for profile {profile}: {e}");
                None
            }
        }
    }

    /// Appends one activity entry and drops the oldest rows of the profile
    /// above `MAX_MCP_ACTIVITY_PER_PROFILE`. Returns the new row id.
    pub(crate) fn add_mcp_activity(&mut self, entry: &McpActivity) -> Option<i64> {
        if !self.mcp_server_available(entry.profile) || !activity_ok(entry) {
            return None;
        }
        let owner = entry.profile.to_string();
        let result = self.with_assist_meta(|conn| -> rusqlite::Result<i64> {
            let tx = conn.unchecked_transaction()?;
            tx.prepare_cached(
                "INSERT INTO mcp_server_activity
                     (profile_id, at, app_id, area, tool, risk, result, duration_ms, undo)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?
            .execute(rusqlite::params![
                owner,
                entry.at,
                entry.app_id,
                entry.area,
                entry.tool,
                entry.risk,
                entry.result,
                entry.duration_ms,
                entry.undo
            ])?;
            let id = tx.last_insert_rowid();
            tx.prepare_cached(
                "DELETE FROM mcp_server_activity
                 WHERE profile_id = ?1
                   AND id NOT IN (
                       SELECT id FROM mcp_server_activity
                       WHERE profile_id = ?1
                       ORDER BY id DESC
                       LIMIT ?2
                   )",
            )?
            .execute(rusqlite::params![
                owner,
                MAX_MCP_ACTIVITY_PER_PROFILE as i64
            ])?;
            tx.commit()?;
            Ok(id)
        })?;
        match result {
            Ok(id) => Some(id),
            Err(e) => {
                eprintln!(
                    "store: add_mcp_activity failed for profile {}: {e}",
                    entry.profile
                );
                None
            }
        }
    }

    /// Lists activity newest first; `limit` is clamped to 1..=200.
    pub(crate) fn list_mcp_activity(
        &mut self,
        profile: ProfileId,
        limit: usize,
    ) -> Option<Vec<McpActivity>> {
        if !self.mcp_server_available(profile) {
            return None;
        }
        let owner = profile.to_string();
        let limit = limit.clamp(1, MAX_MCP_ACTIVITY_LIST_LIMIT) as i64;
        let result = self.with_assist_meta(|conn| -> rusqlite::Result<Vec<_>> {
            conn.prepare_cached(
                "SELECT id, profile_id, at, app_id, area, tool, risk, result, duration_ms, undo
                 FROM mcp_server_activity
                 WHERE profile_id = ?1
                 ORDER BY at DESC, id DESC
                 LIMIT ?2",
            )?
            .query_map(rusqlite::params![owner, limit], |row| {
                Ok((
                    row.get(0)?,
                    row.get(1)?,
                    row.get(2)?,
                    row.get(3)?,
                    row.get(4)?,
                    row.get(5)?,
                    row.get(6)?,
                    row.get(7)?,
                    row.get(8)?,
                    row.get(9)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<ActivityRow>>>()
        })?;
        match result {
            Ok(rows) => Some(rows.into_iter().filter_map(parse_activity).collect()),
            Err(e) => {
                eprintln!("store: list_mcp_activity failed for profile {profile}: {e}");
                None
            }
        }
    }

    /// Returns the undo text of one entry and clears it in the same
    /// transaction, so it runs once. The outer `None` means it could not be read.
    pub(crate) fn take_mcp_undo(&mut self, profile: ProfileId, id: i64) -> Option<Option<String>> {
        if !self.mcp_server_available(profile) || id <= 0 {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| -> rusqlite::Result<Option<String>> {
            let tx = conn.unchecked_transaction()?;
            let undo: Option<String> = tx
                .prepare_cached(
                    "SELECT undo FROM mcp_server_activity WHERE profile_id = ?1 AND id = ?2",
                )?
                .query_row(rusqlite::params![owner, id], |r| r.get(0))
                .optional()?
                .flatten();
            if undo.is_some() {
                tx.prepare_cached(
                    "UPDATE mcp_server_activity SET undo = NULL WHERE profile_id = ?1 AND id = ?2",
                )?
                .execute(rusqlite::params![owner, id])?;
            }
            tx.commit()?;
            Ok(undo)
        })?;
        match result {
            Ok(undo) => Some(undo),
            Err(e) => {
                eprintln!("store: take_mcp_undo failed for profile {profile}: {e}");
                None
            }
        }
    }

    pub(crate) fn clear_mcp_activity(&mut self, profile: ProfileId) -> Option<bool> {
        if !self.mcp_server_available(profile) {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| {
            conn.prepare_cached("DELETE FROM mcp_server_activity WHERE profile_id = ?1")?
                .execute([owner])
        })?;
        match result {
            Ok(_) => Some(true),
            Err(e) => {
                eprintln!("store: clear_mcp_activity failed for profile {profile}: {e}");
                None
            }
        }
    }

    /// Removes every connected app and activity row of a deleted profile.
    pub(super) fn purge_profile_mcp_server(&mut self, profile: ProfileId) {
        let owner = profile.to_string();
        let purged = self.with_assist_meta(|conn| -> rusqlite::Result<()> {
            let tx = conn.unchecked_transaction()?;
            tx.prepare_cached("DELETE FROM mcp_server_apps WHERE profile_id = ?1")?
                .execute([&owner])?;
            tx.prepare_cached("DELETE FROM mcp_server_activity WHERE profile_id = ?1")?
                .execute([&owner])?;
            tx.commit()
        });
        if !matches!(purged, Some(Ok(_))) {
            eprintln!("store: purging connected apps failed for deleted profile {profile}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registered_hub() -> (Hub, ProfileId) {
        let mut hub = Hub::in_memory().unwrap();
        let profile = ProfileId::from(1);
        hub.registry.insert(profile);
        (hub, profile)
    }

    fn app(profile: ProfileId, n: u32, created_at: i64) -> McpApp {
        McpApp {
            id: format!("{n:024x}"),
            profile,
            kind: McpAppKind::ClaudeCode,
            label: format!("App {n}"),
            key_check: "0123456789abcdef".to_string(),
            mail: McpRight::Off,
            calendar: McpRight::Off,
            browse: McpRight::Off,
            past: McpPast::Ask,
            created_at,
            last_used_at: None,
        }
    }

    fn activity(profile: ProfileId, app_id: &str, at: i64, undo: Option<&str>) -> McpActivity {
        McpActivity {
            id: 0,
            profile,
            at,
            app_id: app_id.to_string(),
            area: "mail".to_string(),
            tool: "mail_list".to_string(),
            risk: "read".to_string(),
            result: "ok".to_string(),
            duration_ms: 12,
            undo: undo.map(str::to_string),
        }
    }

    fn count(hub: &mut Hub, table: &str, profile: ProfileId) -> i64 {
        let owner = profile.to_string();
        hub.with_assist_meta(|conn| {
            conn.query_row(
                &format!("SELECT COUNT(*) FROM {table} WHERE profile_id = ?1"),
                [owner],
                |r| r.get(0),
            )
            .unwrap()
        })
        .unwrap()
    }

    #[test]
    fn apps_round_trip_rights_touch_and_remove() {
        let (mut hub, profile) = registered_hub();
        let first = app(profile, 1, 1000);
        let second = app(profile, 2, 2000);
        assert_eq!(hub.put_mcp_app(&first), Some(true));
        assert_eq!(hub.put_mcp_app(&second), Some(true));

        let list = hub.list_mcp_apps(profile).unwrap();
        assert_eq!(list, vec![second.clone(), first.clone()]);
        assert_eq!(hub.find_mcp_app(&first.id), Some(Some(first.clone())));
        assert_eq!(hub.find_mcp_app(&format!("{:024x}", 99)), Some(None));

        assert_eq!(
            hub.set_mcp_app_rights(
                profile,
                &first.id,
                McpRight::Read,
                McpRight::Off,
                McpRight::Change
            ),
            Some(true)
        );
        assert_eq!(hub.touch_mcp_app(profile, &first.id, 5000), Some(true));
        let found = hub.find_mcp_app(&first.id).unwrap().unwrap();
        assert_eq!(found.mail, McpRight::Read);
        assert_eq!(found.calendar, McpRight::Off);
        assert_eq!(found.browse, McpRight::Change);
        assert_eq!(found.last_used_at, Some(5000));

        let mut renamed = found.clone();
        renamed.label = "Renamed".to_string();
        assert_eq!(hub.put_mcp_app(&renamed), Some(true));
        assert_eq!(hub.list_mcp_apps(profile).unwrap().len(), 2);
        assert_eq!(
            hub.find_mcp_app(&first.id).unwrap().unwrap().label,
            "Renamed"
        );

        assert_eq!(hub.remove_mcp_app(profile, &first.id), Some(true));
        assert_eq!(hub.remove_mcp_app(profile, &first.id), Some(false));
        assert_eq!(hub.list_mcp_apps(profile).unwrap(), vec![second]);
    }

    #[test]
    fn history_permission_is_stored_per_app_and_changes_only_its_own_app() {
        let (mut hub, profile) = registered_hub();
        let first = app(profile, 1, 1000);
        let second = app(profile, 2, 2000);
        assert_eq!(hub.put_mcp_app(&first), Some(true));
        assert_eq!(hub.put_mcp_app(&second), Some(true));
        assert_eq!(
            hub.find_mcp_app(&first.id).unwrap().unwrap().past,
            McpPast::Ask
        );

        assert_eq!(
            hub.set_mcp_app_past(profile, &first.id, McpPast::Allowed),
            Some(true)
        );
        assert_eq!(
            hub.find_mcp_app(&first.id).unwrap().unwrap().past,
            McpPast::Allowed
        );
        assert_eq!(
            hub.find_mcp_app(&second.id).unwrap().unwrap().past,
            McpPast::Ask
        );

        // An unknown id, or another profile's app, changes nothing.
        let missing = format!("{:024x}", 99);
        assert_eq!(
            hub.set_mcp_app_past(profile, &missing, McpPast::Off),
            Some(false)
        );
        let other = ProfileId::from(2);
        hub.registry.insert(other);
        assert_eq!(
            hub.set_mcp_app_past(other, &first.id, McpPast::Off),
            Some(false)
        );
        assert_eq!(
            hub.find_mcp_app(&first.id).unwrap().unwrap().past,
            McpPast::Allowed
        );
        // A malformed id is refused without touching the database.
        assert_eq!(hub.set_mcp_app_past(profile, "nope", McpPast::Off), None);
    }

    #[test]
    fn the_eleventh_new_app_is_refused() {
        let (mut hub, profile) = registered_hub();
        for n in 0..MAX_MCP_APPS_PER_PROFILE as u32 {
            assert_eq!(hub.put_mcp_app(&app(profile, n, n as i64)), Some(true));
        }
        let extra = app(profile, 100, 100);
        assert_eq!(hub.put_mcp_app(&extra), Some(false));
        assert_eq!(hub.find_mcp_app(&extra.id), Some(None));
        // An existing app can still be updated while the profile is full.
        let mut again = app(profile, 3, 3);
        again.label = "Again".to_string();
        assert_eq!(hub.put_mcp_app(&again), Some(true));
        assert_eq!(
            hub.list_mcp_apps(profile).unwrap().len(),
            MAX_MCP_APPS_PER_PROFILE
        );
        // Another profile's app id is never taken over.
        let other = ProfileId::from(2);
        hub.registry.insert(other);
        let mut stolen = app(other, 3, 3);
        stolen.label = "Stolen".to_string();
        assert_eq!(hub.put_mcp_app(&stolen), Some(false));
        assert_eq!(hub.find_mcp_app(&again.id).unwrap().unwrap().label, "Again");
    }

    #[test]
    fn activity_keeps_the_newest_2000_and_lists_newest_first() {
        let (mut hub, profile) = registered_hub();
        let app_id = format!("{:024x}", 1);
        for i in 0..(MAX_MCP_ACTIVITY_PER_PROFILE + 5) {
            assert!(hub
                .add_mcp_activity(&activity(profile, &app_id, i as i64, None))
                .is_some());
        }
        assert_eq!(
            count(&mut hub, "mcp_server_activity", profile),
            MAX_MCP_ACTIVITY_PER_PROFILE as i64
        );
        let list = hub.list_mcp_activity(profile, 1000).unwrap();
        assert_eq!(list.len(), 200);
        assert_eq!(list[0].at, (MAX_MCP_ACTIVITY_PER_PROFILE + 4) as i64);
        let oldest_kept = hub.with_assist_meta(|conn| {
            conn.query_row("SELECT MIN(at) FROM mcp_server_activity", [], |r| {
                r.get::<_, i64>(0)
            })
            .unwrap()
        });
        assert_eq!(oldest_kept, Some(5));
        assert_eq!(hub.list_mcp_activity(profile, 0).unwrap().len(), 1);
    }

    #[test]
    fn undo_is_taken_once() {
        let (mut hub, profile) = registered_hub();
        let app_id = format!("{:024x}", 1);
        let id = hub
            .add_mcp_activity(&activity(profile, &app_id, 10, Some("mail_move:abc")))
            .unwrap();
        assert_eq!(
            hub.take_mcp_undo(profile, id),
            Some(Some("mail_move:abc".to_string()))
        );
        assert_eq!(hub.take_mcp_undo(profile, id), Some(None));
        assert_eq!(hub.take_mcp_undo(profile, id + 100), Some(None));
        assert_eq!(hub.list_mcp_activity(profile, 10).unwrap()[0].undo, None);
        assert_eq!(hub.clear_mcp_activity(profile), Some(true));
        assert!(hub.list_mcp_activity(profile, 10).unwrap().is_empty());
    }

    #[test]
    fn invalid_input_is_refused_without_touching_the_database() {
        let (mut hub, profile) = registered_hub();
        let mut bad_id = app(profile, 1, 0);
        bad_id.id = "ABCDEF0123456789abcdef01".to_string();
        assert_eq!(hub.put_mcp_app(&bad_id), None);
        let mut short_id = app(profile, 1, 0);
        short_id.id = "abc".to_string();
        assert_eq!(hub.put_mcp_app(&short_id), None);
        let mut bad_label = app(profile, 1, 0);
        bad_label.label = "two\nlines".to_string();
        assert_eq!(hub.put_mcp_app(&bad_label), None);
        let mut bad_key = app(profile, 1, 0);
        bad_key.key_check = "short".to_string();
        assert_eq!(hub.put_mcp_app(&bad_key), None);
        assert_eq!(hub.find_mcp_app("nope"), None);
        assert_eq!(hub.list_mcp_apps(profile).unwrap().len(), 0);

        let app_id = format!("{:024x}", 1);
        let oversized = "x".repeat(MAX_MCP_UNDO_BYTES + 1);
        assert_eq!(
            hub.add_mcp_activity(&activity(profile, &app_id, 1, Some(&oversized))),
            None
        );
        assert_eq!(
            hub.add_mcp_activity(&activity(profile, "short", 1, None)),
            None
        );
        let mut bad_code = activity(profile, &app_id, 1, None);
        bad_code.tool = "Bad Tool".to_string();
        assert_eq!(hub.add_mcp_activity(&bad_code), None);
        assert_eq!(count(&mut hub, "mcp_server_activity", profile), 0);

        // An unregistered profile reads and writes nothing.
        let unknown = ProfileId::from(9);
        assert_eq!(hub.list_mcp_apps(unknown), None);
        assert_eq!(hub.put_mcp_app(&app(unknown, 1, 0)), None);
    }

    #[test]
    fn purging_a_profile_removes_only_its_rows() {
        let (mut hub, profile) = registered_hub();
        let other = ProfileId::from(2);
        hub.registry.insert(other);
        let mine = app(profile, 50, 2);
        let theirs = app(other, 51, 2);
        assert_eq!(hub.put_mcp_app(&mine), Some(true));
        assert_eq!(hub.put_mcp_app(&theirs), Some(true));
        for (p, a) in [(profile, &mine), (other, &theirs)] {
            hub.add_mcp_activity(&activity(p, &a.id, 1, None)).unwrap();
        }

        hub.purge_profile_mcp_server(profile);

        assert_eq!(count(&mut hub, "mcp_server_apps", profile), 0);
        assert_eq!(count(&mut hub, "mcp_server_activity", profile), 0);
        assert_eq!(count(&mut hub, "mcp_server_apps", other), 1);
        assert_eq!(count(&mut hub, "mcp_server_activity", other), 1);
    }
}
