//! Fork-owned: the Mail work behind the AI tools for filter rules
//! (`docs/fork-ai-tools.md`). A child module of `mail.rs`. `ask_read_rules`
//! has the body of the `mail_rules` command; `ask_replace_rules` has the body of
//! `mail_set_rules` and also refuses a list that changed since it was read.

use super::*;

/// As `ask_folders::ask_permit`: the admission of an AI call and the short,
/// non-waiting permit.
fn ask_permit() -> Result<tokio::sync::SemaphorePermit<'static>, MailErrorV1> {
    admission(crate::private_window::private_in_front(), enabled())?;
    ADMISSION.try_acquire().map_err(|_| MailErrorV1::Busy)
}

/// A token of one account's list, in order. It changes with any change.
pub(crate) fn rules_version(list: &[Rule]) -> String {
    use std::hash::{Hash, Hasher};
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    serde_json::to_string(list)
        .unwrap_or_default()
        .hash(&mut hasher);
    format!("{:016x}", hasher.finish())
}

/// One account's rules, in the order they run.
pub(crate) async fn ask_read_rules(account: &str) -> Result<Vec<Rule>, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        let account = load_account(account).await?;
        Ok::<_, MailError>(rules_of(&account.id))
    }
    .await;
    log("rules_read", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// Replaces one account's rules when the stored list still has `version`;
/// `false` when it does not, and nothing is written.
pub(crate) async fn ask_replace_rules(
    account: &str,
    version: &str,
    new_rules: Vec<Rule>,
) -> Result<bool, MailErrorV1> {
    let _permit = ask_permit()?;
    let outcome = async {
        let account = load_account(account).await?;
        replace_if_unchanged(&account.id, version, new_rules)
    }
    .await;
    log("set_rules", outcome.is_ok());
    outcome.map_err(Into::into)
}

/// `store_rules` with the version compared under the same lock.
fn replace_if_unchanged(
    account: &str,
    version: &str,
    new_rules: Vec<Rule>,
) -> Result<bool, MailError> {
    use zephium_core::ports::store::Store;
    rules::validate_rules(&new_rules)?;
    let _guard = RULES_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let mut set = rule_set();
    if rules_version(set.get(account).map_or(&[][..], Vec::as_slice)) != version {
        return Ok(false);
    }
    if new_rules.is_empty() {
        set.remove(account);
    } else {
        set.insert(account.to_owned(), new_rules);
    }
    let json = rules::serialize_rule_set(&set)?;
    if APP_STORE
        .get()
        .is_some_and(|store| store.set_app_setting(SETTING_RULES.to_owned(), json))
    {
        Ok(true)
    } else {
        Err(MailError::Busy)
    }
}
