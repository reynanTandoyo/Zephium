/**
 * Everyday words a person may type for a settings page (`page.<id>`) or a
 * setting (its id), beside its own title and description (T-1220). They are
 * matched, never shown, so they are no interface messages: English and German,
 * whatever the language is. Loaded with the first search (everyday-words).
 */
export const searchWords: Readonly<Record<string, string>> = {
  "appearance.theme": "dark mode light mode night dunkel hell nachtmodus",
  "appearance.sidebar": "vertical tabs side bar seitenleiste vertikale tabs",
  "appearance.motion": "animation animations animationen bewegung",
  "appearance.font-size":
    "text size bigger larger smaller scale schriftgröße textgröße größer kleiner",
  "general.default":
    "make default open links standardbrowser browser email mail calendar kalender e-mail standard-app",
  "general.login": "autostart boot launch startup autostart beim start",
  "general.startup": "restore session reopen tabs launch sitzung wiederherstellen tabs öffnen",
  "general.time-format": "24-hour 24h 12-hour am pm clock 24-stunden uhrzeit uhr",
  "general.home": "homepage start page startseite",
  "tabs.essentials":
    "essentials shortcuts start page pinned sites favorites startseite verknüpfungen angeheftet",
  "general.import":
    "bookmarks favorites favourites chrome edge firefox migrate passwords lesezeichen favoriten importieren",
  "general.export": "bookmarks backup save lesezeichen sichern exportieren",
  "appearance.zoom": "magnify page size bigger vergrößern seitengröße",
  "search.provider": "google duckduckgo bing address bar suchmaschine adressleiste",
  "privacy.blocking": "adblock ad blocker advertising ads popups werbeblocker werbung",
  "blocker.cookie_banners":
    "consent cookie banner notice cookie-banner einwilligung cookie-hinweis",
  "privacy.clear": "delete history cache cookies remove löschen verlauf cache cookies",
  "downloads.path":
    "download folder directory save files downloadordner speichern dateien herunterladen",
  "languages.interface": "language translate english german sprache deutsch englisch",
  "performance.sleep": "ram memory battery slow speed suspend speicher akku langsam schlafen",
  "voice.engine": "voice speech microphone sprache stimme mikrofon diktieren",
  "calendar.work_start": "working hours office arbeitszeit bürozeiten",
  "calendar.work_end": "working hours office arbeitszeit bürozeiten",
  "about.updates": "upgrade new version release aktualisierung neue version",
  "updates.auto-check": "upgrade new version aktualisierung neue version",
  "page.colours":
    "color colour swatch palette highlight labels farbe farben farbpalette markierung",
  "page.privacy":
    "tracking tracker safety incognito private history cookies cookie verlauf sicherheit datenschutz privat inkognito",
  "page.profiles":
    "profile user person avatar work personal switch separate accounts profil benutzer person arbeit privat wechseln getrennte konten",
  "page.work":
    "agent tasks automation assistant screenshots website data agent aufgaben automatisierung assistent",
  "page.skills":
    "skill instructions abilities teach agent recipes fähigkeiten anweisungen agent beibringen",
  "page.memory": "remember forget remembered facts about me merken vergessen erinnerung gedächtnis",
  "page.sites":
    "site access allowed websites agent permissions signed in websitezugriff erlaubte websites agent berechtigungen",
  "page.mcp-server":
    "mcp server claude chatgpt codex ai apps external assistant connect ki apps assistent verbinden schnittstelle",
  "page.mail":
    "email e-mail inbox gmail outlook imap smtp signature alias add account e-mail postfach posteingang signatur konto hinzufügen",
  "page.mail-rules":
    "email e-mail filter filters sorting spam folders automatic e-mail filter sortieren spam ordner automatisch regeln",
  "page.mail-contacts":
    "email e-mail address book addresses people recipients autocomplete e-mail adressbuch adressen kontakte empfänger",
  "page.mail-encryption":
    "email e-mail pgp gpg smime s/mime encrypt sign certificate keys secure e-mail verschlüsseln verschlüsselung signieren zertifikat schlüssel",
  "page.calendar":
    "calendars caldav ical ics subscribe subscription holidays google outlook add kalender abonnieren feiertage abo hinzufügen holiday",
  "page.mcp":
    "mcp connectors integrations cli command line tools github servers plugins verbindungen werkzeuge befehlszeile erweiterungen",
  "page.accounts":
    "account sign in login log in logout google microsoft outlook gmail email password konto konten anmelden abmelden passwort",
  "page.shortcuts":
    "hotkey hotkeys keybinding keyboard keys launcher tastenkürzel tastenkombination tastatur",
  "page.websites":
    "website websites site permission permissions cookies cookie data camera microphone location berechtigung berechtigungen kamera mikrofon standort websitedaten",
  "page.passwords":
    "vpn nordvpn password passwords passkey passkeys bitwarden 1password nordpass lastpass password manager extension extensions add-on addon plugin passwort passwörter kennwort passwortmanager erweiterung erweiterungen",
  "page.ask":
    "ask zephium chat assistant send email automatically python allow approve assistent e-mail senden erlauben",
};
