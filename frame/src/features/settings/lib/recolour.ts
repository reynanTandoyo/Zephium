import { calendar } from "$domain/calendar";
import { holdMailStore, keptMailStore, releaseMailStore } from "$domain/mail";
import { preferences } from "$domain/preferences";
import { tabs } from "$domain/tabs";

/** Mail accounts and calendars of this profile that show `from` switch to
 *  `to` (T-911): what deleting a custom colour does to the places using it.
 *  Never throws; it returns what it changed. */
export async function recolour(
  from: string,
  to: string,
): Promise<{ mail: number; calendars: number }> {
  const wanted = from.toLowerCase();
  let mail = 0;
  let calendars = 0;

  const profile = tabs.profile()?.id;
  if (preferences.enabled("mail") && profile) {
    holdMailStore(profile);
    try {
      const store = keptMailStore(profile);
      await store.start();
      if (store.accountsState !== "ready") await store.loadAccounts();
      for (const account of store.accounts) {
        if (account.colour.toLowerCase() !== wanted) continue;
        const saved = await store.updateAccount({
          id: account.id,
          display_name: account.display_name,
          email: account.email,
          imap: account.imap,
          smtp: account.smtp,
          username: account.username,
          colour: to,
          signature: account.signature,
          save_sent_copy: account.save_sent_copy,
          password: null,
          aliases: account.aliases ?? [],
          signature_format: account.signature_format ?? "plain",
        });
        if (saved) mail += 1;
      }
    } catch {
      /* The accounts that did switch stay switched. */
    } finally {
      releaseMailStore(profile);
    }
  }

  if (preferences.enabled("calendar")) {
    try {
      await calendar.init();
      for (const entry of calendar.calendars()) {
        if (entry.color?.toLowerCase() !== wanted) continue;
        const result = await calendar.setDisplay(entry.id, entry.name, to);
        if (result.ok) calendars += 1;
      }
    } catch {
      /* The calendars that did switch stay switched. */
    }
  }
  return { mail, calendars };
}
