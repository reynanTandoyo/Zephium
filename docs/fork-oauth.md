# Fork guide: sign in to Gmail and Microsoft 365 with OAuth (T-0034)

Status: **implemented** (backend and the sign-in fields in Mail setup). Owner: fork
`reynanTandoyo/Zephium`.

This page is for the person who wants to add a **Gmail** or **Microsoft 365 /
Outlook.com** mailbox to Zephium Mail. It is optional. A normal mailbox with an
IMAP server and a password (for example a company mail server) needs none of
this: you type the server, your name and your password in Mail setup.

Gmail and Microsoft no longer let apps sign in to mail with just a password.
They want the app to be *registered*.

- **Google: one button.** Zephium has its own Google registration built in
  (section A0). **Sign in with Google** just works, with nothing to paste.
- **Microsoft: one button as well.** Zephium has its own Microsoft public
  client built in (section A0). **Sign in with Microsoft** just works.
- Anyone may also use their **own** Google or Microsoft registration instead
  of the built-in ones (sections A and B).

## What stays where

| Thing | Where it lives |
| --- | --- |
| Client ID you paste (own client only) | Zephium settings (it is not a secret) |
| Your password | Never typed into Zephium: you enter it on the Microsoft or Google page in your normal browser |
| Refresh token (keeps you signed in) | Windows Credential Manager or the macOS Keychain, entry `app.zephium.oauth\|<account id>` |
| Access token (short-lived) | Memory only, gone when Zephium closes |

Nothing secret is written to the database, a log or a diagnostic report.

## A0. Built-in Google and Microsoft sign-in (T-233)

Mail and Calendar offer **Sign in with Google** and **Sign in with Microsoft** as
single buttons. Behind them are Zephium's own clients:

- The **client ID** is a constant in `desktop/src/oauth_builtin.rs`. An ID is
  not a secret.
- The **client secret** is **not in the repository**. Google issues one for
  desktop clients and asks for it at the token step, although a desktop secret
  cannot be kept secret in a shipped program (it is not a password). It is
  still kept out of Git, so it cannot be scraped from the public source and the
  fork stays free of credentials. It is compiled in at build time from either:
  1. the git-ignored file `desktop/oauth-builtin.local.json`
     (`{"google":{"client_id":"...","client_secret":"..."}}`; only the secret is
     read), or
  2. the environment variable `ZEPHIUM_GOOGLE_CLIENT_SECRET` at build time (it
     wins over the file), so a clean checkout or CI can build with it.
  `desktop/build.rs` reads it (`desktop/oauth_builtin_config.rs`) and never
  prints it. **A build without either has no built-in client**: the form then
  asks for a client ID and secret as in section B, and nothing breaks.
  (Microsoft is unaffected.)
- The frame only learns *whether* a built-in client exists
  (`oauth_builtin_providers` returns provider names). The ID and secret never
  reach it. A blank client ID in `oauth_sign_in` means "use the built-in one" for that
  provider; a typed ID always wins and keeps the person's own secret.
- An account made with the built-in client keeps its secret in the OS vault
  next to its refresh token, like any account, so refreshing a token never
  reads the compiled-in value. Accounts made with your own client are
  unchanged.
- **Use my own client ID** (under the button) opens the client ID (and tenant,
  or Google secret) fields; what you type wins over the built-in client.
- **Microsoft** is a *public client* registration (multi-tenant and personal
  accounts). Its client ID is a constant in `desktop/src/oauth_builtin.rs`;
  **no secret exists for it**, so nothing is read at build time and every build
  has it. The tenant stays empty (`common`) unless you open **Use my own client
  ID** and type one. For personal outlook.com accounts the Exchange IMAP/SMTP
  permissions are not pre-declared on the registration, so Zephium requests the
  mail scopes dynamically at sign-in. **The first real Microsoft sign-in is the
  true test of this**, and it has not been done yet.

How a colleague signs in: install a build that has the secret compiled in, open
**Mail > Add account** (or Calendar > Accounts), choose **Google**, enter the
address and press **Sign in with Google**. Approve in the browser.

Google's consent screen:

- While the registration is in **Testing** status, only the **test users** added
  under *Audience* in the Google Cloud console can sign in, and Google expires
  the sign-in after **7 days**. Add each colleague's address as a test user.
- Choose **Publish app** (status *In production*) to stop the 7-day expiry. An
  unverified app can have at most 100 users until Google verifies it, and every
  user still sees "Google hasn't verified this app": choose **Advanced > Go to
  Zephium (unsafe)**. That page is expected until verification (sensitive and
  restricted scopes such as Gmail need Google's review).

## A. Microsoft 365 / Outlook.com with your own registration

Only needed if you prefer your own registration to the built-in one.

You need a Microsoft account that can open the Entra admin centre. A personal
Microsoft account works too (Azure signs you up for free).

1. Open <https://entra.microsoft.com> and sign in.
2. Go to **Identity > Applications > App registrations > New registration**.
3. **Name**: `Zephium Mail` (anything you like).
4. **Supported account types**: choose *Accounts in any organizational
   directory and personal Microsoft accounts* if you want one registration for
   every kind of mailbox. For one company only, choose *this organizational
   directory only* and use the tenant ID in Zephium (see below).
5. **Redirect URI**: choose platform **Public client/native (mobile &
   desktop)** and enter `http://localhost` (exactly this, no port, no path).
   Click **Register**.
6. On the **Overview** page copy the **Application (client) ID**. This is what
   you paste into Zephium. Copy the **Directory (tenant) ID** too if you chose
   a single organisation.
7. Open **Authentication**. Under **Advanced settings** make sure **Allow
   public client flows** is **Yes**, then save.
8. Open **API permissions > Add a permission > APIs my organization uses**,
   search `Office 365 Exchange Online`, choose **Delegated permissions** and tick:
   - `IMAP.AccessAsUser.All`
   - `SMTP.Send`
   Then **Add a permission > Microsoft Graph > Delegated** and tick
   `offline_access`. Click **Add permissions**.
9. Some companies require an administrator to approve these permissions
   (**Grant admin consent**). If Zephium says sign-in was refused, ask your IT
   administrator. Some companies also switch off IMAP or SMTP submission for
   mailboxes; that is a setting IT has to change.

Tenant choices in Zephium: leave the tenant empty (it means `common`, any
account), or type `organizations` (work and school only), `consumers`
(personal only), a tenant ID or a domain such as `contoso.onmicrosoft.com`.

## B. Gmail with your own registration

Only needed if your build has no built-in Google client, or you prefer your own.

1. Open <https://console.cloud.google.com> and create a project (top bar >
   **New project**), for example `Zephium Mail`.
2. Open **APIs & Services > Library**, search **Gmail API** and click
   **Enable**. (Calendar later needs the **Google Calendar API** enabled the
   same way.)
3. Open **APIs & Services > OAuth consent screen** (shown as *Google Auth
   platform* in newer consoles). Choose **External** for a normal Gmail
   account, fill in the app name and your e-mail address, and save.
4. Add the scope `https://mail.google.com/` under **Data access / Scopes**.
5. While the app is in **Testing** status, add your own Gmail address under
   **Audience / Test users**. Only test users can sign in. Google then shows a
   "Google hasn't verified this app" page: choose **Advanced > Go to ... (unsafe)**.
   It is your own app, so this is expected. In Testing status Google expires
   the sign-in after **7 days**; set the status to **In production** (you do not
   need to submit it for review for your own use) to stay signed in longer.
6. Open **APIs & Services > Credentials > Create credentials > OAuth client
   ID**. Application type: **Desktop app**. Name it and click **Create**.
7. Copy the **Client ID** (ends in `.apps.googleusercontent.com`). Google also
   shows a **Client secret** for desktop apps. Google's own token service
   still asks for it, although for a desktop app it is not truly secret. Paste
   it into the optional *Client secret* field in Zephium; Zephium keeps it in
   the OS vault, not in settings.

## C. Where to paste it in Zephium

In **Mail > Add account**, choose **Sign in with Microsoft** or **Sign in with
Google**. With a built-in client, just click **Sign in with Google** or **Sign in with Microsoft**.
With your own registration (or Google in a build without the secret), paste the **client
ID** (and for Google the client secret, for a single-organisation Microsoft
registration the tenant), and click **Sign in**.
Your normal browser opens on the Microsoft or Google page. Approve the access;
the page then says you can close the tab. Zephium finishes the account setup
(IMAP and SMTP servers are filled in for you).

> The interface for this page belongs to the Mail screen and is added after the
> backend. Until then the commands below are the contract.

If you wait more than three minutes, press **Cancel**, or close the tab
without approving, the sign-in ends and nothing is saved.

## D. Calendars (Google Calendar and Microsoft 365)

The same registration can serve calendars; Calendar is optional and a CalDAV
or `.ics` calendar needs none of this. Add the permissions below to the app you
already registered (or register one the same way), then sign in again from the
Calendar account setup, which asks for the calendar permission.

- **Microsoft 365**: in Entra, **API permissions > Add a permission > Microsoft
  Graph > Delegated permissions**, tick `Calendars.ReadWrite` (and
  `offline_access` if it is not there yet). Some organisations need an
  administrator to grant consent. Use `Calendars.ReadWrite` rather than
  read-only so events can be created, moved and deleted.
- **Google**: in the same Cloud project, **APIs & Services > Library**, enable
  the **Google Calendar API** (separate from the Gmail API). Under **Data
  access / Scopes** add `https://www.googleapis.com/auth/calendar`. Testing
  status, test users and the optional client secret work as in section B.

Each calendar account keeps its own copy of the refresh token in the vault
(`app.zephium.oauth|<calendar account id>`); mail and calendar do not share a
token entry, so removing one never signs the other out. One consent can cover
both: the sign-in takes a list of purposes, and Microsoft grants mail and
calendar together (its access tokens are still issued per resource, so the
Graph token comes from a refresh with the calendar scopes).

### One sign-in for mail and calendar (T-234)

The Add account form (Settings > Accounts, Mail and Calendar all show the same
one) signs in once with Google or Microsoft and then creates **both** accounts
from that one consent:

1. `oauth_sign_in` is asked for `["mail", "calendar"]`, so the consent page lists
   the mail and the calendar permission together.
2. `mail_add_account` takes the handle for its purpose and stores the refresh
   token under the mail account's vault entry.
3. `calendar_add_oauth_account` takes the **same** handle for the calendar
   purpose and stores a copy of the refresh token under the calendar account's
   entry. The two accounts never share an entry, as before.

The form shows an "Also add my calendar" switch (on by default) when Calendar is
switched on in Settings > Features, and, from Calendar, an "Also add my mail"
switch. A feature that is off is never part of the sign-in. A password mailbox
has no calendar half.

A handle works **once per purpose** it was asked for and is gone when the last
purpose is taken (or after ten minutes). The access token inside it was issued
for the sign-in's first purpose only. The second account therefore gets an
already-expired copy and refreshes on first use with its own scopes. That is
what makes Microsoft work: its tokens are per resource, so the Graph token
cannot come from the mail token. Google's one token covers both and is simply
refreshed once more.

If the mailbox is stored and the calendar then fails (for example the Google
Calendar API is not enabled for the client, or Microsoft's `Calendars.ReadWrite`
was refused), the mailbox stays, the form says so, and the calendar can be added
later from Settings > Accounts, which signs in again for the missing half only.

Settings > Accounts lists every mailbox and calendar in one list. A Google or
Microsoft mailbox and the calendar of the same provider and address are one
entry (matched on the calendar's signed-in address, else its name). Password
mailboxes, CalDAV calendars and ICS feeds stand alone. Switching a half off
removes just that half from this computer (nothing is deleted on the server);
switching one on for a Google or Microsoft account opens the form for the
missing half.

## Removing access

- In Zephium, removing the mail account deletes its entry from the Credential
  Manager / Keychain.
- To also revoke the app on the provider side: Microsoft at
  <https://myaccount.microsoft.com> (*Apps & services*) or Google at
  <https://myaccount.google.com/permissions>. Deleting the registration in
  Entra or Google Cloud has the same effect for every device.

## How it works (for maintainers)

- Crate `crates/zephium-oauth`: authorization code flow with **PKCE (S256)** for
  a native public client and a **loopback redirect** (RFC 8252). It binds
  `127.0.0.1` on a random port, serves at most eight connections, reads at most
  8 KiB per request within five seconds, accepts only the literal hosts
  `127.0.0.1:<port>` and `localhost:<port>`, and answers the first valid
  redirect. A redirect with a different `state` ends the sign-in. Microsoft
  matches the registered `http://localhost`, so the redirect URI names
  `localhost` for Microsoft and `127.0.0.1` for Google; the listener is the
  same.
- Scopes: Microsoft `https://outlook.office.com/IMAP.AccessAsUser.All
  https://outlook.office.com/SMTP.Send offline_access`; Google
  `https://mail.google.com/`. Calendar scopes (Google
  `https://www.googleapis.com/auth/calendar`, Microsoft Graph
  `Calendars.ReadWrite offline_access`) are `Purpose::Calendar`; the calendar
  service uses the same sign-in through `TokenSessions` (an
  `AccessTokenSource` that also adopts a grant, drops a token after a 401 and
  signs out).
- HTTP goes through the `HttpClient` trait (the desktop supplies `reqwest`,
  HTTPS only, no redirects, 64 KiB cap). Token errors become the closed
  `OAuthError` enum with no server text.
- Mail: `AuthKind` on `zephium_mail::model::Account` is `password` (default,
  so accounts saved earlier still load) or
  `oauth { provider, client_id, tenant? }`. The mail engine asks an
  `AccessTokenSource` for a token whenever it opens an IMAP connection or
  sends, and the `TokenManager` refreshes it from the vault when it is within a
  minute of expiry. IMAP uses `AUTHENTICATE XOAUTH2`, SMTP uses lettre's
  `Mechanism::Xoauth2`.
- Where the auth kind is kept: app setting `mail.auth`, a JSON map of account
  id to `AuthKind` (client ID and tenant, no secrets). The mail cache schema
  is unchanged.

### IPC for the interface

All commands are main-window only.

| Command | Purpose |
| --- | --- |
| `oauth_builtin_providers()` | Provider names that have a built-in client in this build (`"microsoft"` always, `"google"` when the secret was compiled in). No ID or secret. |
| `oauth_sign_in(provider, client_id, tenant, client_secret, purposes)` | `purposes` is `["mail"]`, `["calendar"]` or both (none means mail). A blank `client_id` uses the built-in client when there is one. `provider`: `"microsoft"` or `"google"`; `tenant` and `client_secret` may be `null`. Opens the browser and waits up to 3 minutes. Returns `OAuthGrantV1 { handle, provider, client_id, tenant, expires_in_secs }`. One sign-in at a time (`busy`). |
| `oauth_cancel_sign_in()` | Stops the waiting sign-in (`cancelled`). |
| `oauth_discard_grant(handle)` | Drops an unused handle. |
| `oauth_sign_out(account)` | Removes the account's refresh token and cached access token. |
| `mail_test_account({ ..., oauth_grant })` | Tests IMAP and SMTP with the grant's access token instead of a password. |
| `mail_add_account({ ..., password: "", oauth_grant })` | Consumes the handle: the refresh token goes to the vault, the account is created as OAuth. The username is set to the e-mail address. |
| `mail_update_account({ ..., oauth_grant })` | Signs an existing OAuth account in again (handle replaces the refresh token). A `password` on an OAuth account is refused. |

`MailAccountV1` gains an optional `oauth?: { provider, client_id, tenant } | null`,
present only for OAuth accounts. `MailNewAccountV1.oauth_grant` and
`MailAccountUpdateV1.oauth_grant` are optional. Errors use `OAuthErrorV1`
(`invalid_input`, `cancelled`, `timeout`, `offline`, `denied`, `state_mismatch`,
`protocol`, `rejected`, `sign_in_required`, `credentials`, `busy`,
`unsupported`, `internal`). When a refresh token has been revoked, mail
commands fail with `auth_failed`: the interface should offer *Sign in again*.

Handles live in memory only, work once per purpose they were asked for (a
mail and a calendar account may each take the same handle once, T-234), expire
after ten minutes and at most four are kept. A handle used for a purpose it
was not asked for is refused and not consumed.

### Calendars (T-0040)

- Crate `zephium-calendar`, modules `provider/google.rs`, `provider/graph.rs`
  and `service/oauth.rs`. **Google** uses the Calendar API v3 rather than
  Google's CalDAV endpoint: first-class incremental sync (`syncToken`; `410`
  / `fullSyncRequired` makes a full read), JSON, ETag-guarded writes and
  stable instance ids (`<series>_<UTC start>`) for single-occurrence edits;
  the RRULE/EXDATE strings map straight onto the iCalendar model. **Microsoft**
  uses `/me/calendars`, `/me/calendars/{id}/calendarView/delta` (window: 180
  days back, 365 ahead, re-read about every 90 days; an expired delta link is
  a full read) and `/me/events`. Graph occurrences are cached as individual
  events (Exchange has already applied exceptions and cancellations), so
  editing or deleting one changes that occurrence; the series pattern
  (`patternedRecurrence` to RRULE and back) is used when creating a series and
  when a series master is read. Editing a whole Microsoft series is not
  offered; do it in Outlook.
- Bounds: 250 events per Google page and 100 per Graph page, 200 pages,
  20 000 events per calendar, 200 calendars per account, 16 MiB per response;
  Graph links are followed only on `graph.microsoft.com` over HTTPS. Errors
  stay in `CalendarError` (`429` is `limit`, a failed token is `unauthorized`).
- A request that answers 401 drops the cached access token and is sent once
  more with a refreshed one.
- Storage: META migration v31 gives `calendar_accounts` the kind `oauth` with
  its own `oauth_provider` (`google`/`microsoft`), `oauth_client_id` and
  `oauth_tenant` columns (not secrets; a CHECK ties them to that kind). The
  calendar tables are rebuilt with their rows kept. Tokens and client secrets
  are never in the database.

IPC (main window only):

| Command | Purpose |
| --- | --- |
| `calendar_add_oauth_account(grant, name)` | `grant` is the handle from `oauth_sign_in`, which must have been asked for the calendar purpose. Consumes the handle, lists the calendars, syncs in the background. `CalendarAccountV1.kind` is `google` or `microsoft` and `oauth` holds `{ client_id, tenant }`. |
| `calendar_remove_account(account)` | Also removes the refresh token from the vault for these accounts. |

The other `calendar_*` commands work unchanged on these accounts.

### Not covered

- No real provider has been contacted in tests: flows run against fakes and a
  local fake IMAP server.
- Microsoft tokens are per resource. The Graph (calendar) token is obtained
  by refreshing the refresh token with `Purpose::Calendar`, which needs
  `Calendars.ReadWrite` consented at sign-in, so the app registration must have
  that permission. Whether Zephium's own Microsoft and Google registrations
  grant mail and calendar together has not been tried against the real
  providers (T-234 was verified with fakes only).
- Linux has no vault and no browser opener: OAuth commands report
  `unsupported` or fail to open the page there (Linux is not supported).
