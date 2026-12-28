//! Google and Microsoft accounts in the calendar service: sign-in, listing,
//! sync and event changes. Provider specifics live in
//! [`crate::provider`]; this module applies what they return to the cache.

use super::*;
use crate::api::CalendarOAuthV1;
use crate::model::EventKind;
use crate::provider::{self, google, graph, Api, Item};
use zephium_oauth::flow::Grant;
use zephium_oauth::provider::{ClientConfig, Provider, Purpose};

/// Applies provider items to a calendar's resources. A resource is a series
/// master (with the overrides known so far) or a single event, keyed by the
/// provider's id; the cached text is regenerated from the model. Returns the
/// addresses written and the addresses removed.
fn apply_items(
    resources: &mut HashMap<String, CachedResource>,
    items: Vec<Item>,
    now: Timestamp,
) -> Result<(Vec<String>, Vec<String>)> {
    let mut changed: HashSet<String> = HashSet::new();
    let mut removed: HashSet<String> = HashSet::new();
    // Masters and removals first: an occurrence may arrive before its series.
    for item in &items {
        match item {
            Item::Event { href, etag, event } => {
                let mut event = event.clone();
                if event.is_recurring() {
                    if let Some(old) = resources
                        .get(href)
                        .and_then(|resource| resource.events.first())
                        .filter(|old| old.start == event.start)
                    {
                        // Exceptions arrive as their own items and are not
                        // repeated when only the series changes.
                        event.overrides = old.overrides.clone();
                        for date in &old.exdates {
                            if event.exdates.len() < ical::MAX_LIST
                                && !event
                                    .exdates
                                    .iter()
                                    .any(|known| recur::same_time(known, date))
                            {
                                event.exdates.push(date.clone());
                            }
                        }
                    }
                }
                let raw = ical::serialize_event(&event, now);
                resources.insert(
                    href.clone(),
                    CachedResource {
                        etag: etag.clone(),
                        events: vec![event],
                        raw: Some(raw),
                    },
                );
                removed.remove(href);
                changed.insert(href.clone());
            }
            Item::Gone { href } => {
                resources.remove(href);
                changed.remove(href);
                removed.insert(href.clone());
            }
            Item::Occurrence { .. } => {}
        }
    }
    for item in items {
        let Item::Occurrence {
            series,
            original,
            event,
        } = item
        else {
            continue;
        };
        let Some(resource) = resources.get_mut(&series) else {
            continue;
        };
        let Some(master) = resource.events.first_mut() else {
            continue;
        };
        master.overrides.retain(|existing| {
            !existing
                .recurrence_id
                .as_ref()
                .is_some_and(|id| recur::same_time(id, &original))
        });
        match event {
            Some(event) => {
                if master.overrides.len() < ical::MAX_LIST {
                    master.overrides.push(event);
                }
                master
                    .exdates
                    .retain(|date| !recur::same_time(date, &original));
            }
            None => {
                if master.exdates.len() < ical::MAX_LIST
                    && !master
                        .exdates
                        .iter()
                        .any(|date| recur::same_time(date, &original))
                {
                    master.exdates.push(original);
                }
            }
        }
        resource.raw = Some(ical::serialize_event(master, now));
        changed.insert(series);
    }
    if resources.len() > ical::MAX_EVENTS {
        return Err(CalendarError::Limit);
    }
    Ok((changed.into_iter().collect(), removed.into_iter().collect()))
}

/// Keeps the known place of each Microsoft date in its series: what comes for a
/// moved date can lack its original start and then carries its new one.
fn keep_places(resources: &HashMap<String, CachedResource>, items: &mut [Item]) {
    for item in items {
        let Item::Event { href, event, .. } = item else {
            continue;
        };
        let known = resources
            .get(href)
            .and_then(|resource| resource.events.first())
            .filter(|known| known.uid == event.uid && known.recurrence_id.is_some());
        if let (Some(known), true) = (known, event.recurrence_id.as_ref() == Some(&event.start)) {
            event.recurrence_id.clone_from(&known.recurrence_id);
        }
    }
}

/// The Microsoft series that lose a date with `items` but keep another one in
/// the cache. A deleted series looks like this when a date was moved before:
/// the server does not name that date among the changes (T-1438).
fn shrunk_series(resources: &HashMap<String, CachedResource>, items: &[Item]) -> HashSet<String> {
    let gone: HashSet<&str> = items
        .iter()
        .filter_map(|item| match item {
            Item::Gone { href } => Some(href.as_str()),
            _ => None,
        })
        .collect();
    let of_series = |href: &str| {
        let event = resources.get(href)?.events.first()?;
        event.recurrence_id.as_ref()?;
        Some(event.uid.clone())
    };
    let shrunk: HashSet<String> = gone.iter().filter_map(|href| of_series(href)).collect();
    resources
        .keys()
        .filter(|href| !gone.contains(href.as_str()))
        .filter_map(|href| of_series(href))
        .filter(|uid| shrunk.contains(uid))
        .collect()
}

/// A new sign-in fits an account that exists (T-779): it covers the calendar,
/// comes from the account's provider and, when both are known, the address
/// the provider named is the account's owner (letter case aside).
fn regrant_fits(account: &CalendarAccountV1, grant: &Grant) -> bool {
    let provider_fits = matches!(
        (account.kind, grant.config.provider),
        (CalendarAccountKindV1::Google, Provider::Google)
            | (CalendarAccountKindV1::Microsoft, Provider::Microsoft)
    );
    let owner_fits = match (&account.username, &grant.account_email) {
        (Some(owner), Some(signed_in)) => owner.trim().eq_ignore_ascii_case(signed_in.trim()),
        _ => true,
    };
    provider_fits && owner_fits && grant.purposes.contains(&Purpose::Calendar)
}

/// The tokens and OAuth client one account's requests need.
struct Session {
    tokens: Arc<dyn TokenSessions>,
    config: ClientConfig,
}

impl CalendarService {
    /// Gives the service the sign-in port that Google and Microsoft accounts
    /// need. Without it those accounts answer
    /// [`CalendarError::Unsupported`].
    #[must_use]
    pub fn with_oauth(mut self, tokens: Arc<dyn TokenSessions>) -> Self {
        self.tokens = Some(tokens);
        self
    }

    fn session(&self, account: &CalendarAccountV1) -> Result<Session> {
        Ok(Session {
            tokens: self.tokens.clone().ok_or(CalendarError::Unsupported)?,
            config: provider::client_config(account)?,
        })
    }

    async fn list_remote(
        &self,
        kind: CalendarAccountKindV1,
        api: &Api<'_>,
    ) -> Result<Vec<provider::RemoteCalendar>> {
        match kind {
            CalendarAccountKindV1::Google => google::calendars(api).await,
            CalendarAccountKindV1::Microsoft => graph::calendars(api).await,
            _ => Err(CalendarError::InvalidInput),
        }
    }

    /// Adds the Google or Microsoft account a completed sign-in belongs to.
    /// The grant must cover [`Purpose::Calendar`]; its refresh token goes to
    /// the vault under the new account's id. The calendars are listed from
    /// the provider; events load on the next sync. A failure signs the
    /// account out again, so nothing is left behind.
    pub async fn add_oauth_account(
        &self,
        grant: &Grant,
        name: Option<&str>,
    ) -> Result<CalendarAccountV1> {
        let tokens = self.tokens.clone().ok_or(CalendarError::Unsupported)?;
        grant.config.validate().map_err(provider::map_oauth)?;
        if !grant.purposes.contains(&Purpose::Calendar) {
            return Err(CalendarError::InvalidInput);
        }
        let (kind, root, default_name) = match grant.config.provider {
            Provider::Google => (
                CalendarAccountKindV1::Google,
                google::API_ROOT,
                "Google Calendar",
            ),
            Provider::Microsoft => (
                CalendarAccountKindV1::Microsoft,
                graph::API_ROOT,
                "Microsoft 365",
            ),
        };
        if self.lock().state.accounts.len() >= MAX_ACCOUNTS {
            return Err(CalendarError::InvalidInput);
        }
        let id = new_id();
        tokens
            .adopt(&id, grant)
            .await
            .map_err(provider::map_oauth)?;
        let outcome = self
            .finish_oauth_account(&id, kind, root, default_name, grant, name)
            .await;
        if outcome.is_err() {
            let _ = tokens.sign_out(&id).await;
        }
        outcome
    }

    /// Signs a Google or Microsoft account that exists in again with a new
    /// grant (T-779), for example after its refresh token expired. The grant
    /// must cover [`Purpose::Calendar`], come from the account's provider
    /// and, when the provider named the signed-in address, belong to the
    /// account's owner. Its refresh token replaces the old one in the vault;
    /// a client that changed is stored with the account. The refusal mark is
    /// cleared; events load on the next sync.
    pub async fn sign_in_again(
        &self,
        account_id: &str,
        grant: &Grant,
    ) -> Result<CalendarAccountV1> {
        let tokens = self.tokens.clone().ok_or(CalendarError::Unsupported)?;
        grant.config.validate().map_err(provider::map_oauth)?;
        let account = self
            .lock()
            .state
            .accounts
            .iter()
            .find(|account| account.id == account_id)
            .cloned()
            .ok_or(CalendarError::NotFound)?;
        if !regrant_fits(&account, grant) {
            return Err(CalendarError::InvalidInput);
        }
        tokens
            .adopt(account_id, grant)
            .await
            .map_err(provider::map_oauth)?;
        let oauth = CalendarOAuthV1 {
            client_id: grant.config.client_id.clone(),
            tenant: grant.config.tenant.clone(),
        };
        let updated = self.keep_client(account_id, oauth);
        if matches!(updated, Err(CalendarError::NotFound)) {
            // Removed while the sign-in ran: leave no token behind.
            let _ = tokens.sign_out(account_id).await;
        }
        let updated = updated?;
        self.clear_sign_in(account_id);
        Ok(updated)
    }

    /// Stores the client an account signed in with, when it changed.
    fn keep_client(&self, account_id: &str, oauth: CalendarOAuthV1) -> Result<CalendarAccountV1> {
        let mut inner = self.lock();
        let current = inner
            .state
            .accounts
            .iter()
            .find(|account| account.id == account_id)
            .cloned()
            .ok_or(CalendarError::NotFound)?;
        if current.oauth.as_ref() == Some(&oauth) {
            return Ok(current);
        }
        let mut next = inner.state.clone();
        let mut updated = current;
        updated.oauth = Some(oauth);
        for account in &mut next.accounts {
            if account.id == account_id {
                *account = updated.clone();
            }
        }
        self.persist(&next)?;
        inner.state = next;
        Ok(updated)
    }

    async fn finish_oauth_account(
        &self,
        id: &str,
        kind: CalendarAccountKindV1,
        root: &str,
        default_name: &str,
        grant: &Grant,
        name: Option<&str>,
    ) -> Result<CalendarAccountV1> {
        let tokens = self.tokens.clone().ok_or(CalendarError::Unsupported)?;
        let api = Api {
            http: self.http.as_ref(),
            tokens: &tokens,
            account_id: id,
            config: &grant.config,
        };
        let remote = self.list_remote(kind, &api).await?;
        if remote.is_empty() {
            return Err(CalendarError::NotFound);
        }
        let owner = remote.iter().find_map(|calendar| calendar.owner.clone());
        let account = CalendarAccountV1 {
            id: id.to_owned(),
            kind,
            name: name
                .map(|value| value.trim().chars().take(100).collect::<String>())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| default_name.to_owned()),
            server_url: root.to_owned(),
            username: owner.clone(),
            oauth: Some(CalendarOAuthV1 {
                client_id: grant.config.client_id.clone(),
                tenant: grant.config.tenant.clone(),
            }),
        };
        let mut inner = self.lock();
        let duplicate = inner.state.accounts.iter().any(|existing| {
            existing.kind == kind
                && existing.oauth.as_ref().map(|o| &o.client_id) == Some(&grant.config.client_id)
                && owner.is_some()
                && existing.username == owner
        });
        if duplicate
            || inner.state.accounts.len() >= MAX_ACCOUNTS
            || inner.state.calendars.len() + remote.len()
                > zephium_store::calendar_cache::MAX_CALENDARS
        {
            return Err(CalendarError::InvalidInput);
        }
        let mut next = inner.state.clone();
        next.accounts.push(account.clone());
        for (index, calendar) in remote.iter().enumerate() {
            next.calendars.push(CalendarV1 {
                id: new_id(),
                account_id: id.to_owned(),
                url: calendar.url.clone(),
                name: calendar.name.clone(),
                color: calendar
                    .color
                    .clone()
                    .or_else(|| Some(PALETTE[index % PALETTE.len()].to_owned())),
                read_only: calendar.read_only,
                visible: true,
            });
        }
        self.persist(&next)?;
        inner.state = next;
        Ok(account)
    }

    /// Removes an account like [`Self::remove_account`] and, for a Google or
    /// Microsoft account, signs it out: its refresh token leaves the vault.
    /// The grant itself stays valid at the provider until the person revokes
    /// it there.
    pub async fn remove_account_and_session(&self, account_id: &str) -> Result<()> {
        let oauth = self
            .lock()
            .state
            .accounts
            .iter()
            .any(|account| account.id == account_id && account.kind.is_oauth());
        self.remove_account(account_id)?;
        if oauth {
            if let Some(tokens) = &self.tokens {
                let _ = tokens.sign_out(account_id).await;
            }
        }
        Ok(())
    }

    // -- sync -----------------------------------------------------------------

    pub(super) async fn sync_oauth(
        &self,
        calendar: &CalendarV1,
        account: &CalendarAccountV1,
    ) -> Result<()> {
        let session = self.session(account)?;
        let api = Api {
            http: self.http.as_ref(),
            tokens: &session.tokens,
            account_id: &account.id,
            config: &session.config,
        };
        let known = {
            let inner = self.lock();
            inner
                .caches
                .get(&calendar.id)
                .filter(|cache| cache.synced_at.is_some())
                .and_then(|cache| cache.sync_token.clone())
        };
        let now = self.now();
        let mut delta = match account.kind {
            CalendarAccountKindV1::Google => {
                google::sync(&api, &calendar.url, known.as_deref()).await?
            }
            _ => graph::sync(&api, &calendar.url, known.as_deref(), now).await?,
        };
        if account.kind == CalendarAccountKindV1::Microsoft && !delta.full {
            let shrunk = self
                .lock()
                .caches
                .get(&calendar.id)
                .map(|cache| shrunk_series(&cache.resources, &delta.items))
                .unwrap_or_default();
            for uid in shrunk {
                if graph::series_is_gone(&api, &uid).await {
                    let left = self.graph_series_instances(&calendar.id, &uid);
                    delta
                        .items
                        .extend(left.into_iter().map(|(href, _)| Item::Gone { href }));
                }
            }
        }
        let mut inner = self.lock();
        let cache = inner.caches.entry(calendar.id.clone()).or_default();
        keep_places(&cache.resources, &mut delta.items);
        if delta.full {
            let mut fresh = HashMap::new();
            apply_items(&mut fresh, delta.items, now)?;
            cache.resources = fresh;
            cache.sync_token = delta.next_token;
            cache.synced_at = Some(now);
            self.save_all(&calendar.id, cache);
        } else {
            let (changed, removed) = apply_items(&mut cache.resources, delta.items, now)?;
            cache.sync_token = delta.next_token.or(known);
            cache.synced_at = Some(now);
            self.save_delta(&calendar.id, cache, &changed, &removed);
        }
        Ok(())
    }

    /// Applies what a write returned to the cache, so the change shows at
    /// once; the sync token stays, and the next sync repeats the same change.
    fn apply_written(&self, calendar_id: &str, mut items: Vec<Item>) -> Result<()> {
        let now = self.now();
        let mut inner = self.lock();
        let cache = inner.caches.entry(calendar_id.to_owned()).or_default();
        keep_places(&cache.resources, &mut items);
        let (changed, removed) = apply_items(&mut cache.resources, items, now)?;
        if cache.synced_at.is_some() {
            self.save_delta(calendar_id, cache, &changed, &removed);
        }
        Ok(())
    }

    /// Reads a calendar again after a write whose result cannot be applied
    /// directly (a new Graph series). A failure only delays the change until
    /// the next periodic sync.
    async fn refresh_after_write(&self, calendar_id: &str) {
        let _gate = self.sync_gate.lock().await;
        let _ = self.sync_one(calendar_id, true).await;
    }

    // -- changing events ------------------------------------------------------

    /// Creates an event. A Graph series is read back with the next sync.
    pub(super) async fn oauth_create(
        &self,
        calendar: &CalendarV1,
        account: &CalendarAccountV1,
        draft: &CalendarEventDraftV1,
    ) -> Result<CalendarEventRefV1> {
        let event = apply_draft("new", draft, None)?;
        self.oauth_write_new(
            calendar,
            account,
            &event,
            draft.online_meeting == Some(true),
        )
        .await
    }

    /// Writes a new event to a Google or Microsoft calendar (from a draft or
    /// an import). A Graph series is read back with the next sync.
    pub(super) async fn oauth_write_new(
        &self,
        calendar: &CalendarV1,
        account: &CalendarAccountV1,
        event: &Event,
        meeting: bool,
    ) -> Result<CalendarEventRefV1> {
        let session = self.session(account)?;
        let api = Api {
            http: self.http.as_ref(),
            tokens: &session.tokens,
            account_id: &account.id,
            config: &session.config,
        };
        let (items, series) = match account.kind {
            CalendarAccountKindV1::Google => {
                let request_id = meeting.then(|| new_id().to_ascii_lowercase());
                let items =
                    google::create(&api, &calendar.url, event, request_id.as_deref()).await?;
                (items, false)
            }
            _ => {
                let item = graph::create(&api, &calendar.url, event, meeting).await?;
                let series = matches!(&item, Item::Event { event, .. } if event.is_recurring());
                (vec![item], series)
            }
        };
        let uid = items
            .iter()
            .find_map(|item| match item {
                Item::Event { href, .. } => Some(href.clone()),
                _ => None,
            })
            .ok_or(CalendarError::Parse)?;
        if series {
            self.refresh_after_write(&calendar.id).await;
        } else {
            self.apply_written(&calendar.id, items)?;
        }
        Ok(CalendarEventRefV1 {
            calendar_id: calendar.id.clone(),
            uid,
        })
    }

    fn graph_series_instances(&self, calendar_id: &str, series_id: &str) -> Vec<(String, Event)> {
        let inner = self.lock();
        let Some(cache) = inner.caches.get(calendar_id) else {
            return Vec::new();
        };
        cache
            .resources
            .iter()
            .filter_map(|(href, resource)| {
                let event = resource.events.first()?;
                (event.uid == series_id && event.recurrence_id.is_some())
                    .then(|| (href.clone(), event.clone()))
            })
            .collect()
    }

    fn find_graph_instance(
        instances: Vec<(String, Event)>,
        recurrence_id: &str,
    ) -> Option<(String, Event)> {
        instances.into_iter().find(|(_, event)| {
            let Ok(target) =
                crate::api::parse_draft_time(recurrence_id, event.start.is_date(), None)
            else {
                return false;
            };
            event
                .recurrence_id
                .as_ref()
                .is_some_and(|id| recur::same_time(id, &target))
        })
    }

    /// Changes an event. On Google that is the series master (or a single
    /// event); on Microsoft it is either a single event or the shared fields
    /// of a repeating series.
    pub(super) async fn oauth_update(
        &self,
        calendar: &CalendarV1,
        account: &CalendarAccountV1,
        uid: &str,
        draft: &CalendarEventDraftV1,
    ) -> Result<CalendarEventRefV1> {
        let session = self.session(account)?;
        let api = Api {
            http: self.http.as_ref(),
            tokens: &session.tokens,
            account_id: &account.id,
            config: &session.config,
        };
        match account.kind {
            CalendarAccountKindV1::Google => {
                let (_, resource, base) = self.master_of(&calendar.id, uid)?;
                let description_changed = draft.description != base.description;
                let updated = apply_draft(uid, draft, Some(&base))?;
                // Google keeps an event's type for life.
                if updated.kind != base.kind {
                    return Err(CalendarError::Unsupported);
                }
                let guests = crate::api::guests_changed(&base, &updated);
                let item = match google::update(
                    &api,
                    &calendar.url,
                    &updated,
                    resource.etag.as_deref(),
                    description_changed,
                    guests,
                )
                .await
                {
                    Err(CalendarError::Conflict) => {
                        let etag = self
                            .fresh_etag_for_update(&api, calendar, &base, guests)
                            .await?;
                        google::update(
                            &api,
                            &calendar.url,
                            &updated,
                            etag.as_deref(),
                            description_changed,
                            guests,
                        )
                        .await?
                    }
                    result => result?,
                };
                self.apply_written(&calendar.id, item)?;
            }
            _ => {
                if let Ok((href, _, base)) = self.master_of(&calendar.id, uid) {
                    if draft.rrule.is_some() || draft.recurrence.is_some() {
                        return Err(CalendarError::Unsupported);
                    }
                    let description_changed = draft.description != base.description;
                    let updated = apply_draft(uid, draft, Some(&base))?;
                    let was_away = base.kind == EventKind::OutOfOffice;
                    let item = graph::update(
                        &api,
                        &href,
                        &updated,
                        description_changed,
                        was_away,
                        crate::api::guests_changed(&base, &updated),
                    )
                    .await?;
                    self.apply_written(&calendar.id, vec![item])?;
                } else {
                    let instances = self.graph_series_instances(&calendar.id, uid);
                    if instances.is_empty() {
                        return Err(CalendarError::NotFound);
                    }
                    if draft.rrule.is_some() || draft.recurrence.is_some() {
                        return Err(CalendarError::Unsupported);
                    }
                    let draft_start = crate::api::parse_draft_time(
                        &draft.start,
                        draft.all_day,
                        draft.tzid.as_deref(),
                    )?;
                    let draft_end = crate::api::parse_draft_time(
                        &draft.end,
                        draft.all_day,
                        draft.tzid.as_deref(),
                    )?;
                    let matches_instance = instances.iter().any(|(_, event)| {
                        recur::same_time(&event.start, &draft_start)
                            && recur::same_time(&event.end, &draft_end)
                    });
                    if !matches_instance {
                        return Err(CalendarError::Unsupported);
                    }
                    let description_changed = instances
                        .iter()
                        .all(|(_, event)| draft.description != event.description);
                    let updated = apply_draft(uid, draft, None)?;
                    let was_away = instances
                        .iter()
                        .any(|(_, event)| event.kind == EventKind::OutOfOffice);
                    let guests = instances
                        .first()
                        .is_some_and(|(_, event)| crate::api::guests_changed(event, &updated));
                    graph::update_series(
                        &api,
                        uid,
                        &updated,
                        description_changed,
                        was_away,
                        guests,
                    )
                    .await?;
                    self.refresh_after_write(&calendar.id).await;
                }
            }
        }
        Ok(CalendarEventRefV1 {
            calendar_id: calendar.id.clone(),
            uid: uid.to_owned(),
        })
    }

    /// A Google update was refused with `412`. Changing or deleting one date
    /// of a series gives the master a new ETag, and Google also does so on its
    /// own. The event is read once: when nothing the update would overwrite
    /// differs from the cache, its fresh ETag is returned for a second try.
    /// A real change by someone else is cached and stays a conflict.
    async fn fresh_etag_for_update(
        &self,
        api: &Api<'_>,
        calendar: &CalendarV1,
        base: &Event,
        guests: bool,
    ) -> Result<Option<String>> {
        let Ok(Some(Item::Event { href, etag, event })) =
            google::get(api, &calendar.url, &base.uid).await
        else {
            crate::diagnostics::note(format_args!(
                "calendar: google update conflict, re-read failed"
            ));
            return Err(CalendarError::Conflict);
        };
        let unchanged = same_for_delete(base, &event)
            && same_reminders(base, &event)
            && (!guests || base.attendees == event.attendees);
        if !unchanged {
            crate::diagnostics::note(format_args!(
                "calendar: google update conflict, changed remotely"
            ));
            let _ = self.apply_written(&calendar.id, vec![Item::Event { href, etag, event }]);
            return Err(CalendarError::Conflict);
        }
        crate::diagnostics::note(format_args!(
            "calendar: google update conflict, unchanged, retried"
        ));
        Ok(etag)
    }

    /// Changes one occurrence of a Google or Microsoft series.
    pub(super) async fn oauth_update_occurrence(
        &self,
        calendar: &CalendarV1,
        account: &CalendarAccountV1,
        uid: &str,
        recurrence_id: &str,
        draft: &CalendarEventDraftV1,
    ) -> Result<CalendarEventRefV1> {
        let session = self.session(account)?;
        let api = Api {
            http: self.http.as_ref(),
            tokens: &session.tokens,
            account_id: &account.id,
            config: &session.config,
        };
        match account.kind {
            CalendarAccountKindV1::Google => {
                let (_, _, master) = self.master_of(&calendar.id, uid)?;
                let instance = Self::instance_of(&master, recurrence_id)?;
                let base_description = master
                    .overrides
                    .iter()
                    .find(|o| {
                        o.recurrence_id
                            .as_ref()
                            .is_some_and(|id| recur::same_time(id, &instance))
                    })
                    .map_or(master.description.as_str(), |o| o.description.as_str());
                let description_changed = draft.description != base_description;
                let item = Self::occurrence_override(&master, &instance, draft)?;
                if item.kind != master.kind {
                    return Err(CalendarError::Unsupported);
                }
                let items = google::update_occurrence(
                    &api,
                    &calendar.url,
                    uid,
                    master.start.is_date(),
                    &instance,
                    &item,
                    description_changed,
                )
                .await?;
                self.apply_written(&calendar.id, items)?;
            }
            _ => {
                let instances = self.graph_series_instances(&calendar.id, uid);
                let (href, instance) = Self::find_graph_instance(instances, recurrence_id)
                    .ok_or(CalendarError::NotFound)?;
                let description_changed = draft.description != instance.description;
                let mut clean = draft.clone();
                clean.rrule = None;
                clean.recurrence = None;
                let updated = apply_draft(uid, &clean, Some(&instance))?;
                // Guests belong to the whole series.
                if crate::api::guests_changed(&instance, &updated) {
                    return Err(CalendarError::Unsupported);
                }
                let was_away = instance.kind == EventKind::OutOfOffice;
                let item =
                    graph::update(&api, &href, &updated, description_changed, was_away, false)
                        .await?;
                self.apply_written(&calendar.id, vec![item])?;
            }
        }
        Ok(CalendarEventRefV1 {
            calendar_id: calendar.id.clone(),
            uid: uid.to_owned(),
        })
    }

    /// Deletes one occurrence of a Google or Microsoft series.
    pub(super) async fn oauth_delete_occurrence(
        &self,
        calendar: &CalendarV1,
        account: &CalendarAccountV1,
        uid: &str,
        recurrence_id: &str,
    ) -> Result<()> {
        let session = self.session(account)?;
        let api = Api {
            http: self.http.as_ref(),
            tokens: &session.tokens,
            account_id: &account.id,
            config: &session.config,
        };
        match account.kind {
            CalendarAccountKindV1::Google => {
                let (_, _, master) = self.master_of(&calendar.id, uid)?;
                let instance = Self::instance_of(&master, recurrence_id)?;
                google::delete_occurrence(
                    &api,
                    &calendar.url,
                    uid,
                    master.start.is_date(),
                    &instance,
                )
                .await?;
                self.apply_written(
                    &calendar.id,
                    vec![Item::Occurrence {
                        series: uid.to_owned(),
                        original: instance,
                        event: None,
                    }],
                )
            }
            _ => {
                let instances = self.graph_series_instances(&calendar.id, uid);
                let (href, _) = Self::find_graph_instance(instances, recurrence_id)
                    .ok_or(CalendarError::NotFound)?;
                graph::delete(&api, &href).await?;
                self.apply_written(&calendar.id, vec![Item::Gone { href }])
            }
        }
    }

    /// Deletes an event or an entire repeating series on Google or Microsoft.
    pub(super) async fn oauth_delete(
        &self,
        calendar: &CalendarV1,
        account: &CalendarAccountV1,
        uid: &str,
    ) -> Result<()> {
        let session = self.session(account)?;
        let api = Api {
            http: self.http.as_ref(),
            tokens: &session.tokens,
            account_id: &account.id,
            config: &session.config,
        };
        match account.kind {
            CalendarAccountKindV1::Google => {
                let (href, resource) = self
                    .locate(&calendar.id, uid)
                    .ok_or(CalendarError::NotFound)?;
                match google::delete(&api, &calendar.url, uid, resource.etag.as_deref()).await {
                    Ok(()) => {}
                    Err(CalendarError::Conflict) => {
                        self.retry_google_delete(&api, calendar, uid, &resource)
                            .await?;
                    }
                    Err(error) => return Err(error),
                }
                self.apply_written(&calendar.id, vec![Item::Gone { href }])
            }
            _ => {
                let mut gone: Vec<Item> = self
                    .graph_series_instances(&calendar.id, uid)
                    .into_iter()
                    .map(|(href, _)| Item::Gone { href })
                    .collect();
                if let Some((href, _)) = self.locate(&calendar.id, uid) {
                    gone.push(Item::Gone { href });
                }
                if gone.is_empty() {
                    return Err(CalendarError::NotFound);
                }
                graph::delete(&api, uid).await?;
                self.apply_written(&calendar.id, gone)
            }
        }
    }

    /// A Google delete was refused with `412` (T-820). Google also changes an
    /// event's ETag on its own (conference data, reminders), so the event is
    /// read once: gone counts as deleted, unchanged is deleted again with the
    /// fresh ETag, and a real change by someone else is cached and still
    /// reported as a conflict, so it is never deleted unseen.
    async fn retry_google_delete(
        &self,
        api: &Api<'_>,
        calendar: &CalendarV1,
        uid: &str,
        resource: &CachedResource,
    ) -> Result<()> {
        let fresh = match google::get(api, &calendar.url, uid).await {
            Ok(fresh) => fresh,
            Err(_) => {
                crate::diagnostics::note(format_args!(
                    "calendar: google delete conflict, re-read failed"
                ));
                return Err(CalendarError::Conflict);
            }
        };
        let Some(Item::Event { href, etag, event }) = fresh else {
            crate::diagnostics::note(format_args!(
                "calendar: google delete conflict, event already gone"
            ));
            return Ok(());
        };
        let unchanged = resource
            .events
            .iter()
            .find(|cached| cached.recurrence_id.is_none())
            .is_some_and(|cached| same_for_delete(cached, &event));
        if !unchanged {
            crate::diagnostics::note(format_args!(
                "calendar: google delete conflict, changed remotely"
            ));
            let _ = self.apply_written(&calendar.id, vec![Item::Event { href, etag, event }]);
            return Err(CalendarError::Conflict);
        }
        crate::diagnostics::note(format_args!(
            "calendar: google delete conflict, unchanged, retried"
        ));
        google::delete(api, &calendar.url, uid, etag.as_deref()).await
    }

    /// True when another writable calendar of the same Google account holds
    /// the organizer's own copy of the event `uid` (T-748). At most eight
    /// calendars are asked; a calendar that cannot be asked counts as not.
    async fn organized_in_account(
        &self,
        api: &Api<'_>,
        account: &CalendarAccountV1,
        except: &str,
        uid: &str,
    ) -> bool {
        let others: Vec<CalendarV1> = self
            .calendars()
            .into_iter()
            .filter(|other| {
                other.account_id == account.id && other.id != except && !other.read_only
            })
            .take(8)
            .collect();
        for other in others {
            if let Ok(Some(copy)) = google::find_copy_by_ical_uid(api, &other.url, uid).await {
                if copy.organizer_self {
                    return true;
                }
            }
        }
        false
    }

    /// Stores or updates the answer to a meeting invitation on a Google or
    /// Microsoft calendar.
    pub(super) async fn oauth_respond_invitation(
        &self,
        calendar: &CalendarV1,
        account: &CalendarAccountV1,
        invitation: &crate::invite::Invitation,
        own: &[String],
        response: crate::invite::Response,
    ) -> Result<crate::service::CalendarInvitationActionV1> {
        use crate::invite::{event_to_store, Response};
        use crate::service::CalendarInvitationActionV1;

        let session = self.session(account)?;
        let api = Api {
            http: self.http.as_ref(),
            tokens: &session.tokens,
            account_id: &account.id,
            config: &session.config,
        };
        let partstat = response.partstat();
        match account.kind {
            CalendarAccountKindV1::Google => {
                let own_index = invitation
                    .own_attendee(own)
                    .ok_or(CalendarError::NotFound)?;
                let invited = &invitation.attendees[own_index].person.email;
                let found =
                    google::find_copy_by_ical_uid(&api, &calendar.url, &invitation.uid).await?;
                // The event is this account's own (T-748): it was organized
                // from this calendar or another calendar of the same Google
                // account. Google keeps the organizer's copy and takes the
                // answer from the reply mail; patching or importing it here
                // is refused.
                if found.as_ref().is_some_and(|copy| copy.organizer_self)
                    || (found.is_none()
                        && self
                            .organized_in_account(&api, account, &calendar.id, &invitation.uid)
                            .await)
                {
                    crate::diagnostics::note(format_args!(
                        "calendar: google invitation answer left to the reply: the account organizes the event"
                    ));
                    return Ok(CalendarInvitationActionV1::None);
                }
                match (found, &invitation.recurrence_id) {
                    (Some(copy), None) => {
                        let email = copy.self_email.as_deref().unwrap_or(invited);
                        let items =
                            google::respond(&api, &calendar.url, &copy.id, email, partstat).await?;
                        self.apply_written(&calendar.id, items)?;
                        Ok(CalendarInvitationActionV1::Updated)
                    }
                    (Some(copy), Some(rid)) => {
                        let email = copy.self_email.as_deref().unwrap_or(invited);
                        let instance = google::instance_id(&copy.id, rid.is_date(), rid);
                        let items =
                            google::respond(&api, &calendar.url, &instance, email, partstat)
                                .await?;
                        self.apply_written(&calendar.id, items)?;
                        Ok(CalendarInvitationActionV1::Updated)
                    }
                    (None, _) if response == Response::Decline => {
                        Ok(CalendarInvitationActionV1::None)
                    }
                    (None, Some(_)) => Err(CalendarError::Unsupported),
                    (None, None) => {
                        let event = event_to_store(invitation, None, own, response)?;
                        let items = google::import(&api, &calendar.url, &event).await?;
                        self.apply_written(&calendar.id, items)?;
                        Ok(CalendarInvitationActionV1::Created)
                    }
                }
            }
            CalendarAccountKindV1::Microsoft => {
                if invitation.recurrence_id.is_some() {
                    return Err(CalendarError::Unsupported);
                }
                if let Some(id) =
                    graph::find_by_ical_uid(&api, &calendar.url, &invitation.uid).await?
                {
                    graph::respond(&api, &id, partstat).await?;
                    self.refresh_after_write(&calendar.id).await;
                    Ok(CalendarInvitationActionV1::Updated)
                } else if response == Response::Decline {
                    Ok(CalendarInvitationActionV1::None)
                } else {
                    let mut event = event_to_store(invitation, None, own, response)?;
                    event.attendees.clear();
                    event.organizer = None;
                    let item = graph::create(&api, &calendar.url, &event, false).await?;
                    let series = matches!(&item, Item::Event { event, .. } if event.is_recurring());
                    if series {
                        self.refresh_after_write(&calendar.id).await;
                    } else {
                        self.apply_written(&calendar.id, vec![item])?;
                    }
                    Ok(CalendarInvitationActionV1::Created)
                }
            }
            _ => Err(CalendarError::Unsupported),
        }
    }
}

/// True when everything the person sees of two copies of an event is the
/// same: title, notes, place, start, end and repeat rule (T-820). `cached`
/// may know more deleted dates than `fresh`: Google keeps a date deleted on
/// its own as a separate item, not in the master.
fn same_for_delete(cached: &Event, fresh: &Event) -> bool {
    cached.summary == fresh.summary
        && cached.description == fresh.description
        && cached.location == fresh.location
        && cached.start == fresh.start
        && cached.end == fresh.end
        && cached.rrule == fresh.rrule
        && cached.rdates == fresh.rdates
        && fresh.exdates.iter().all(|date| {
            cached
                .exdates
                .iter()
                .any(|known| recur::same_time(known, date))
        })
}

fn same_reminders(a: &Event, b: &Event) -> bool {
    let of = |event: &Event| {
        event
            .alarms
            .iter()
            .map(|alarm| (alarm.minutes_before, alarm.action == "EMAIL"))
            .collect::<Vec<_>>()
    };
    of(a) == of(b)
}
