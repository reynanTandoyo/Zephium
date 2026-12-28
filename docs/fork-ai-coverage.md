# What can be clicked, and what the AI gets

Sorted list of 2026-12-26, approved by reynan (T-1279, T-1280). The scan read the
labels in `frame/src`; native menus and about 250 buttons without a readable label
are not in it. An action is not a tool: several actions share one tool.

| Group | Actions | Meaning |
| --- | --- | --- |
| AI needs it | 44 | AI tool, built first |
| Useful, but rare | 27 | AI tool, loaded on demand |
| Command only | 24 | Has a command, no AI tool |
| Never for the AI | 15 | Blocked for the AI |

## Mail

### Mail: AI needs it

- List accounts and folders
- Search and filter mail
- Read a mail or a whole conversation
- Read attachments
- Mark read / unread
- Star / unstar
- Move to folder
- Copy to folder
- Add / remove label
- Archive
- Mark as junk
- Move to Trash
- Snooze
- Create / rename folder
- Write a draft
- Reply / reply all / forward
- Send (asks first)
- Send later
- Undo

### Mail: useful, but rare

- Save attachments
- Attach files
- Mark whole folder as read
- Contacts
- Filter rules
- Saved searches
- Delete for good (always asks)
- Delete a folder (always asks)
- Check for new mail

### Mail: command only

- Text formatting buttons
- Fold and expand folders
- Load images
- Print, open in new window
- Account order and colours
- Signatures
- Settings of the mail view

### Mail: never for the AI

- Add or remove an account
- Passwords and sign-in
- Encryption keys
- Empty a whole mailbox

## Calendar

### Calendar: AI needs it

- List calendars
- Show and search events
- Find free time
- Create event
- Change event
- Repeating events (one or all)
- Move / copy to another calendar
- Duplicate
- Reminders
- Invite guests (asks first)
- Answer invitations (asks first)
- Delete event (always asks)

### Calendar: useful, but rare

- Add Google Meet or meeting room
- Create task from event
- Import / export .ics
- Show or hide calendars
- Sync now

### Calendar: command only

- Day, week, month, year view
- Previous, next, today
- Calendar colours and names
- Fold account list

### Calendar: never for the AI

- Add or remove an account
- Passwords and sign-in

## Browser

### Browser: AI needs it

- List tabs
- Open, show, close tabs
- Read a page
- Click, type, choose, scroll on a page
- Go to a page, back, reload
- Tab groups: create, name, add, remove
- Move tabs to a Space
- Pin, add to Essentials
- Search bookmarks and history
- Add bookmark
- Reopen closed tab

### Browser: useful, but rare

- Bookmark folders
- Reading list
- Downloads: pause, resume, open folder
- Create / rename Space
- Duplicate, mute, put to sleep
- Split view
- Screenshot
- Reader text, translate
- Upload a file, date pickers, drag

### Browser: command only

- Zoom, find on page
- Sidebar and toolbar buttons
- PDF viewer buttons
- Media player buttons
- Reader look
- Mini and private windows (open)
- QR code, copy link
- Screenshot drawing tools

### Browser: never for the AI

- Passwords and passkeys
- Site permissions
- Install or remove extensions
- Ad blocker and security warnings
- Clear browsing data
- Anything in a private window

## Notes, tasks and the rest

### Notes, tasks and the rest: AI needs it

- Notes: search, read, create, edit
- Tasks: list, create, edit, complete

### Notes, tasks and the rest: useful, but rare

- Delete note or task (with undo)
- Task lists and priorities
- Focus timer
- Theme and text size

### Notes, tasks and the rest: command only

- All other settings
- Onboarding
- Ask Zephium's own buttons
- Updates
- Profile look

### Notes, tasks and the rest: never for the AI

- The AI's own rights
- Accounts
- Security and privacy settings

## Everything the scan found

1326 different labels in 44 areas.

### `features/settings` (278)

Set up · Test · {provider} key options · Use Ollama on this computer · Server address · Cancel · Save · Edit · Remove · Dictation · Language · Not set up · Continue · I understand that email may be sent without my approval. · Turn on · Clear… · Time range · A private window keeps nothing to clear. · Clear data · Clear when Zephium quits · Sites to forget on quit · Add site · Choose folder… · Ask where to save each file · Faster downloads · Speed limit · No limit · {amount} per second · Export… · It leaves Zephium until you turn it back on. Nothing is deleted. · Turn Off · Home page · Allow access · Done · Stop · Import · Profile · Interface language · Match the system · Reset · Press keys… · Open System Settings · Double-tap to open · Off · ⌘ Command · ⌥ Option · Open Login Items · Open Zephium at login · Personal meeting room · New tab URL · Use {name} · Manage extensions · Enable passkeys · Click again to remove {name} and its data · Use password managers · KeePassXC cannot connect to its app on Windows yet. · Default manager · Password manager · Remove website · Add website · None · Website or URL · Add · Block ads and trackers · Updating… · Retry · Not in use right now: the list could not be loaded, or all lists together are too large. Zephium tries again at the next start. · Setting privacy.strip-tracking · Allowed on this site · Refresh · Proxy · Proxy address · Use system proxy · HTTP(S) proxy · SOCKS5 proxy · Enable {name} · Remove shortcut · Name · Show fewer · Add shortcut · Reset shortcuts to defaults · This change could not be verified. Try again. · Clear search · Back to browsing · Search settings · Manage… · Try again · Remove data for {site} · Remove all data · Remove all · Close · Permission · Behavior · Allow · Block · Use current tabs · VPN extensions · Add a VPN extension · Microsoft Defender SmartScreen · Windows diagnostic settings · Read privacy statement · Decisions · Replace key… · Remove key · Jev (TypeSafe) API key · Ask next time · Reset all · Reset zoom for {site} · {name} hex code · Contrast · Back to {name} · Copy theme · Theme to import · Use theme · Light · Dark · Connect · Open AI settings · Suggested servers · NAME · Value · Keep secret · Remove {name} · Add variable · At an address · On this computer · In the browser · Token · Sign in · {name} options · Edit… · Turn off · Change Photo… · Photo · Initials · Symbol {index} · Colour {index} · Check Deletion · Switch this window to another profile to delete this one. · Release Notes · Relaunch to update · Download and install manually · Check now · Download latest version · Restart Zephium · WebView2 needs an update · Open Software Update · Hide · Copy Diagnostics · Show Log Folder · Reset Settings · Reset… · Check again · The model couldn’t be changed · More models · Automatic · {model} · Window material · Window tint · Sidebar · Interface size · Code font · Advanced · Reduce motion · Automatic · Mica · Mica Alt · Acrylic · Liquid Glass · Vibrancy · Solid · System · Expanded · Compact · Hidden · Setting assist.permission\_mode · Setting assist.font-size · Setting assist.auto\_compact · Setting assist.sandbox\_python · Setting calendar.teams\_join\_target · All notification settings · Notifications · Setting calendar.invitation\_decline · Setting calendar.invitation\_cancel · Working hours · Setting calendar.work\_start · First day of the week is set in General · General · Setting calendar.quick\_create · Setting calendar.custom\_days · Delete {name} · Keep · Rename {name} · Add colour · Add… · Shut during focus · Setting time.track · Setting time.retention · Set as default · Network · Bring your browser with you · Use here · Type a shortcut · Every shortcut goes back to how Zephium ships. · Setting ui.contrast · Undo send · Setting mail.undo\_send · Copy · Let AI apps use Zephium · Show setup · Disconnect · Set up for me · Connect an app · Undo · Show more · Clear activity · Stop all AI apps · Disconnect {app}? It will no longer be able to use Zephium. · Read · Read and change · Forget · Something for the agent to remember · Forget everything · Forget everything… · Background · Choose image… · Dim · Wordmark · Show greeting · Use my name in the greeting · Show the time · Ads & trackers blocked · Focused · Show what's due on Tasks · Reset to default · Zephium sky · Your own image · Sources · Setting mail.notifications · Setting calendar.reminders · Setting calendar.default\_reminder · Sites · Resource preferences · Always keep these sites awake · Per-site permissions · Manage sites · Passwords and extensions · Switch this window to {name} · Edit {name} · New Profile… · Default search engine · Online search suggestions · Custom search engine · How the agent uses {name} · Forget {name} · Add a site · Add a site, like notion.so · Always · Ask · Never · New skill · Duplicate · Customize · Model · Use the built-in · Lead · Page · Setting tabs.new-position · Setting tabs.external-position · Closing · Archive · Setting tabs.archive · Let Work look at pages · Manage in Features · {percent}% · {seconds} seconds · {count} days · Website · Docs

### `features/mail` (185)

Move {email} up · Move {email} down · Colour · Signature format for {email} · New password · Save password · Cancel · Remove account · Save changes · Remove · Plain text · Markdown · HTML · Suggestions for {field} · Save all {count} attachments to a folder · Preview {name} · Save {name} · Close preview · Not protected · OpenPGP · Open in a new window · Close · From · To · Add Cc · Add Bcc · Cc · Bcc · Subject · Remove {name} · Format · Message · Undo · Send now · Schedule · Sending… · Send later · Saving… · Attach files · Discard this message? · Discard · Save draft · Keep editing · Rich text · Pick a date and time… · Try again · Add contact · Find a contact · Name · Email address · Remove contact {email} · Save contacts · Search decrypted mail · Find a key · Import from file… · Paste text · Import · Export · Stop accepting · Remove for good · Folder name · All inboxes · Scheduled · Expand {name} · Sign-in failed · Rename account · Account colour · Labels · {count} unread · Top level · Remove saved search · Calendar · Accept · Tentative · Decline · Apply cancellation · Send reply again · Show the folder list · New message · Check for new mail · Filter rules · Add account · Fold the folder list · Search all mail · Filter search, {count} on · All folders · Clear search · Name of the saved search · Back · Reply · Reply all · Forward · Mark as read · Remove flag · Archive · Snooze · Move to… · Mark as junk · Delete · Ask AI · Snooze until · Dismiss · Save draft and open link · Discard mine and open link · Keep writing · Delete permanently · Copy · Back in the Inbox · Summarize · Draft reply · Translate · Explain · Extract tasks & events · Suggest folder or rule · Sort and label · Find mail · Move to · Default account for new messages · Clear stored mail · First account · Bold · Italic · Underline · Strikethrough · Highlight · Heading {level} · Bulleted list · Numbered list · Quote · Link · Inline code · Code block · Math (LaTeX) · Preview · Save search as a folder · End selection · Select all mails loaded here · Mark as unread · More actions · Select: {subject} · {count} messages in this conversation · Unread · Load more · Message actions · Hide quoted text · Open this message · Back to Inbox now · Load images · Message content · Open in new tab · Show fewer · Text colour · Align left · Centre · Align right · Apply · Remove link · Default colour · Account · Rule {number} on · Header · Text to look for · Action · Folder · Move rule {number} up · Move rule {number} down · Remove rule {number} · Add rule · Save rules · To or Cc · Move to folder · Flag · Cancel message · Edit · Has attachments · Flagged · Search in · Clear filters · Search · This folder · This account · All accounts · In one hour · Tomorrow morning · Monday morning

### `features/work` (151)

Write this up as a note · Agents in this run · Dismiss · Hand this to the agent at its next move · Show · Review · Answer · Next · Stop · Models and keys… · Try again · Fit · Rename · Remove area · Fit view · Open page · Focus result · Ask · Unchoose · Area · Remove · Back to canvas · Arrange · Grid · Row · Stack · Tidy · Align · Left · Top · Center · Follow · Hand · Tasks · Refresh current state · Discard unsaved arrangement · Refresh Work · Part · Open with default app · Show in Folder · Ask about this · Loading… · Load saved version · Replace saved version · Add to this… · Open note · Saving… · Making tasks… · Name · Notes · Select · Back · The decision could not be saved. Try again. · Approve · Decline · Importing… · Add to Work ({count}) · Could not copy. Select the text and copy it. · Accept · Subject · All open tabs · Untitled tab · Open {title} here · New tab · Waiting for confirmation… · Don’t open · Allow this site · Open · That didn't go through. Try again. · Open the page · Show less · Not now · Allow for this run · Use the website instead · Allow · Always for {name} · Choose folder… · Allow for this work · Your answer · Undo · Check again · Choose… · Paste a folder path · Add · Paste a link · Effort: {level} · Set up a model · Search models · Favourites · Models · Clear search · Blocks · New note · Search notes · Untitled · Cancel dictation · Transcribing… · Dictate · Details · Open {host} · Show all {count} · Compare side by side · Open in Tasks · One task for you per step, linked to this Work · Sort by {column} · Copied · Read the answer · Looked at {count} more · One page couldn’t be opened · Play {title} · Correct · Includes private objects. This request goes through a reviewed plan, not direct public search. · Stop using your open tabs · Copy output · Show all {count} lines · Read it all · Edit the draft · Sent · Decided · {count} items · Open in {app} · Note · Compare · Previous month · Today · Next month · Add to Calendar · Show the whole tree · Fewer columns · Add a column · Remove row · New row · Column {number} · Forward · Reload · Address · In this Work · Open in Browse · Close pane · I’m done, continue · Skip this page · Wait up to 90 seconds longer · Workflows by what you do · Choose a folder · Restore · Archive Work · Options for {title} · Search works · New work · Archived · Page

### `features/calendar` (103)

Close · Remove · Cancel · Change password for {name} · Save password · Add CalDAV account · Subscribe to ICS calendar · Add Google or Microsoft account · Continue · Sign in · Back · Subscribe · All day · Expand {name} · Read-only · Name and colour of {name} · Colour · Save · Use original · Import .ics file… · Export as .ics file… · Today · Previous · Next · Calendar view · Tasks · Sync calendars · New event · Try again · Accounts · Loading… · Day · {count} days · Week · Month · Year · Agenda · Join · Create task · Delete · Edit · Duplicate · Edit event · Calendar · Start date · Start time · Time zone · Location · Add a Google Meet call · Add my meeting room · Show as · Reminder · Remove reminder · Add reminder · Saving… · None · This computer ({zone}) · Search events · Go to date · Date · Go · Guests · Add guest · Remove {email} · {count} more · (No title) · Quick add · More options · Repeat · Every · Repeat on · On day · On weekday · Weekday · Ends · Number of events · Never · Daily · Weekly · Monthly · Yearly · After a number of events · On a date · First · Second · Third · Fourth · Fifth · Last · This event · All events · Schedule {title} · {day}, has events · Open · Move to calendar · Copy to calendar · Copy title · New event here · Open this day · Go to today · Show only this calendar · Hide · Name and colour

### `features/assist` (65)

Pick an element · Undo · Dismiss · Back to browsing · More · History · New conversation · Remove queued message · Site redesigns · Models · Delete conversation · Waiting for you · Close chat · Close a chat to open another. · Remove {name} · Attached · Selection · Stop picking · Ask Zephium… · Dictate · Stop · Context · Compact · Archive “{title}” · Click again to delete “{title}” · Try again in {seconds}s · Show · Unarchive “{title}” · Unpin chat · Rename chat · Chats · Archived · Continue · Cancel · Added to Tasks · Added to Calendar · Moved · Open in Rule Editor · Applied · Open · Redesign for {site} · Remove the redesign for {site} · Mail was read in this chat, so Zephium asks before every change. · Always ask · Always allow · Use as reply · Copied · Retry · Stop all · Site redesigns · {site} · Remove · Try again · Jump to the latest · Not now · Open in Work · Continue in Work · Search · Apply · Discard · Turn off · Open site redesigns · Source {n}: {excerpt} · Don't send · Send · Undone

### `features/tasks` (58)

Previous month · Next month · Time · Remove the time · Today · Tomorrow · This weekend · Next week · Created by an agent · More actions · Move up · Move down · Completed · Restore · Clear the selection · Keep “{text}” as words · New task · Date · List · Priority · Remove linked page · Attach this page · Add task · Inbox · No list · Rename · Status · Deadline · Duration · Description · Back to tasks · Open page · Unpin · No estimate · Save my changes · Discard changes · Completed {count} tasks · Undo · Dismiss · Schedule · Delete · Show all tasks · Load more tasks · Close tasks · New list · List name · Save list · Trash · Upcoming · All tasks · Rename list · Remove list · keep tasks in Inbox · Search tasks · View · Board · Subtask title · Remove subtask · Add a subtask…

### `features/tabs` (57)

Group · Go back · Continue anyway · Restart Zephium · Reload · Search for “{text}” · Hide details · Continue to {host} (unsafe) · Spaces — {name} · New Space · Edit {name} · New tab · Edit Space · Name · Emoji · No icon · Symbol {index} · Colour {index} · Follows the theme in Appearance. · Cancel · Delete Space · Delete… · Done · Try again · Untitled tab · Close tab · Stop · Close {title} · Clear tab selection · Close selected tabs · Remove from Essentials · Group selected tabs · Unmute selected tabs · Put selected tabs to sleep · Move to Space · Rename group · Group colour · Ungroup · Close group · Refresh · Duplicate Tab · Copy Link · Bookmark Tab · Add to reading list · Close Tab · Add tab to new group · Move to group · Remove from group · Unmute tab · Add to Essentials · Keep Running in Background · Open in Split View · Unmute Tab · Put tab to sleep · Close Other Tabs · Close Tabs Below · Clear Data for This Site…

### `features/address` (41)

Search {name} · Find on page · Previous match · Next match · Done · Reader view · Translate page · Keep · Remove · Remove from Zephium · Installing… · Close · Cancel · Sign In · Download · Fill Anyway · Wait · Reload · Always allow {site} to open these links · Always allow pop-ups from {site} · Open · Boost · Force dark · Zoom out · Zoom in · Reset · Default · Sans · Serif · Mono · Dyslexia · Show QR Code · Clear data for this site… · Password manager · No preference · {kind}: {device} · Automatic · Reset permissions · Some permissions couldn't be read right now. · Allow · Block

### `features/accounts` (33)

Try again · Back · Mail · Calendar · Remove · Cancel · Sign-in failed · Add account · Add your email account · Email address · Password · Also add my mail · Also add my calendar · Use Zephium's {provider} sign-in · Client ID · Client secret (optional) · Waiting for the browser… · Cancel sign-in · Looking up servers… · Enter servers manually · Server · Port · Security · Username · Done · Testing… · Adding… · SSL/TLS · STARTTLS · Microsoft 365 / Outlook · Google / Gmail · Sign in again to {name} · Try {name} again

### `features/webext` (29)

Get {name} from the Chrome Web Store · Retry · Review · Turn {name} on or off · More for {name} · Keep · Remove · Options · Site access · On all sites it asks for · When you click it · On specific sites… · Remove {site} · example.com · Add site · Done · Click again to remove {name} and its data · Installing… · Deny · Allow · Back to browsing · Install from file · Chrome Web Store · Package file… · Unpacked folder… · Show less · Some features may not work in Zephium · Cancel · Update

### `features/sidebar` (28)

Back to {name} · Close private window · Return to {name}. Your private tabs stay open. · Closes the private window and erases its tabs and everything it kept. · Back to private window · Sidebar options · Toggle sidebar · Back · Forward · Reload · Search or enter an address · New Tab · New Private Window · Reopen Closed Tab · Bookmarks · Settings… · Open PDF… · Bookmark This Page · Add to reading list · Copy Link · Show QR Code · Reader view · Translate page · Screenshot Visible Area · Screenshot Region · Screenshot Full Page · Split View… · Toggle Sidebar

### `features/notes` (27)

Note actions · Restore · Delete Permanently · Unpin · Copy as Markdown · Delete · Undo · Dismiss · New note · Try Again · All notes · Side panel · Close Notes · Search notes · Recently Deleted · Notes · Show Notes Folder · Use Other Version · Keep Mine · Linked from · Paste or type a link · Remove Link · Formatting · Link · Checklist · Link to a note · Create “{name}”

### `features/time` (25)

Length · Start focus · Skip break · End focus? · {minutes} min · Repeat with breaks · Allow 5 minutes · Add a site, like youtube.com · Keep {site} open · Back to browsing · Turn on · Show · Previous day · Next day · Today · All sites · Time by hour · Open site · Shut during focus · No sites yet · Day · Week · See all of Time · Open {title} in Calendar · Join

### `features/pdf` (23)

Hide sub-entries · Go to another place in this PDF · Previous page · Next page · PDFs · Page {page} · Pages and outline · Zoom out · Actual size · Zoom in · Fit to width · Rotate view · Light paper · Find in PDF · Print · Save · Save As · Open PDF · Thumbnails · Outline · Previous match · Next match · Close find

### `features/tools` (21)

New note · Full mode · Close tool · Clear search · Try again · Bookmark This Page · Add Link… · New Folder · Recently Deleted · Unpin · New Note from Page · All notes · Show Notes Folder · Restore · Copy as Markdown · Delete · Show · Active · Time settings · Today · This week

### `features/search` (18)

Search engine and shortcuts · Shortcuts · Edit Shortcuts… · Search with · Open in a mini window · Try again · Actions · Open in Background · Copy Link · Add to Tasks · Search {name} · Clear search · Close tab · New tab · Tasks · Notes · History · Downloads

### `features/bookmarks` (16)

Back · Bookmarks · Add bookmark · Address · Cancel · Add · {count} items · Delete 1 Item · Rename · Delete this folder and its {count} items · Undo · Delete Folder · Open in New Tab · Copy Link · Delete · Open

### `features/downloads` (16)

Try again · Cleaning up… · Clear finished downloads · Open {name} · Allow Access · Change Folder · Keep · Delete · Pause · Retry Download · Cancel · Show in folder · Remove from list · Load more · Show downloads · Dismiss

### `features/reader` (16)

Back to page · Smaller text · Larger text · Pause · Read aloud · Stop · Sans · Serif · Mono · Narrow · Medium · Wide · Auto · Light · Sepia · Dark

### `shared` (16)

Sign in · Install · Cancel · Unmute tab · Colour · Copied · Sort by {column} · Total · Open source in Browse · Choose a date · Previous month · Next month · Hide password · Add colour · Custom colour… · Choose a time

### `features/history` (15)

Clear · Search archived tabs · Restore tab · Remove archived tab · Show fewer · Remove from history · Show more · Back to browsing · Search history · Show · Try again · All history · Last hour · Today · Last 7 days

### `features/blocker` (10)

Undo · Done · Block on this site · Block ads and trackers · Turn on blocking · Hide elements… · Retry site controls · Hidden on this site · Show {name} again · Show all

### `features/dock` (10)

Profile Settings · Switch to {name} · Tools · History · Downloads · Bookmarks · Reading list · Show All Notes · Show All Tasks · Settings…

### `features/onboarding` (9)

Get started · Looking for local models… · Back · Skip setup · Remove {site} · Allow access · Stop · Import · Check again

### `features/media` (8)

Pause · Go to the tab playing {title} · Previous · Next · Unmute tab · Playback position · Picture in picture · Pause and close player

### `features/extensions` (7)

Unpin from sidebar · Manage extensions · Extension action · Use on this site · Pin to sidebar · Options · Remove

### `features/screenshot` (7)

Close · Visible page · Full page · Undo · Redo · Copy · Save…

### `features/userscripts` (7)

Run {name} · Edit {name} · Remove {name} · Add a script · Import a file · Cancel · Save

### `features/mini` (5)

Keep on top · Move this page into Zephium as a tab · Choose a space · Minimize · Close

### `features/reading-list` (5)

Unread · All · Try again · Mark as read · Remove from reading list

### `features/translate` (5)

Open models · Close · Translate to · Show original · Show translation

### `features/mcp-approval` (4)

Stop all AI apps · Deny · Approve · Review

### `features/newtab` (4)

Customize New Tab · Focused · Next event · Due today

### `app/browser` (3)

Toggle sidebar · Cancel · Choose a regular profile to use Work.

### `features/glance` (3)

Open as tab · Open in split · Close

### `features/page-menu` (3)

Page · Bookmark This Page · Copy Link

### `features/permissions` (3)

Allow this time · Never allow · Don't allow

### `features/updates` (3)

See what's new · Something broke? Tell us · Open Software Update

### `features/ai-access` (2)

AI access · Stop all AI apps

### `features/essentials` (2)

Untitled tab · Close {title}

### `features/source` (2)

Back to browsing · Copied

### `features/library` (1)

Back to browsing

### `features/resources` (1)

Back to browsing

### `session` (1)

Side panel

## Clicks without a command

Search of 2026-12-28 over the `onclick`, `onselect` and `onSelect` handlers in
`frame/src`, traced to clipboard, speech and browser storage use; a handler was
not followed one by one. Paths are under `frame/src`. Pure looking is not listed.

| File | Label | Why it matters |
| --- | --- | --- |
| `domain/tabs/tabs.svelte.ts` (menus in `app/browser/Shell.svelte`) | Copy Link (page and tab) | Listed as "command only", but the interface writes the clipboard itself |
| `features/address/components/PageQrCard.svelte` | Copy link | Same |
| `features/bookmarks/components/BookmarksPanel.svelte` | Copy Link | Same |
| `features/search/lib/search-surface.svelte.ts` | Copy Link, copy a result | Same |
| `features/screenshot/components/ScreenshotOverlay.svelte` | Copy | The finished picture reaches the clipboard with no command |
| `features/mail/components/MailPage.svelte` | Copy | Copies mail text with no command |
| `features/notes/components/NoteList.svelte`, `NotesPage.svelte`, `features/tools/components/previews/NotesView.svelte` | Copy as Markdown | Copies a note with no command |
| `features/assist/components/Reply.svelte`, `features/source/components/SourcePage.svelte` | Copy | Copies an answer or page source with no command |
| `features/work/components/compare/Compare.svelte`, `WorkResultInspector.svelte`, `local/CommandRecord.svelte`; `shared/ui/data/Artifact`, `shared/ui/data/Chart` | Copy | Copies results, tables and code with no command |
| `features/settings` (`ThemeColors`, `AboutPage`, `McpServerPage`) | Copy theme, Copy Diagnostics, Copy setup | Same; settings stay without an AI tool |
| `features/reader/components/ReaderView.svelte` | Read aloud, Pause, Stop | Speech is started by the interface, so nothing else can start or stop it |
| `features/work/components/cards/NoteCard.svelte` | Note colour | A lasting choice kept only in the interface's storage, not in the note |

Counted as view only: reader font, size, width and theme (`session/reader.svelte.ts`),
PDF zoom, rotate and light paper, and drawing, undo and redo on a screenshot that
is not yet saved.

## No command, on purpose

These clicks get no command (T-1407 to T-1414). None of them changes stored data in a
way the AI cannot reach already, and a private window must stay closed to it.

| Click | Why there is no command |
| --- | --- |
| Mail: text formatting buttons | They change the text in an editor that is open; a draft by the AI brings its own text |
| Mail: fold and expand folders | View only; the AI reads the folder list whole |
| Calendar: day, week, month, year view | View only; `app_open` opens the calendar on any day |
| Calendar: previous, next, today | The same: `app_open` with a day |
| Calendar: fold the account list | View only |
| Pages: click, type, choose, scroll | The page tools of Ask Zephium and of outside apps do this, with their own questions and limits; a plain command would go around them |
| Screenshot: drawing tools | They work on a picture that is not saved yet, by hand |
| Private window: anything | Nothing in a private window may be read or done by a model |
