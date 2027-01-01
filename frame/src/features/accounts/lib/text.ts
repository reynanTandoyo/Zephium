import * as m from "$shared/i18n/messages";
import type { CalendarFailure, MailFailure, OAuthFailure } from "$shared/lib/native-call";
import type { DirectoryFault } from "$domain/accounts";

/** What the person reads for a failed mail request. */
export function reasonText(error: MailFailure | "no_folder" | "cross_account"): string {
  switch (error) {
    case "cross_account":
      return m.mail_error_cross_account();
    case "invalid_input":
      return m.mail_error_invalid_input();
    case "not_found":
      return m.mail_error_not_found();
    case "offline":
      return m.mail_error_offline();
    case "timeout":
      return m.mail_error_timeout();
    case "tls":
      return m.mail_error_tls();
    case "auth_failed":
      return m.mail_error_auth_failed();
    case "server_rejected":
      return m.mail_error_server_rejected();
    case "address_rejected":
      return m.mail_error_address_rejected();
    case "no_trash":
      return m.mail_error_no_trash();
    case "protocol":
      return m.mail_error_protocol();
    case "too_large":
      return m.mail_error_too_large();
    case "credentials":
      return m.mail_error_credentials();
    case "unsupported":
      return m.mail_error_unsupported();
    case "busy":
      return m.mail_error_busy();
    case "disabled":
      return m.mail_error_disabled();
    case "private":
      return m.mail_error_private();
    case "no_folder":
      return m.mail_error_no_folder();
    case "unavailable":
      return m.mail_error_unavailable();
    case "missing_key":
      return m.mail_error_missing_key();
    case "crypto_unavailable":
      return m.mail_error_crypto_unavailable();
    case "crypto_failed":
      return m.mail_error_crypto_failed();
    case "already_added":
      return m.mail_error_already_added();
    default:
      return m.mail_error_internal();
  }
}

/** What the person reads for a failed sign-in. Server and browser text never gets here. */
export function oauthReasonText(error: OAuthFailure): string {
  switch (error) {
    case "invalid_input":
      return m.mail_oauth_error_invalid_input();
    case "denied":
      return m.mail_oauth_error_denied();
    case "missing_permission":
      return m.oauth_error_missing_permission();
    case "rejected":
      return m.mail_oauth_error_rejected();
    case "timeout":
      return m.mail_error_timeout();
    case "offline":
      return m.mail_error_offline();
    case "busy":
      return m.mail_oauth_error_busy();
    case "browser_unavailable":
      return m.mail_oauth_error_browser_unavailable();
    case "credentials":
      return m.mail_error_credentials();
    case "unavailable":
      return m.mail_error_unavailable();
    default:
      return m.mail_oauth_error_failed();
  }
}

/** What the person reads when the calendar half of a setup failed. */
export function calendarReasonText(error: CalendarFailure): string {
  switch (error) {
    case "network":
    case "timeout":
    case "server":
    case "not_found":
      return m.calendar_fault_network();
    case "unauthorized":
    case "forbidden":
    case "credentials":
      return m.calendar_fault_auth();
    case "conflict":
      return m.calendar_fault_conflict();
    case "insecure":
      return m.calendar_fault_insecure();
    case "invalid_input":
    case "too_large":
    case "limit":
    case "parse":
      return m.calendar_fault_invalid();
    case "read_only":
      return m.calendar_read_only_note();
    case "storage":
      return m.calendar_fault_storage();
    case "unsupported":
      return m.calendar_fault_unsupported();
    case "unavailable":
      return m.calendar_fault_unavailable();
  }
}

/** What the person reads for a failed read or change on either side. */
export const faultText = (fault: DirectoryFault): string =>
  fault.side === "mail" ? reasonText(fault.error) : calendarReasonText(fault.error);
