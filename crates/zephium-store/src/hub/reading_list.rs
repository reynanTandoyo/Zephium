//! Fork (T-953): reading list items in `fork.sqlite` (`reading_list`,
//! `FORK_META` v15), keyed by profile and capped at 1000 per profile.

use super::*;

use zephium_core::reading_list::{
    sanitize_title, ReadingListItem, MAX_READING_LIST_ITEMS_PER_PROFILE, MAX_READING_LIST_URL_BYTES,
};

fn parse_item(
    id: i64,
    profile_id: &str,
    url: String,
    title: String,
    added_at: i64,
    read_at: Option<i64>,
) -> Option<ReadingListItem> {
    let profile = ProfileId::parse(profile_id)?;
    Some(ReadingListItem {
        id,
        profile,
        url,
        title,
        added_at,
        read_at,
    })
}

impl Hub {
    fn reading_list_available(&self, profile: ProfileId) -> bool {
        self.registry.contains(&profile) && self.recovery_required.is_none()
    }

    pub(crate) fn list_reading_list(&mut self, profile: ProfileId) -> Option<Vec<ReadingListItem>> {
        if !self.reading_list_available(profile) {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| -> rusqlite::Result<Vec<_>> {
            conn.prepare_cached(
                "SELECT id, profile_id, url, title, added_at, read_at
                 FROM reading_list
                 WHERE profile_id = ?1
                 ORDER BY added_at DESC, id DESC
                 LIMIT ?2",
            )?
            .query_map(
                rusqlite::params![owner, MAX_READING_LIST_ITEMS_PER_PROFILE as i64],
                |row| {
                    Ok((
                        row.get::<_, i64>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, Option<i64>>(5)?,
                    ))
                },
            )?
            .collect()
        })?;
        match result {
            Ok(rows) => Some(
                rows.into_iter()
                    .filter_map(|(id, p, url, title, added_at, read_at)| {
                        parse_item(id, &p, url, title, added_at, read_at)
                    })
                    .collect(),
            ),
            Err(e) => {
                eprintln!("store: list_reading_list failed for profile {profile}: {e}");
                None
            }
        }
    }

    pub(crate) fn add_reading_list_item(
        &mut self,
        profile: ProfileId,
        url: &str,
        title: &str,
        added_at: i64,
    ) -> Option<ReadingListItem> {
        if !self.reading_list_available(profile)
            || url.is_empty()
            || url.len() > MAX_READING_LIST_URL_BYTES
            || url.as_bytes().contains(&0)
            || added_at < 0
        {
            return None;
        }
        let owner = profile.to_string();
        let clean_title = sanitize_title(title);
        let result = self.with_assist_meta(|conn| -> rusqlite::Result<_> {
            let tx = conn.unchecked_transaction()?;
            tx.prepare_cached(
                "INSERT INTO reading_list (profile_id, url, title, added_at, read_at)
                 VALUES (?1, ?2, ?3, ?4, NULL)
                 ON CONFLICT(profile_id, url)
                 DO UPDATE SET title = excluded.title, added_at = excluded.added_at, read_at = NULL",
            )?
            .execute(rusqlite::params![owner, url, clean_title, added_at])?;
            let row = tx
                .prepare_cached(
                    "SELECT id, profile_id, url, title, added_at, read_at
                     FROM reading_list
                     WHERE profile_id = ?1 AND url = ?2",
                )?
                .query_row(rusqlite::params![owner, url], |r| {
                    Ok((
                        r.get::<_, i64>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, i64>(4)?,
                        r.get::<_, Option<i64>>(5)?,
                    ))
                })?;
            tx.prepare_cached(
                "DELETE FROM reading_list
                 WHERE profile_id = ?1
                   AND id NOT IN (
                       SELECT id FROM reading_list
                       WHERE profile_id = ?1
                       ORDER BY added_at DESC, id DESC
                       LIMIT ?2
                   )",
            )?
            .execute(rusqlite::params![
                owner,
                MAX_READING_LIST_ITEMS_PER_PROFILE as i64
            ])?;
            tx.commit()?;
            Ok(row)
        });
        match result {
            Some(Ok((id, p, u, t, a, r))) => parse_item(id, &p, u, t, a, r),
            Some(Err(e)) => {
                eprintln!("store: add_reading_list_item failed for profile {profile}: {e}");
                None
            }
            None => None,
        }
    }

    pub(crate) fn mark_reading_list_item(
        &mut self,
        profile: ProfileId,
        id: i64,
        read_at: Option<i64>,
    ) -> Option<bool> {
        if !self.reading_list_available(profile) || id <= 0 || read_at.is_some_and(|t| t < 0) {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| {
            conn.prepare_cached(
                "UPDATE reading_list SET read_at = ?3 WHERE profile_id = ?1 AND id = ?2",
            )?
            .execute(rusqlite::params![owner, id, read_at])
        })?;
        match result {
            Ok(changed) => Some(changed > 0),
            Err(e) => {
                eprintln!("store: mark_reading_list_item failed for profile {profile}: {e}");
                None
            }
        }
    }

    pub(crate) fn remove_reading_list_item(&mut self, profile: ProfileId, id: i64) -> Option<bool> {
        if !self.reading_list_available(profile) || id <= 0 {
            return None;
        }
        let owner = profile.to_string();
        let result = self.with_assist_meta(|conn| {
            conn.prepare_cached("DELETE FROM reading_list WHERE profile_id = ?1 AND id = ?2")?
                .execute(rusqlite::params![owner, id])
        })?;
        match result {
            Ok(changed) => Some(changed > 0),
            Err(e) => {
                eprintln!("store: remove_reading_list_item failed for profile {profile}: {e}");
                None
            }
        }
    }

    /// Removes every reading list item of a deleted profile.
    pub(super) fn purge_profile_reading_list(&mut self, profile: ProfileId) {
        let owner = profile.to_string();
        let purged = self.with_assist_meta(|conn| {
            conn.prepare_cached("DELETE FROM reading_list WHERE profile_id = ?1")?
                .execute([owner])
        });
        if !matches!(purged, Some(Ok(_))) {
            eprintln!("store: purging reading list failed for deleted profile {profile}");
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
    fn reading_list_round_trip_mark_and_isolation() {
        let (mut hub, profile) = registered_hub();
        let other = ProfileId::from(2);
        hub.registry.insert(other);

        let a = hub
            .add_reading_list_item(profile, "https://example.com/a", "Article A", 1000)
            .unwrap();
        let b = hub
            .add_reading_list_item(profile, "https://example.com/b", "Article B", 2000)
            .unwrap();
        assert!(a.read_at.is_none());

        let list = hub.list_reading_list(profile).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].id, b.id);
        assert_eq!(list[1].id, a.id);
        assert_eq!(hub.list_reading_list(other).unwrap().len(), 0);

        assert!(hub
            .mark_reading_list_item(profile, a.id, Some(3000))
            .unwrap());
        let list = hub.list_reading_list(profile).unwrap();
        assert_eq!(list[1].read_at, Some(3000));

        assert!(hub.mark_reading_list_item(profile, a.id, None).unwrap());
        let list = hub.list_reading_list(profile).unwrap();
        assert_eq!(list[1].read_at, None);

        assert!(hub.remove_reading_list_item(profile, a.id).unwrap());
        assert_eq!(hub.list_reading_list(profile).unwrap().len(), 1);
    }

    #[test]
    fn reading_list_enforces_cap_dropping_oldest() {
        let (mut hub, profile) = registered_hub();
        for i in 0..(MAX_READING_LIST_ITEMS_PER_PROFILE + 5) {
            hub.add_reading_list_item(
                profile,
                &format!("https://example.com/{i}"),
                &format!("Item {i}"),
                i as i64,
            )
            .unwrap();
        }
        let list = hub.list_reading_list(profile).unwrap();
        assert_eq!(list.len(), MAX_READING_LIST_ITEMS_PER_PROFILE);
        assert_eq!(
            list[0].title,
            format!("Item {}", MAX_READING_LIST_ITEMS_PER_PROFILE + 4)
        );
    }
}
