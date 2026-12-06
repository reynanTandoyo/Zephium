import { expect, test } from "vitest";
import * as m from "$shared/i18n/messages";
import { reasonText } from "../lib/text";

test("a copy across accounts is said in its own words, not as bad input", () => {
  const text = reasonText("cross_account");
  expect(text).toBe(m.mail_error_cross_account());
  expect(text).not.toBe(reasonText("invalid_input"));
  expect(text.length).toBeGreaterThan(20);
});
