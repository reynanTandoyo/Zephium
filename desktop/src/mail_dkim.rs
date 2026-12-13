//! Fork-owned (T-749, DEC-078): believes a Google invitation for an event on
//! a secondary (group) calendar. Google sends those From the owner's own
//! address while the ORGANIZER is the calendar's
//! `…@group.calendar.google.com` address, so the From check cannot match.
//! Here the stored message is read again and its DKIM signature by
//! `google.com` is checked (`zephium_mail::dkim`); an `Authentication-Results`
//! header is never trusted. Calendar decides what a verified message vouches
//! for (`Invitation::vouched_by_google`).

use super::*;
use zephium_mail::dkim::{self, TxtLookup};

/// The only domain whose signature is checked here.
const GOOGLE: &str = "google.com";
/// How long reading the message and checking its signature may take.
const CHECK_TIMEOUT: Duration = Duration::from_secs(20);
/// TXT records and strings read from one DNS answer.
#[cfg(target_os = "windows")]
const MAX_RECORDS: usize = 8;
#[cfg(target_os = "windows")]
const MAX_STRINGS: usize = 64;

/// The stored message an invitation was read from, so its signature can be
/// checked: `calendar_invitation_parse` takes it next to the part's bytes.
#[derive(Clone, Debug, Serialize, Deserialize, specta::Type, Eq, PartialEq)]
pub(crate) struct CalendarInvitationMessageV1 {
    pub(crate) account: String,
    pub(crate) folder: String,
    pub(crate) uid: u32,
    /// The calendar part, as for `mail_invitation_bytes`. The signature
    /// check does not use it: the server's part numbers (BODYSTRUCTURE) are
    /// not this parser's, so every signed calendar part is compared instead.
    pub(crate) part: u32,
}

/// What Google signed: the bytes of the message's calendar parts and the
/// signed To/Cc addresses.
pub(crate) struct GoogleSigned {
    pub(crate) calendar_parts: Vec<Vec<u8>>,
    pub(crate) recipients: Vec<String>,
}

/// Whether Google vouches for `invitation`, read from `message`: its
/// organizer is a Google group calendar, the message carries a valid DKIM
/// signature by `google.com`, the signed calendar part is the same
/// invitation, and the signed To/Cc names one of `own` (so a signed
/// invitation sent to someone else cannot be replayed to this person).
pub(crate) async fn google_vouches(
    invitation: &zephium_calendar::invite::Invitation,
    own: &[String],
    message: &CalendarInvitationMessageV1,
) -> bool {
    if !invitation.google_group_calendar_organizer() {
        return false;
    }
    let Some(signed) = google_signed(&message.account, &message.folder, message.uid).await else {
        return false;
    };
    vouched(invitation, own, &signed)
}

fn vouched(
    invitation: &zephium_calendar::invite::Invitation,
    own: &[String],
    signed: &GoogleSigned,
) -> bool {
    signed.calendar_parts.iter().any(|part| {
        zephium_calendar::invite::parse(part).is_ok_and(|from_signed| from_signed == *invitation)
    }) && invitation.vouched_by_google(&signed.recipients, own)
}

/// Reads message `uid` of `folder` and returns its calendar parts when
/// the message carries a valid DKIM signature by `google.com`. `None` for
/// every refusal (no or failed signature, other signer, no such part, Mail
/// off, timeout); only a closed outcome is logged.
pub(crate) async fn google_signed(account: &str, folder: &str, uid: u32) -> Option<GoogleSigned> {
    let outcome = tokio::time::timeout(CHECK_TIMEOUT, async {
        if !enabled() {
            return None;
        }
        let account = load_account(account).await.ok()?;
        let Ok(raw) = runtime().engine.raw_message(&account, folder, uid).await else {
            write_diagnostic(format_args!("mail: invitation_dkim reason=fetch_failed"));
            return None;
        };
        tokio::task::spawn_blocking(move || {
            let checked = check(&raw, &SystemDns);
            if let Err(reason) = &checked {
                let (signatures, google, gmail) = dkim::signers(&raw);
                // Closed codes and counts only: never an address or domain
                // other than the two named.
                write_diagnostic(format_args!(
                    "mail: invitation_dkim reason={reason} signatures={signatures} \
                     google={google} gmail={gmail} bytes={}",
                    raw.len()
                ));
            }
            checked.ok()
        })
        .await
        .ok()?
    })
    .await
    .unwrap_or_else(|_| {
        write_diagnostic(format_args!("mail: invitation_dkim reason=timeout"));
        None
    });
    log("invitation_dkim", outcome.is_some());
    outcome
}

/// Why it was refused is a closed code (`dkim::Failure::code` or a part
/// problem), for the diagnostics line.
fn check(raw: &[u8], lookup: &dyn TxtLookup) -> Result<GoogleSigned, &'static str> {
    let calendar_parts = zephium_mail::mime::calendar_parts(raw);
    if calendar_parts.is_empty() {
        return Err("no_calendar_part");
    }
    let verified = dkim::verify_domain(raw, GOOGLE, lookup).map_err(dkim::Failure::code)?;
    Ok(GoogleSigned {
        calendar_parts,
        recipients: verified.signed_recipients(),
    })
}

/// TXT lookups through the system resolver.
struct SystemDns;

impl TxtLookup for SystemDns {
    #[cfg(target_os = "windows")]
    fn txt(&self, name: &str) -> Option<Vec<Vec<u8>>> {
        windows_txt(name)
    }

    #[cfg(target_os = "macos")]
    fn txt(&self, name: &str) -> Option<Vec<Vec<u8>>> {
        dig_txt(name)
    }

    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    fn txt(&self, _name: &str) -> Option<Vec<Vec<u8>>> {
        None
    }
}

#[cfg(target_os = "windows")]
fn windows_txt(name: &str) -> Option<Vec<Vec<u8>>> {
    use windows::core::{PCSTR, PSTR};
    use windows::Win32::NetworkManagement::Dns::{
        DnsFree, DnsFreeRecordList, DnsQuery_UTF8, DNS_QUERY_STANDARD, DNS_RECORDA, DNS_TYPE_TEXT,
    };

    let name = std::ffi::CString::new(name).ok()?;
    let mut results: *mut DNS_RECORDA = std::ptr::null_mut();
    // SAFETY: `name` is a NUL-terminated string that outlives the call and
    // `results` is a valid out pointer; the list is freed below.
    let status = unsafe {
        DnsQuery_UTF8(
            PCSTR(name.as_ptr().cast()),
            DNS_TYPE_TEXT,
            DNS_QUERY_STANDARD,
            None,
            &mut results,
            None,
        )
    };
    if status.0 != 0 || results.is_null() {
        return None;
    }
    let mut records = Vec::new();
    let mut at = results;
    let mut seen = 0;
    while !at.is_null() && seen < MAX_RECORDS * 4 {
        seen += 1;
        // SAFETY: `at` is a record of the list DnsQuery returned, alive until
        // DnsFree; a TXT record's data is a DNS_TXT_DATAA whose string array
        // holds `dwStringCount` NUL-terminated strings.
        unsafe {
            if (*at).wType == DNS_TYPE_TEXT.0 && records.len() < MAX_RECORDS {
                let data = std::ptr::addr_of!((*at).Data.TXT);
                let count = ((*data).dwStringCount as usize).min(MAX_STRINGS);
                let strings = std::ptr::addr_of!((*data).pStringArray).cast::<PSTR>();
                let mut record = Vec::new();
                for index in 0..count {
                    let text = *strings.add(index);
                    if !text.is_null() {
                        record.extend_from_slice(
                            std::ffi::CStr::from_ptr(text.0.cast_const().cast()).to_bytes(),
                        );
                    }
                }
                records.push(record);
            }
            at = (*at).pNext;
        }
    }
    // SAFETY: `results` came from DnsQuery_UTF8 and is freed once.
    unsafe { DnsFree(Some(results.cast_const().cast()), DnsFreeRecordList) };
    (!records.is_empty()).then_some(records)
}

#[cfg(target_os = "macos")]
fn dig_txt(name: &str) -> Option<Vec<Vec<u8>>> {
    use std::process::{Command, Stdio};
    // The name was checked by `dkim` (letters, digits, '-', '_', dots); never
    // let it read as an option.
    if name.starts_with('-') {
        return None;
    }
    let output = Command::new("/usr/bin/dig")
        .args(["+short", "+time=3", "+tries=2", "TXT", name])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    if !output.status.success() || output.stdout.len() > 64 * 1024 {
        return None;
    }
    let records = dkim::txt_from_dig(&String::from_utf8_lossy(&output.stdout));
    (!records.is_empty()).then_some(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A lookup that finds no key.
    struct NoDns;

    impl TxtLookup for NoDns {
        fn txt(&self, _name: &str) -> Option<Vec<Vec<u8>>> {
            None
        }
    }

    const INVITATION: &str = "From: owner@gmail.com\r\n\
To: me@example.org\r\n\
Subject: Invitation\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/mixed; boundary=\"b\"\r\n\
\r\n\
--b\r\n\
Content-Type: text/plain\r\n\
\r\n\
Hello\r\n\
--b\r\n\
Content-Type: text/calendar; method=REQUEST\r\n\
Content-Disposition: attachment; filename=\"invite.ics\"\r\n\
\r\n\
BEGIN:VCALENDAR\r\n\
END:VCALENDAR\r\n\
--b--\r\n";

    fn any_part(raw: &str) -> bool {
        check(raw.as_bytes(), &NoDns).is_ok()
    }

    #[test]
    fn an_unsigned_invitation_is_not_believed() {
        assert!(!any_part(INVITATION));
    }

    #[test]
    fn a_forged_google_signature_or_results_header_is_not_believed() {
        let forged = format!(
            "DKIM-Signature: v=1; a=rsa-sha256; c=relaxed/relaxed; d=google.com; \
             s=20230601; h=from:to:subject; bh=AAAA; b=AAAA\r\n\
             Authentication-Results: mx.example.org; dkim=pass header.d=google.com\r\n{INVITATION}"
        );
        assert!(!any_part(&forged));
    }

    #[test]
    fn a_message_that_does_not_parse_is_not_believed() {
        assert!(!any_part("not a message"));
    }

    fn group_calendar(summary: &str) -> String {
        format!(
            "BEGIN:VCALENDAR\r\nPRODID:-//Google Inc//Google Calendar 70.9054//EN\r\nVERSION:2.0\r\n\
METHOD:REQUEST\r\nBEGIN:VEVENT\r\nDTSTART:20260121T090000Z\r\nDTEND:20260121T093000Z\r\n\
DTSTAMP:20260110T080000Z\r\nORGANIZER;CN=Appointments:mailto:c_0123@group.calendar.google.com\r\n\
UID:gcal123@google.com\r\n\
ATTENDEE;PARTSTAT=NEEDS-ACTION;RSVP=TRUE:mailto:me@example.org\r\n\
SEQUENCE:0\r\nSTATUS:CONFIRMED\r\nSUMMARY:{summary}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
        )
    }

    #[test]
    fn google_vouches_only_for_the_signed_invitation_sent_to_the_user() {
        let own = vec!["me@example.org".to_owned()];
        let shown = zephium_calendar::invite::parse(group_calendar("Sync").as_bytes()).unwrap();
        let signed = |summary: &str, to: &str| GoogleSigned {
            calendar_parts: vec![group_calendar(summary).into_bytes()],
            recipients: vec![to.to_owned()],
        };
        assert!(vouched(&shown, &own, &signed("Sync", "me@example.org")));
        // The bytes the frame showed are not what Google signed.
        assert!(!vouched(&shown, &own, &signed("Other", "me@example.org")));
        // Signed, but sent to someone else.
        assert!(!vouched(&shown, &own, &signed("Sync", "else@example.net")));
        // A signed part that is no invitation.
        let broken = GoogleSigned {
            calendar_parts: vec![b"BEGIN:VCALENDAR".to_vec()],
            recipients: vec!["me@example.org".to_owned()],
        };
        assert!(!vouched(&shown, &own, &broken));
        // Google sends the invitation twice (inline text/calendar and an
        // attached invite.ics); either one that matches is enough.
        let both = GoogleSigned {
            calendar_parts: vec![
                group_calendar("Other").into_bytes(),
                group_calendar("Sync").into_bytes(),
            ],
            recipients: vec!["me@example.org".to_owned()],
        };
        assert!(vouched(&shown, &own, &both));
        // No signed part at all.
        let none = GoogleSigned {
            calendar_parts: Vec::new(),
            recipients: vec!["me@example.org".to_owned()],
        };
        assert!(!vouched(&shown, &own, &none));
    }
}
