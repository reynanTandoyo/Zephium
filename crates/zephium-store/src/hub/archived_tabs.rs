//! Fork (T-954): auto-archived idle tabs in `fork.sqlite` (`archived_tabs`,
//! `FORK_META` v14), keyed by profile, with FTS5 search over title and URL.
//! Capped at `MAX_ARCHIVED_TABS_PER_PROFILE` (2000) per profile; oldest dropped.

use super::*;

use zephium_core::archive::{
    sanitize_title, ArchivedTabRecord, MAX_ARCHIVED_TABS_PER_PROFILE, MAX_ARCHIVE_LIST_LIMIT,
    MAX_ARCHIVE_QUERY_BYTES, MAX_ARCHIVE_URL_BYTES,
};

fn build_fts_query(raw: &str) -> Option<String> {
    let mut terms = Vec::new();
    for token in raw.split_whitespace() {
        let cleaned: String = token
            .chars()
            .filter(|c| !c.is_control() && *c != '"' && *c != '*')
            .collect();
        if !cleaned.is_empty() {
            terms.push(format!("\"{cleaned}\"*"));
        }
    }
    if terms.is_empty() {
        None
    } else {
        Some(terms.join(" AND "))
    }
}

fn parse_record(
    id: i64,
    profile_id: &str,
    space_id: &str,
    url: String,
    title: String,
    archived_at: i64,
) -> Option<ArchivedTabRecord> {
    let profile = ProfileId::parse(profile_id)?;
    let space = SpaceId::parse(space_id)?;
    Some(ArchivedTabRecord {
        id,
        profile,
        space,
        url,
        title,
        archived_at,
    })
}

impl Hub {
    fn archived_tabs_available(&self, profile: ProfileId) -> bool {
        self.registry.contains(&profile) && self.recovery_required.is_none()
    }

    pub(crate) fn add_archived_tab(
        &mut self,
        profile: ProfileId,
        space: SpaceId,
        url: &str,
        title: &str,
        archived_at: i64,
    ) -> Option<i64> {
        if !self.archived_tabs_available(profile)
            || url.is_empty()
            || url.len() > MAX_ARCHIVE_URL_BYTES
            || url.as_bytes().contains(&0)
            || archived_at < 0
        {
            return None;
        }
        let owner = profile.to_string();
        let space_str = space.to_string();
        let clean_title = sanitize_title(title);
        let result = self.with_assist_meta(|conn| -> rusqlite::Result<i64> {
            let tx = conn.unchecked_transaction()?;
            tx.prepare_cached(
                "INSERT INTO archived_tabs (profile_id, space_id, url, title, archived_at)
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )?
            .execute(rusqlite::params![
                owner,
                space_str,
                url,
                clean_title,
                archived_at
            ])?;
            let row_id = tx.last_insert_rowid();
            tx.prepare_cached(
                "DELETE FROM archived_tabs
                 WHERE profile_id = ?1
                   AND id NOT IN (
                       SELECT id FROM archived_tabs
                       WHERE profile_id = ?1
                       ORDER BY archived_at DESC, id DESC
                       LIMIT ?2
                   )",
            )?
            .execute(rusqlite::params![
                owner,
                MAX_ARCHIVED_TABS_PER_PROFILE as i64
            ])?;
            tx.commit()?;
            Ok(row_id)
        });
        match result {
            Some(Ok(id)) => Some(id),
            Some(Err(e)) => {
                eprintln!("store: add_archived_tab failed for profile {profile}: {e}");
                None
            }
            None => None,
        }
    }

    pub(crate) fn list_archived_tabs(
        &mut self,
        profile: ProfileId,
        query: &str,
        limit: u16,
    ) -> Option<Vec<ArchivedTabRecord>> {
        if !self.archived_tabs_available(profile) || query.len() > MAX_ARCHIVE_QUERY_BYTES {
            return None;
        }
        let owner = profile.to_string();
        let capped = i64::from(limit.clamp(1, MAX_ARCHIVE_LIST_LIMIT));
        let fts_query = build_fts_query(query);
        let result = self.with_assist_meta(|conn| -> rusqlite::Result<Vec<_>> {
            if let Some(ref fts) = fts_query {
                conn.prepare_cached(
                    "SELECT a.id, a.profile_id, a.space_id, a.url, a.title, a.archived_at
                     FROM archived_tabs a
                     INNER JOIN archived_tabs_fts f ON f.rowid = a.id
                     WHERE a.profile_id = ?1 AND archived_tabs_fts MATCH ?2
                     ORDER BY a.archived_at DESC, a.id DESC
                     LIMIT ?3",
                )?
                .query_map(rusqlite::params![owner, fts, capped], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                    ))
                })?
                .collect()
            } else {
                conn.prepare_cached(
                    "SELECT id, profile_id, space_id, url, title, archived_at
                     FROM archived_tabs
                     WHERE profile_id = ?1
                     ORDER BY archived_at DESC, id DESC
                     LIMIT ?2",
                )?
                .query_map(rusqlite::params![owner, capped], |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, i64>(5)?,
                    ))
                })?
                .collect()
            }
        })?;
        match result {
            Ok(rows) => Some(
                rows.into_iter()
                    .filter_map(|(id, p, s, url, title, archived_at)| {
                        parse_record(id, &p, &s, url, title, archived_at)
                    })
                    .collect(),
            ),
            Err(e) => {
                eprintln!("store: list_archived_tabs failed for profile {profile}: {e}");
                None
            }
        }
    }

    pub(crate) fn get_archived_tab(
        &mut self,
        profile: ProfileId,
        id: i64,
    ) -> Option<ArchivedTabRecord> {
        if !self.archived_tabs_available(profile) || id <= 0 {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| -> rusqlite::Result<Option<_>> {
            conn.prepare_cached(
                "SELECT id, profile_id, space_id, url, title, archived_at
                 FROM archived_tabs
                 WHERE profile_id = ?1 AND id = ?2",
            )?
            .query_row(rusqlite::params![owner, id], |row| {
                Ok((
                    row.get::<_, i64>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                    row.get::<_, i64>(5)?,
                ))
            })
            .optional()
        })?;
        match result {
            Ok(Some((id, p, s, url, title, archived_at))) => {
                parse_record(id, &p, &s, url, title, archived_at)
            }
            Ok(None) => None,
            Err(e) => {
                eprintln!("store: get_archived_tab failed for profile {profile}: {e}");
                None
            }
        }
    }

    pub(crate) fn remove_archived_tab(&mut self, profile: ProfileId, id: i64) -> Option<bool> {
        if !self.archived_tabs_available(profile) || id <= 0 {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| {
            conn.prepare_cached("DELETE FROM archived_tabs WHERE profile_id = ?1 AND id = ?2")?
                .execute(rusqlite::params![owner, id])
        })?;
        match result {
            Ok(changed) => Some(changed > 0),
            Err(e) => {
                eprintln!("store: remove_archived_tab failed for profile {profile}: {e}");
                None
            }
        }
    }

    pub(crate) fn clear_archived_tabs(&mut self, profile: ProfileId) -> Option<bool> {
        if !self.archived_tabs_available(profile) {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| {
            conn.prepare_cached("DELETE FROM archived_tabs WHERE profile_id = ?1")?
                .execute([owner])
        })?;
        match result {
            Ok(_) => Some(true),
            Err(e) => {
                eprintln!("store: clear_archived_tabs failed for profile {profile}: {e}");
                None
            }
        }
    }

    /// Removes every archived tab of a deleted profile.
    pub(super) fn purge_profile_archived_tabs(&mut self, profile: ProfileId) {
        let owner = profile.to_string();
        let purged = self.with_assist_meta(|conn| {
            conn.prepare_cached("DELETE FROM archived_tabs WHERE profile_id = ?1")?
                .execute([owner])
        });
        if !matches!(purged, Some(Ok(_))) {
            eprintln!("store: purging archived tabs failed for deleted profile {profile}");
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

    #[test]
    fn archive_round_trip_search_and_isolation() {
        let (mut hub, profile) = registered_hub();
        let other = ProfileId::from(2);
        hub.registry.insert(other);
        let space = SpaceId::from(10);

        let id1 = hub
            .add_archived_tab(
                profile,
                space,
                "https://rust-lang.org/learn",
                "Learn Rust",
                1000,
            )
            .unwrap();
        let id2 = hub
            .add_archived_tab(
                profile,
                space,
                "https://svelte.dev/docs",
                "Svelte Docs",
                2000,
            )
            .unwrap();

        let all = hub.list_archived_tabs(profile, "", 50).unwrap();
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].id, id2);
        assert_eq!(all[1].id, id1);

        // Other profile sees nothing.
        assert_eq!(hub.list_archived_tabs(other, "", 50).unwrap().len(), 0);

        // FTS search on title and URL.
        let rust = hub.list_archived_tabs(profile, "rust", 50).unwrap();
        assert_eq!(rust.len(), 1);
        assert_eq!(rust[0].id, id1);

        let svelte = hub.list_archived_tabs(profile, "svelte.dev", 50).unwrap();
        assert_eq!(svelte.len(), 1);
        assert_eq!(svelte[0].id, id2);

        // Get and remove.
        assert_eq!(
            hub.get_archived_tab(profile, id1).unwrap().title,
            "Learn Rust"
        );
        assert!(hub.remove_archived_tab(profile, id1).unwrap());
        assert!(hub.get_archived_tab(profile, id1).is_none());
        assert_eq!(hub.list_archived_tabs(profile, "", 50).unwrap().len(), 1);

        // Clear.
        assert!(hub.clear_archived_tabs(profile).unwrap());
        assert_eq!(hub.list_archived_tabs(profile, "", 50).unwrap().len(), 0);
    }

    #[test]
    fn archive_enforces_cap_dropping_oldest() {
        let (mut hub, profile) = registered_hub();
        let space = SpaceId::from(1);
        for i in 0..(MAX_ARCHIVED_TABS_PER_PROFILE + 5) {
            hub.add_archived_tab(
                profile,
                space,
                &format!("https://example.com/{i}"),
                &format!("Tab {i}"),
                i as i64,
            )
            .unwrap();
        }
        let count: i64 = hub
            .with_assist_meta(|conn| {
                conn.query_row(
                    "SELECT count(*) FROM archived_tabs WHERE profile_id = ?1",
                    [profile.to_string()],
                    |r| r.get(0),
                )
            })
            .unwrap()
            .unwrap();
        assert_eq!(count as usize, MAX_ARCHIVED_TABS_PER_PROFILE);
        // Oldest (0..5) were dropped; newest is present.
        let latest = hub.list_archived_tabs(profile, "", 1).unwrap();
        assert_eq!(
            latest[0].title,
            format!("Tab {}", MAX_ARCHIVED_TABS_PER_PROFILE + 4)
        );
    }
}
