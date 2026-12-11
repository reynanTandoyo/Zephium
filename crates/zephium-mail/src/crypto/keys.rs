//! Picks the keys an outgoing message needs: the sender's signing key and an
//! encryption key per recipient. Pure: the listings come from [`Crypto`].
//!
//! An OpenPGP key is used for a recipient only when GnuPG trusts it fully
//! (web of trust, or the person's own key) or the person accepted it in
//! Zephium's key list (the `accepted` fingerprints). An S/MIME certificate
//! needs no such step here: `gpgsm` itself refuses one without a trusted
//! chain.
//!
//! [`Crypto`]: super::Crypto

use std::collections::HashSet;

use super::{Key, KeyState, Protection, Protocol, Recipient, Validity};

/// What sending a protected message needs, and what is missing.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct KeyPlan {
    /// The signing key's fingerprint, when signing.
    pub signer: Option<String>,
    /// Encryption recipients (the sender's own key included), when encrypting.
    pub recipients: Vec<Recipient>,
    /// Recipient addresses without a usable key, lower-case, each once.
    pub missing: Vec<String>,
    /// True when the sender has no usable key of their own for what was
    /// asked (a signing key, or an encryption key for the Sent copy).
    pub own_missing: bool,
}

impl KeyPlan {
    /// True when everything needed was found.
    #[must_use]
    pub fn complete(&self) -> bool {
        self.missing.is_empty() && !self.own_missing
    }
}

/// True when `key` may encrypt to its addresses.
#[must_use]
pub fn can_encrypt_to(key: &Key, accepted: &HashSet<String>) -> bool {
    key.state == KeyState::Valid
        && key.can_encrypt
        && (key.protocol == Protocol::Smime
            || key.validity >= Validity::Full
            || accepted.contains(&key.fingerprint))
}

fn newest<'a>(keys: impl Iterator<Item = &'a Key>) -> Option<&'a Key> {
    keys.max_by_key(|key| key.created.unwrap_or(0))
}

fn names(key: &Key, email: &str) -> bool {
    key.emails.iter().any(|own| own == email)
}

/// The newest valid signing key with a secret part for one of `own`.
#[must_use]
pub fn signer<'a>(secret: &'a [Key], own: &[String]) -> Option<&'a Key> {
    newest(secret.iter().filter(|key| {
        key.secret
            && key.state == KeyState::Valid
            && key.can_sign
            && own.iter().any(|email| names(key, email))
    }))
}

/// The newest usable encryption key for `email`.
#[must_use]
pub fn encryption_key<'a>(
    public: &'a [Key],
    email: &str,
    accepted: &HashSet<String>,
) -> Option<&'a Key> {
    newest(
        public
            .iter()
            .filter(|key| names(key, email) && can_encrypt_to(key, accepted)),
    )
}

/// Plans the keys for one message. `own` are the sender's addresses (the
/// account address first, then aliases), `visible` the To and Cc
/// addresses, `hidden` the Bcc ones; all lower-case. `secret` lists the
/// keys with a secret part.
#[must_use]
pub fn plan(
    protection: Protection,
    public: &[Key],
    secret: &[Key],
    own: &[String],
    visible: &[String],
    hidden: &[String],
    accepted: &HashSet<String>,
) -> KeyPlan {
    let mut plan = KeyPlan::default();
    let public: Vec<Key> = public
        .iter()
        .filter(|key| key.protocol == protection.protocol)
        .cloned()
        .collect();
    let secret: Vec<Key> = secret
        .iter()
        .filter(|key| key.protocol == protection.protocol)
        .cloned()
        .collect();
    if protection.sign {
        match signer(&secret, own) {
            Some(key) => plan.signer = Some(key.fingerprint.clone()),
            None => plan.own_missing = true,
        }
    }
    if !protection.encrypt {
        return plan;
    }
    let mine: HashSet<&str> = secret.iter().map(|key| key.fingerprint.as_str()).collect();
    // The Sent copy must open for the sender: their own key, with its
    // secret part here, joins every encryption.
    let own_key = newest(public.iter().filter(|key| {
        mine.contains(key.fingerprint.as_str())
            && own.iter().any(|email| names(key, email))
            && can_encrypt_to(key, accepted)
    }));
    match own_key {
        Some(key) => plan.recipients.push(Recipient {
            fingerprint: key.fingerprint.clone(),
            hidden: false,
        }),
        None => plan.own_missing = true,
    }
    let mut seen: HashSet<&str> = HashSet::new();
    for (email, is_hidden) in visible
        .iter()
        .map(|email| (email, false))
        .chain(hidden.iter().map(|email| (email, true)))
    {
        if !seen.insert(email.as_str()) {
            continue;
        }
        match encryption_key(&public, email, accepted) {
            Some(key) => {
                if !plan
                    .recipients
                    .iter()
                    .any(|recipient| recipient.fingerprint == key.fingerprint)
                {
                    plan.recipients.push(Recipient {
                        fingerprint: key.fingerprint.clone(),
                        hidden: is_hidden,
                    });
                }
            }
            None => plan.missing.push(email.clone()),
        }
    }
    plan
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(fingerprint: char, email: &str, validity: Validity, secret: bool) -> Key {
        Key {
            protocol: Protocol::OpenPgp,
            fingerprint: fingerprint.to_string().repeat(40),
            user_ids: vec![format!("<{email}>")],
            emails: vec![email.to_owned()],
            secret,
            can_encrypt: true,
            can_sign: true,
            state: KeyState::Valid,
            validity,
            created: Some(1),
            expires: None,
        }
    }

    fn both() -> Protection {
        Protection {
            protocol: Protocol::OpenPgp,
            sign: true,
            encrypt: true,
        }
    }

    #[test]
    fn a_full_plan_names_the_signer_self_and_every_recipient() {
        let me = key('A', "me@x.org", Validity::Ultimate, true);
        let ann = key('B', "ann@y.org", Validity::Full, false);
        let bob = key('C', "bob@z.org", Validity::Unknown, false);
        let public = vec![me.clone(), ann, bob];
        let secret = vec![me];
        let accepted: HashSet<String> = ["C".repeat(40)].into_iter().collect();
        let plan = plan(
            both(),
            &public,
            &secret,
            &["me@x.org".into()],
            &["ann@y.org".into(), "ann@y.org".into()],
            &["bob@z.org".into()],
            &accepted,
        );
        assert!(plan.complete(), "{plan:?}");
        assert_eq!(plan.signer.as_deref(), Some(&*"A".repeat(40)));
        let fingerprints: Vec<(String, bool)> = plan
            .recipients
            .iter()
            .map(|r| (r.fingerprint[..1].to_owned(), r.hidden))
            .collect();
        assert_eq!(
            fingerprints,
            vec![("A".into(), false), ("B".into(), false), ("C".into(), true)]
        );
    }

    #[test]
    fn untrusted_expired_and_missing_keys_are_reported() {
        let me = key('A', "me@x.org", Validity::Ultimate, true);
        let unknown = key('B', "ann@y.org", Validity::Unknown, false);
        let mut expired = key('C', "bob@z.org", Validity::Full, false);
        expired.state = KeyState::Expired;
        let plan = plan(
            both(),
            &[me.clone(), unknown, expired],
            &[me],
            &["me@x.org".into()],
            &["ann@y.org".into(), "bob@z.org".into(), "cy@w.org".into()],
            &[],
            &HashSet::new(),
        );
        assert_eq!(plan.missing, vec!["ann@y.org", "bob@z.org", "cy@w.org"]);
        assert!(!plan.own_missing);
    }

    #[test]
    fn without_an_own_key_signing_and_the_sent_copy_are_missing() {
        let ann = key('B', "ann@y.org", Validity::Full, false);
        let plan = plan(
            both(),
            &[ann],
            &[],
            &["me@x.org".into()],
            &["ann@y.org".into()],
            &[],
            &HashSet::new(),
        );
        assert!(plan.own_missing);
        assert!(plan.signer.is_none());
        assert!(plan.missing.is_empty());
    }

    #[test]
    fn signing_only_needs_no_recipient_keys() {
        let me = key('A', "me@x.org", Validity::Ultimate, true);
        let plan = plan(
            Protection {
                protocol: Protocol::OpenPgp,
                sign: true,
                encrypt: false,
            },
            &[],
            &[me],
            &["me@x.org".into()],
            &["nobody@y.org".into()],
            &[],
            &HashSet::new(),
        );
        assert!(plan.complete());
        assert!(plan.recipients.is_empty());
    }

    #[test]
    fn keys_of_the_other_standard_are_ignored() {
        let mut me = key('A', "me@x.org", Validity::Ultimate, true);
        me.protocol = Protocol::Smime;
        let plan = plan(
            both(),
            std::slice::from_ref(&me),
            std::slice::from_ref(&me),
            &["me@x.org".into()],
            &[],
            &[],
            &HashSet::new(),
        );
        assert!(plan.own_missing);
    }
}
