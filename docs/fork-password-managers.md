# Fork guide: password managers (T-173)

Status: **implemented** for choosing and adding a manager (setup step and
Settings). Whether each one works end to end on Windows is not qualified yet
(T-180). Owner: fork `reynanTandoyo/Zephium`.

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

| Manager | Chrome Web Store id | Works as a plain extension | Needs its desktop app | Status |
| --- | --- | --- | --- | --- |
| Bitwarden | `nngceckbapebfimnlniiiahkandclblb` | yes | only for desktop unlock | offered, to be qualified by T-180 |
| 1Password | `aeblfdkhhhdcdjpifhhbdiojplfjncoa` | yes | only for desktop unlock | offered, to be qualified by T-180 |
| KeePassXC-Browser | `oboonakemofpalcgghocfoadofidjkkk` | yes | always (it talks to KeePassXC) | offered; cannot connect on Windows yet |
| Kee (KeePass 2) | `mmhlniccooihdimnnjhamobppdhaolme` | yes | no, needs the KeePassRPC plugin in KeePass 2 | offered, to be qualified by T-180 |
| Proton Pass | `ghmbeldphafepmbegfdlkpapadhbakde` | yes | no | offered, to be qualified by T-180 |
| Dashlane | `fdjamakpfbbddfjaooikfcpapjohcfmg` | yes | no | offered, to be qualified by T-180 |
| LastPass | `hdokiejnpimakedhajhdlcegeplioahd` | yes | no | offered, to be qualified by T-180 |
| NordPass | `eiaeiblijfjekdanodkjadfinkhbfgcd` | yes | no | offered, to be qualified by T-180 |
| Keeper | `bfogiafebfohielmmehodmfbbebbbpei` | yes | no | offered, to be qualified by T-180 |
| Enpass | `kmcfomidfpdkfieipokbalgegidffkal` | yes | no | offered, to be qualified by T-180 |
| RoboForm | `pnlccmojcmeohlpggmfnbbiapkmbliob` | yes | no | offered, to be qualified by T-180 |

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
