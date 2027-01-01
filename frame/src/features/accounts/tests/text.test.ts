import { expect, test } from "vitest";
import * as m from "$shared/i18n/messages";
import type { OAuthFailure } from "$shared/lib/native-call";
import { oauthReasonText, reasonText } from "../lib/text";

test("a copy across accounts is said in its own words, not as bad input", () => {
  const text = reasonText("cross_account");
  expect(text).toBe(m.mail_error_cross_account());
  expect(text).not.toBe(reasonText("invalid_input"));
  expect(text.length).toBeGreaterThan(20);
});

test("missing Google permission is explained plainly", () => {
  const text = oauthReasonText("missing_permission");
  expect(text).toBe(m.oauth_error_missing_permission());
  expect(text).not.toBe(oauthReasonText("denied"));
  expect(text).not.toBe(oauthReasonText("internal"));
});

test("every other sign-in error keeps its text", () => {
  const expected: Record<Exclude<OAuthFailure, "missing_permission">, string> = {
    invalid_input: m.mail_oauth_error_invalid_input(),
    denied: m.mail_oauth_error_denied(),
    rejected: m.mail_oauth_error_rejected(),
    timeout: m.mail_error_timeout(),
    offline: m.mail_error_offline(),
    busy: m.mail_oauth_error_busy(),
    browser_unavailable: m.mail_oauth_error_browser_unavailable(),
    credentials: m.mail_error_credentials(),
    unavailable: m.mail_error_unavailable(),
    cancelled: m.mail_oauth_error_failed(),
    state_mismatch: m.mail_oauth_error_failed(),
    protocol: m.mail_oauth_error_failed(),
    sign_in_required: m.mail_oauth_error_failed(),
    unsupported: m.mail_oauth_error_failed(),
    internal: m.mail_oauth_error_failed(),
  };

  for (const [error, text] of Object.entries(expected) as [
    Exclude<OAuthFailure, "missing_permission">,
    string,
  ][]) {
    expect(oauthReasonText(error)).toBe(text);
  }
});
