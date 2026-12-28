//! Fork-owned: the Mail work behind the AI tools for contacts
//! (`docs/fork-ai-tools.md`). A child module of `mail.rs`. `ask_contacts` and
//! `ask_saved_contacts` hold the bodies of the commands `mail_contacts` and
//! `mail_saved_contacts`; the commands keep their own bodies until a later task
//! lets them call these. Saving or removing one contact reads the saved list and
//! writes it back under `CONTACTS_LOCK` in one step, so a whole-list write from
//! the settings cannot land in between and lose a change.

use super::*;

/// The admission of an AI call and the short, non-waiting permit, as
/// `mail_ask_folders.rs` takes them.
fn ask_permit() -> Result<tokio::sync::SemaphorePermit<'static>, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)
}

/// Addresses that match `prefix`: saved contacts first, then addresses from
/// cached mail, at most `limit` (the store caps it at 20). Reads the local
/// cache only: no network.
pub(crate) async fn ask_contacts(
    prefix: &str,
    limit: u32,
) -> Result<Vec<MailContactV1>, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        let limit = limit.clamp(1, zephium_store::mail_cache::MAX_CONTACT_RESULTS);
        let wanted = prefix.to_owned();
        let found = db(move |cache| cache.contacts(&wanted, limit)).await?;
        let learned = found
            .into_iter()
            .map(|contact| MailContactV1 {
                name: contact.name,
                email: contact.email,
            })
            .collect();
        Ok::<_, MailError>(merge_contacts(
            &saved_contacts(),
            learned,
            prefix,
            limit as usize,
        ))
    }
    .await;
    log("contacts", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// The contacts saved by hand, in the person's order (the body of
/// `mail_saved_contacts`).
pub(crate) fn ask_saved_contacts() -> Result<Vec<MailContactV1>, MailErrorV1> {
    let _permit = ask_permit()?;
    Ok(saved_contacts()
        .into_iter()
        .map(|contact| MailContactV1 {
            name: contact.name,
            email: contact.email,
        })
        .collect())
}

/// Adds a saved contact, or changes the saved one with the same address
/// (case-insensitive). With no `name` a saved name stays; a new contact has
/// none. The list is read and written under one lock.
pub(crate) fn ask_save_contact(name: Option<&str>, email: &str) -> Result<(), MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = change_saved(|list| {
        match list
            .iter()
            .position(|known| known.email.eq_ignore_ascii_case(email))
        {
            Some(index) => {
                if let Some(name) = name {
                    list[index].name = Some(name.to_owned());
                }
            }
            None => list.push(zephium_mail::address_book::SavedContact {
                name: name.map(str::to_owned),
                email: email.to_owned(),
            }),
        }
        Ok(())
    });
    log("contact_save", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Removes the saved contact with this address (case-insensitive). Only saved
/// contacts are removed: an address learned from mail is `NotFound` here.
pub(crate) fn ask_remove_contact(email: &str) -> Result<(), MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = change_saved(|list| {
        let before = list.len();
        list.retain(|known| !known.email.eq_ignore_ascii_case(email));
        if list.len() == before {
            return Err(MailError::NotFound);
        }
        Ok(())
    });
    log("contact_remove", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Reads the saved list, lets `change` edit it, and writes it back, all under
/// `CONTACTS_LOCK`. A failed `change` writes nothing.
fn change_saved(
    change: impl FnOnce(&mut Vec<zephium_mail::address_book::SavedContact>) -> Result<(), MailError>,
) -> Result<(), MailError> {
    let _guard = CONTACTS_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut list = saved_contacts();
    change(&mut list)?;
    write_saved(&list)
}

/// Stores a whole saved list, refused whole when it is too large or a
/// contact is not valid (`serialize_contacts`). The caller holds `CONTACTS_LOCK`.
fn write_saved(list: &[zephium_mail::address_book::SavedContact]) -> Result<(), MailError> {
    use zephium_core::ports::store::Store;
    if list.len() > zephium_mail::address_book::MAX_SAVED_CONTACTS {
        return Err(MailError::TooLarge);
    }
    let json = zephium_mail::address_book::serialize_contacts(list)?;
    if APP_STORE
        .get()
        .is_some_and(|store| store.set_app_setting(SETTING_CONTACTS.to_owned(), json))
    {
        Ok(())
    } else {
        Err(MailError::Busy)
    }
}
