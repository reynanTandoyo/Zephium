import { CodeIcon, Globe02Icon, Pdf01Icon, PuzzleIcon } from "@hugeicons/core-free-icons";
import type { TabContentView } from "$shared/ipc/bindings";

/** What a tab wears while its site supplies no icon of its own. An
 *  extension's own page (`chrome-extension://…`) is an extension's, not a
 *  site's, until native delivers that extension's icon (T-778). */
export function tabFallbackIcon(content: TabContentView | undefined, url?: string | null) {
  if (content === "extensions" || content === "extension_owned") return PuzzleIcon;
  if (url?.startsWith("chrome-extension:")) return PuzzleIcon;
  if (content === "pdf") return Pdf01Icon;
  return content === "source" ? CodeIcon : Globe02Icon;
}
