/**
 * Everyday words a person may type for a settings page or a setting, beside its
 * own title and description (T-1220). They are matched, never shown, so they
 * are no interface messages: English and German, whatever the language is.
 */
export const searchWords = {
  pageColours: "color colour swatch palette highlight labels farbe farben farbpalette markierung",
  pageProfiles:
    "profile user person avatar work personal switch separate accounts profil benutzer person arbeit privat wechseln getrennte konten",
  pageWork:
    "agent tasks automation assistant screenshots website data agent aufgaben automatisierung assistent",
  pageSkills:
    "skill instructions abilities teach agent recipes fähigkeiten anweisungen agent beibringen",
  pageMemory: "remember forget remembered facts about me merken vergessen erinnerung gedächtnis",
  pageSites:
    "site access allowed websites agent permissions signed in websitezugriff erlaubte websites agent berechtigungen",
  pageMcpServer:
    "mcp server claude chatgpt codex ai apps external assistant connect ki apps assistent verbinden schnittstelle",
  pageMail:
    "email e-mail inbox gmail outlook imap smtp signature alias add account e-mail postfach posteingang signatur konto hinzufügen",
  pageMailRules:
    "email e-mail filter filters sorting spam folders automatic e-mail filter sortieren spam ordner automatisch regeln",
  pageMailContacts:
    "email e-mail address book addresses people recipients autocomplete e-mail adressbuch adressen kontakte empfänger",
  pageMailEncryption:
    "email e-mail pgp gpg smime s/mime encrypt sign certificate keys secure e-mail verschlüsseln verschlüsselung signieren zertifikat schlüssel",
  pageCalendar:
    "calendars caldav ical ics subscribe subscription holidays google outlook add kalender abonnieren feiertage abo hinzufügen holiday",
  pageAccounts:
    "account sign in login log in logout google microsoft outlook gmail email password konto konten anmelden abmelden passwort",
  pageMcp:
    "mcp connectors integrations cli command line tools github servers plugins verbindungen werkzeuge befehlszeile erweiterungen",
  pagePrivacy:
    "vpn tracking tracker safety incognito private history cookies cookie verlauf sicherheit datenschutz privat inkognito",
  pageShortcuts:
    "hotkey hotkeys keybinding keyboard keys launcher tastenkürzel tastenkombination tastatur",
  appearanceTheme: "dark mode light mode night dunkel hell nachtmodus",
  appearanceFontSize: "text size bigger larger smaller scale schriftgröße textgröße größer kleiner",
  appearanceZoom: "magnify page size bigger vergrößern seitengröße",
  appearanceSidebar: "vertical tabs side bar seitenleiste vertikale tabs",
  appearanceMotion: "animation animations animationen bewegung",
  privacyBlocking: "adblock ad blocker advertising ads popups werbeblocker werbung",
  privacyClear: "delete history cache cookies remove löschen verlauf cache cookies",
  generalDefault: "make default open links standardbrowser",
  generalLogin: "autostart boot launch startup autostart beim start",
  generalStartup: "restore session reopen tabs launch sitzung wiederherstellen tabs öffnen",
  generalImport:
    "bookmarks favorites favourites chrome edge firefox migrate passwords lesezeichen favoriten importieren",
  generalExport: "bookmarks backup save lesezeichen sichern exportieren",
  generalHome: "homepage start page startseite",
  downloadsPath:
    "download folder directory save files downloadordner speichern dateien herunterladen",
  languagesInterface: "language translate english german sprache deutsch englisch",
  performanceSleep: "ram memory battery slow speed suspend speicher akku langsam schlafen",
  searchProvider: "google duckduckgo bing address bar suchmaschine adressleiste",
  updatesAutoCheck: "upgrade new version aktualisierung neue version",
  aboutUpdates: "upgrade new version release aktualisierung neue version",
  voiceEngine: "voice speech microphone sprache stimme mikrofon diktieren",
  generalTimeFormat: "24-hour 24h 12-hour am pm clock 24-stunden uhrzeit uhr",
  calendarWorkStart: "working hours office arbeitszeit bürozeiten",
  calendarWorkEnd: "working hours office arbeitszeit bürozeiten",
  pageWebsites:
    "website websites site permission permissions cookies cookie data camera microphone location berechtigung berechtigungen kamera mikrofon standort websitedaten",
  pagePasswords:
    "password passwords passkey passkeys bitwarden 1password nordpass lastpass password manager extension extensions add-on addon plugin passwort passwörter kennwort passwortmanager erweiterung erweiterungen",
  pageAsk:
    "ask zephium chat assistant send email automatically python allow approve assistent e-mail senden erlauben",
} as const;
