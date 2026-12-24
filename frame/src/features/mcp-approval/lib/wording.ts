import * as m from "$shared/i18n/messages";
import { getLocale } from "$shared/i18n/runtime";

// Rust sends the adapters' own words in English. These closed maps put the
// known ones in the person's language; any other text is shown as it comes, so
// nothing from a page or a message is ever rewritten.
type Words = ReadonlyMap<string, () => string>;

const LABELS: Words = new Map([
  ["Send this email", m.mcp_approval_word_send_email],
  ["Save a draft", m.mcp_approval_word_save_draft],
  ["Delete a calendar event", m.mcp_approval_word_delete_event],
  ["Answer a calendar invitation", m.mcp_approval_word_answer_invitation],
  ["Click in the app's tab", m.mcp_approval_word_click],
  ["Type in the app's tab", m.mcp_approval_word_type],
  ["Choose an option in the app's tab", m.mcp_approval_word_choose],
]);

const NAMES: Words = new Map([
  ["From", m.mcp_approval_word_from],
  ["To", m.mcp_approval_word_to],
  ["Cc", m.mcp_approval_word_cc],
  ["Subject", m.mcp_approval_word_subject],
  ["In reply to", m.mcp_approval_word_in_reply_to],
  ["Event", m.mcp_approval_word_event],
  ["When", m.mcp_approval_word_when],
  ["Organizer", m.mcp_approval_word_organizer],
  ["Response", m.mcp_approval_word_response],
  ["Calendar", m.mcp_approval_word_calendar],
  ["Site", m.mcp_approval_word_site],
  ["Action", m.mcp_approval_word_action],
  ["Reason", m.mcp_approval_word_reason],
]);

const VALUES: ReadonlyMap<string, Words> = new Map([
  [
    "Response",
    new Map([
      ["Accept", m.mcp_approval_word_accept],
      ["Tentative", m.mcp_approval_word_tentative],
      ["Decline", m.mcp_approval_word_decline],
    ]),
  ],
  [
    "Reason",
    new Map([
      ["This may submit, send, save or delete something.", m.mcp_approval_word_reason_submit],
      ["This page asks for a password or a code.", m.mcp_approval_word_reason_sign_in],
      ["This may buy or pay for something.", m.mcp_approval_word_reason_purchase],
    ]),
  ],
]);

// Languages whose title sentence continues into the action.
const SMALL_FIRST = ["en", "de", "es", "fr", "it", "pt-BR", "ru", "uk"];

const say = (words: Words | undefined, text: string) => words?.get(text)?.() ?? text;

/** What the app wants to do, standing alone. */
export const actionText = (label: string) => say(LABELS, label);

/** What the app wants to do, inside the title sentence. */
export function actionInTitle(label: string) {
  const text = actionText(label);
  const locale = getLocale() as string;
  // A second capital means an abbreviation, which keeps its first one.
  const second = text.charAt(1);
  if (!SMALL_FIRST.includes(locale) || second !== second.toLocaleLowerCase(locale)) return text;
  return text.charAt(0).toLocaleLowerCase(locale) + text.slice(1);
}

export const rowName = (name: string) => say(NAMES, name);

export const rowValue = (name: string, value: string) => say(VALUES.get(name), value);
