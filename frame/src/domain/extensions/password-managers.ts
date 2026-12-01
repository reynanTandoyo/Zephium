/** The password managers Zephium offers in setup and in Settings. Each is an
 * ordinary Chrome Web Store extension installed through the normal review. */
export const PASSWORD_MANAGERS = [
  { id: "nngceckbapebfimnlniiiahkandclblb", name: "Bitwarden" },
  { id: "aeblfdkhhhdcdjpifhhbdiojplfjncoa", name: "1Password" },
  { id: "oboonakemofpalcgghocfoadofidjkkk", name: "KeePassXC-Browser" },
  { id: "mmhlniccooihdimnnjhamobppdhaolme", name: "Kee (KeePass 2)" },
  { id: "ghmbeldphafepmbegfdlkpapadhbakde", name: "Proton Pass" },
  { id: "fdjamakpfbbddfjaooikfcpapjohcfmg", name: "Dashlane" },
  { id: "hdokiejnpimakedhajhdlcegeplioahd", name: "LastPass" },
  { id: "eiaeiblijfjekdanodkjadfinkhbfgcd", name: "NordPass" },
  { id: "bfogiafebfohielmmehodmfbbebbbpei", name: "Keeper" },
  { id: "kmcfomidfpdkfieipokbalgegidffkal", name: "Enpass" },
  { id: "pnlccmojcmeohlpggmfnbbiapkmbliob", name: "RoboForm" },
] as const;

export type PasswordManagerId = (typeof PASSWORD_MANAGERS)[number]["id"];

export const isPasswordManager = (id: string): id is PasswordManagerId =>
  PASSWORD_MANAGERS.some((manager) => manager.id === id);

export const passwordManagerListing = (id: PasswordManagerId): string =>
  `https://chromewebstore.google.com/detail/${id}`;
