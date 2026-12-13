# Fork guide: password managers (T-173)

Status: **implemented** for choosing and adding a manager (setup step and
Settings). Bitwarden is checked end to end on Windows (see Results below); the
other managers are not. Owner: fork `reynanTandoyo/Zephium`.

This page says which password managers Zephium Custom offers, how a person
gets one, and what does and does not work on Windows. Nothing is built into
Zephium: every manager is its ordinary Chrome Web Store extension, installed
through the same permission review as any other extension.

## What it is

Zephium offers eleven popular password managers (DEC-015, DEC-016). Setup asks
which one the person uses; Settings lets them add, switch off, open the options
of, or remove one later. The list lives in one place,
`frame/src/domain/extensions/password-managers.ts`, which setup
(`features/onboarding`) and Settings (`features/settings`) both read. The same
extensions also appear in the extension catalog (`features/webext/lib/catalog.ts`).

## The managers

| Manager           | Chrome Web Store id                | Works as a plain extension | Needs its desktop app                        | Status                                 |
| ----------------- | ---------------------------------- | -------------------------- | -------------------------------------------- | -------------------------------------- |
| Bitwarden         | `nngceckbapebfimnlniiiahkandclblb` | yes                        | only for desktop unlock                      | offered, to be qualified by T-180      |
| 1Password         | `aeblfdkhhhdcdjpifhhbdiojplfjncoa` | yes                        | only for desktop unlock                      | offered, to be qualified by T-180      |
| KeePassXC-Browser | `oboonakemofpalcgghocfoadofidjkkk` | yes                        | always (it talks to KeePassXC)               | offered; cannot connect on Windows yet |
| Kee (KeePass 2)   | `mmhlniccooihdimnnjhamobppdhaolme` | yes                        | no, needs the KeePassRPC plugin in KeePass 2 | offered, to be qualified by T-180      |
| Proton Pass       | `ghmbeldphafepmbegfdlkpapadhbakde` | yes                        | no                                           | offered, to be qualified by T-180      |
| Dashlane          | `fdjamakpfbbddfjaooikfcpapjohcfmg` | yes                        | no                                           | offered, to be qualified by T-180      |
| LastPass          | `hdokiejnpimakedhajhdlcegeplioahd` | yes                        | no                                           | offered, to be qualified by T-180      |
| NordPass          | `eiaeiblijfjekdanodkjadfinkhbfgcd` | yes                        | no                                           | offered, to be qualified by T-180      |
| Keeper            | `bfogiafebfohielmmehodmfbbebbbpei` | yes                        | no                                           | offered, to be qualified by T-180      |
| Enpass            | `kmcfomidfpdkfieipokbalgegidffkal` | yes                        | no                                           | offered, to be qualified by T-180      |
| RoboForm          | `pnlccmojcmeohlpggmfnbbiapkmbliob` | yes                        | no                                           | offered, to be qualified by T-180      |

"Works as a plain extension" means the extension fills, saves and generates
logins on its own after the person signs in. Two managers also have a desktop
app they can use for unlock; that link needs native messaging, which is off
(see KeePassXC below).

## Choosing in setup

The setup step after Essentials shows the managers as a grid with a **None**
choice. Nothing is installed from setup. When setup finishes, Zephium opens the
chosen manager's Chrome Web Store page in a new tab. The person then clicks
**Add to Zephium**, sees the normal permission review, and confirms it. Choosing
None, or skipping the step, opens nothing.

## Changing in Settings

**Settings > Privacy > Password manager** lists the managers that are installed,
each as a row "Use <name>" with an on/off switch, **Options** (when it has any)
and **Remove** (a second click confirms, because removal deletes the extension's
data), and a second row "Show its button in the sidebar" with a switch. That
row is always there and only disabled while the manager is off, so nothing
moves. There is no Open button: the manager is opened from its sidebar button
(an Open button here froze the app). Below that, a list of the
managers that are not installed with an **Add** button, which opens the store
page in a new tab and closes Settings. The review is the same as in setup.

## Results on Windows (T-180)

Checked on the installed Zephium Custom on Windows 11, 2026-12-11 to
2026-12-13, with the person's own Bitwarden account (unlocked by the person;
agents never type a master password). macOS was not checked.

| Bitwarden function                          | Result                                                             |
| ------------------------------------------- | ------------------------------------------------------------------ |
| Sidebar button and popup                    | works: lock screen, then the vault with autofill suggestions       |
| Unlock in the popup                         | works (done by the person)                                         |
| Inline autofill menu in a login field       | works: lists the site's logins; picking one fills name and password |
| Right-click menu                            | works: Bitwarden submenu                                           |
| Password generator                          | works                                                              |
| Save a new login                            | works: the "Save login" card appears                               |
| Passkey sign-in                             | works since T-769; Windows' own passkey dialog is never used (DEC-082) |
| Extension and account after a restart       | works: the vault comes back locked for the same account            |
| Two-factor codes (TOTP)                     | not checked: the person keeps 2FA on the phone (DEC-079)           |

The other ten managers are offered but were not checked: the person uses only
Bitwarden and has no account with them. KeePass 2 with Kee is left for later
(DEC-071); KeePassXC cannot connect on Windows (below). Two managers side by
side (T-514) was not checked for the same reason.

## KeePassXC

KeePassXC-Browser talks to the KeePassXC desktop app through native messaging.
Native messaging is switched off in Zephium on Windows, and the person decided to
skip it for now (DEC-017, T-177). So KeePassXC-Browser can be installed but
**cannot connect to its app on Windows yet**; setup and Settings say so next to
it. Use Kee with KeePass 2 (below), or another manager, until this changes.

## KeePass 2 with Kee and the KeePassRPC plugin

Kee connects to KeePass 2 through the **KeePassRPC** plugin, not through native
messaging, so it needs no desktop-app link in Zephium. In KeePass 2 install the
plugin from <https://github.com/kee-org/keepassrpc>, restart KeePass, then add
Kee from Zephium (Settings or setup) and follow Kee's own pairing steps.

## Where the manager lives, and how to open it

A password manager is an ordinary extension with a toolbar button. Zephium has no
toolbar, so the button sits in two places:

- **In the pinned spot of the sidebar**: a row directly above the Essentials at
  the foot of the wide sidebar, and a column directly above the Essentials in the
  compact rail. The row exists only while something is pinned and the dock grows
  upwards, so the Essentials never move. A manager is **pinned automatically**
  the moment it finishes installing through the Add flow, and managers that were
  already installed unpinned are pinned once at startup (a stored flag, so a
  later unpin is respected). Other extensions are not pinned automatically.
- **In the extensions tray** that hangs from the address field, one row per
  extension with a pin icon. Unpin the manager there (or with the switch in
  Settings) and it stays unpinned: the pin is the saved native flag and is only
  set once, at install. At most three extensions can be pinned.

To open it: click its sidebar button or its row in the tray. The popup is the
extension's own page in a native window; the frame cannot restyle it, only the
button it hangs from (app tokens). The popup is where the person signs in (the
manager's own sign-in or master password, which only the popup asks for) and
where the vault, fill and generate live. Setup tells the person the same: after
adding, the button is above the Essentials.

## Unlocking

Every manager above can be unlocked in its own popup (its account sign-in or
master password). That is the supported way to unlock in Zephium. Unlocking
through a desktop app (a fingerprint or Windows Hello prompt in the app, for
example) needs native messaging and is not available on Windows for now.

## Where to look in the code

- `frame/src/domain/extensions/password-managers.ts`: the list, store links
- `frame/src/features/onboarding/components/steps/Passwords.svelte`: setup step
- `frame/src/features/settings/components/PasswordManagerGroup.svelte`: Settings
  (use switch, pin switch, Options, Remove)
- `frame/src/domain/webext/webext.svelte.ts` (`confirm`): pins a manager after install
- `frame/src/features/extensions/components/{PinnedExtensions,ExtensionActions}.svelte`:
  the sidebar button and the tray
- `frame/src/features/webext/lib/catalog.ts`: the extension catalog entries
- [docs/extensions-user-guide.md](extensions-user-guide.md) and
  [docs/windows-extension-qa.md](windows-extension-qa.md) for extensions in general

## Using several managers

This is the design for letting the person choose which manager acts on a
website (T-317). It is not built yet. The code facts below were read in the
worktree on Windows; nothing was run for this section.

### What happens today

Each manager is an ordinary extension. Its content scripts run on the sites its
manifest allows and draw their own inline autofill icon and menu on each login
field. With two managers on the same site, both can draw on the same field, and
one can block the other. Zephium itself does not read the page, and this design
adds no page reading.

### The decision

- A preferred manager per site, and an optional default, are stored per profile
  in the desktop registry (`ManagerPrefs`, T-481).
- Enforcement uses only `narrow_hosts` in `crates/zephium-webext/src/windows.rs`.
  Windows package preparation (`prepare(dir, Some(sites))`, reached from
  `prepare_package` in `desktop/src/webext/imp/platform.rs` for `Access::Sites`)
  intersects `host_permissions`, `optional_host_permissions` and the match
  patterns of `content_scripts` with the allow list, drops content scripts that
  match no allowed site, and writes `access_revision(sites)` into the ready file.
  A changed list therefore gives a new revision, and the package is prepared
  again.
- `exclude_matches` is not used. Narrowing leaves it untouched, and no exclusion
  function, parameter or second enforcement path is added. The experiment that
  was to show whether scripted injection respects a manifest exclusion (T-513)
  was dropped: it needs a hand run on Windows that workers cannot do, and this
  design does not depend on its result. The native check with Bitwarden and a
  second manager is the human task T-514.
- A manager's access becomes an allow list (`Access::Sites`) holding exactly the
  sites it may act on. `Access::All`, which means no narrowing, is what every
  manager has today. `Access::Click` is refused on Windows.

### What an allow list can and cannot enforce

Narrowing can only remove access. A manifest can name the sites a manager may
use, but it cannot name the sites it may not use.

- It can take a manager that is already limited to a list of sites and remove
  one site from that list. The manager then has no content script and no host
  access on that site.
- It cannot switch off one site for a manager that keeps access to every site
  (`Access::All`). Keeping it off that one site would need a list of all the
  other sites, which a manifest cannot express. The only way is to replace its
  all-sites access by a list of sites, which changes every other site too.

### The default, and the answer to T-493

The question was whether, with a default manager set, the other managers may
lose their access to websites everywhere, replacing the site access they have
today. The recorded answer is no. It is a safe default chosen by Claude for the
person to change (T-493): only the sites the person names are switched over, and
nothing else changes.

That answer limits what can be built. A default does not take access away on
sites that have no entry, and an all-sites manager cannot be kept off a named
site by narrowing. So a per-site choice can only hold for a manager that is
already limited to sites. The rule in the T-482 text that gives other managers
only the named sites when a default is set is the global change that T-493
declined by default. It must not be built until the person says yes. The person
needs to decide this before T-482 is built.

Rules in force now:

1. With no default and no entry for a site, every manager keeps its access.
2. A site entry names the manager that acts on that site. On that site, every
   other manager that is already limited to a list of sites loses the site from
   its list. A manager with all-sites access keeps it, and Settings must say so.
3. A default on its own changes no other manager's access. It is stored and
   shown, and what it may do beyond that waits for the person's decision above.
4. When a choice first replaces a manager's access, the previous access is saved
   (`saved_access`). It is restored exactly when the choice ends (the entry is
   removed or the default is cleared) or the manager leaves the list. An
   existing saved entry is never overwritten.
5. Lists are sorted and without duplicates, so the same choice always gives the
   same revision.

### Limits

- A manifest can only narrow host access. `host_permissions` cannot be excluded,
  and a site is kept off only through the content scripts and the host lists.
  Narrowing also drops `activeTab` from the permissions and turns
  `declarativeNetRequest` into `declarativeNetRequestWithHostAccess`, which needs
  host access.
- The popup is an extension page, not a content script, so it stays available on
  every site. This is expected from the design; the native check (T-514) confirms
  it.
- Unlock through a desktop app stays out of scope (DEC-017).
- The feature is Windows only. Access narrowing is a Windows package step. On
  macOS `prepare_package` ignores the access plan, the command answers
  unsupported, and the frame hides the feature (T-481 and T-484 to T-487). macOS
  was not checked for this design.
- Keyboard shortcuts per manager are not possible yet, because `chrome.commands`
  is not implemented. The name appears only in the namespace list in
  `crates/zephium-webext/src/prepare.rs`, and no crate implements it.

### Test list

- `narrow_hosts` (Rust, T-480): a content script that matches no allowed site is
  removed; `host_permissions` and `optional_host_permissions` are intersected;
  `activeTab` is dropped and `declarativeNetRequest` becomes
  `declarativeNetRequestWithHostAccess`; an empty site list removes every content
  script and host grant; an existing `exclude_matches` is kept untouched;
  `access_revision` changes when the list changes and is the same for an
  unchanged list; invalid hosts (`a/b`, `x:1`, `*.com`, empty) are refused.
- Desktop registry and plan (Rust, T-481 and T-482): a valid set round-trips
  through the registry file; an old registry without the field loads with empty
  preferences; an invalid host, an unknown id, 17 managers, 65 sites and a default
  outside the list are refused; the plan follows rules 1 to 5; a manager not in
  the list is untouched; saved access is restored after the choice ends and after
  removal; an existing saved entry is never overwritten.
- Frame domain (unit, T-484): `setPreferred` sends the right preferences; `null`
  removes; `setDefault` works; a refused command restores the previous state; more
  than 64 sites are refused locally; `preferredFor` returns the entry.
- Frame components (T-485 to T-487): the Settings section, the site menu row and
  the pinned entry appear only with two or more managers and only on Windows; the
  rectangles of the rows around them do not move; German and Russian text fits;
  dark and light themes; keyboard only.
- Human check (T-514): Bitwarden with a second manager on Windows, per-site choice
  on and off. No worker runs this.
