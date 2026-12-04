/** The standalone browser VPN extensions Zephium offers in setup and in
 * Settings (T-250). Each is an ordinary MV3 Chrome Web Store extension
 * installed through the normal review (Windows WebView2 supports chrome.proxy). */
export const VPN_EXTENSIONS = [
  { id: "jplgfhpmjnbbaofldgmmachhngoikdic", name: "Proton VPN" },
  { id: "fjoaledfpmneenckfbpdfhkmimnjocfa", name: "NordVPN" },
  { id: "ailoabdmgclmfmhdagmlohpjlbpffblp", name: "Surfshark" },
  { id: "hnmpcagpplmpfojmgmnngilcnanddlhb", name: "Windscribe" },
  { id: "omdakjcmkglenbhjadbccaookpfjihpa", name: "TunnelBear" },
  { id: "jplnlifepflhkbkgonidnobkakhmpnmh", name: "Private Internet Access" },
] as const;

export type VpnExtensionId = (typeof VPN_EXTENSIONS)[number]["id"];

export const isVpnExtension = (id: string): id is VpnExtensionId =>
  VPN_EXTENSIONS.some((vpn) => vpn.id === id);

export const vpnExtensionListing = (id: VpnExtensionId): string =>
  `https://chromewebstore.google.com/detail/${id}`;
