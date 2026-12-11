//! Round trips through the real GnuPG (T-712): keys are made in a throwaway
//! keyring folder, messages are composed, protected, then opened again.
//! A host without GnuPG skips them with a note (CI installs it where these
//! must run); the pure parts are covered by the other modules' tests.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use super::gnupg::GnuPg;
use super::keys::plan;
use super::mime::{open, protect};
use super::{Crypto, CryptoProblem, Protection, Protocol, SignatureState};
use crate::model::{Account, Address, Draft, Endpoint, Security as Tls};

/// A keyring folder that is removed, with its agent stopped, when dropped.
struct Home {
    path: PathBuf,
    gpgconf: Option<PathBuf>,
    msys: bool,
}

impl Home {
    fn new(gpg: &Path) -> Self {
        // gpg-agent's socket path must stay short (and on macOS under 104
        // bytes), so the folder sits right in the temp folder or /tmp.
        let base = if cfg!(windows) {
            std::env::temp_dir()
        } else {
            PathBuf::from("/tmp")
        };
        let path = base.join(format!(
            "zg{}",
            &ulid::Ulid::new().to_string().to_ascii_lowercase()[16..]
        ));
        std::fs::create_dir_all(&path).unwrap();
        let folder = gpg.parent().unwrap();
        let gpgconf = folder.join(if cfg!(windows) {
            "gpgconf.exe"
        } else {
            "gpgconf"
        });
        Self {
            path,
            gpgconf: gpgconf.is_file().then_some(gpgconf),
            msys: folder.join("msys-2.0.dll").is_file(),
        }
    }

    fn arg(&self, path: &Path) -> String {
        if self.msys {
            let text = path.to_string_lossy().replace('\\', "/");
            let bytes = text.as_bytes();
            if bytes.len() >= 2 && bytes[1] == b':' {
                return format!("/{}{}", (bytes[0] as char).to_ascii_lowercase(), &text[2..]);
            }
            text
        } else {
            path.to_string_lossy().into_owned()
        }
    }

    fn home_arg(&self) -> String {
        self.arg(&self.path)
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        if let Some(gpgconf) = &self.gpgconf {
            let _ = Command::new(gpgconf)
                .args(["--homedir", &self.home_arg(), "--kill", "all"])
                .stdin(Stdio::null())
                .output();
        }
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn tools() -> Option<(PathBuf, Option<PathBuf>)> {
    let found = GnuPg::discover();
    let gpg = found.program(Protocol::OpenPgp)?.to_path_buf();
    let gpgsm = found.program(Protocol::Smime).map(Path::to_path_buf);
    Some((gpg, gpgsm))
}

fn run(program: &Path, home: &Home, args: &[&str], input: &[u8]) -> Vec<u8> {
    use std::io::Write as _;
    let mut child = Command::new(program)
        .args(["--homedir", &home.home_arg(), "--batch", "--no-tty"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output.stdout
}

/// Makes an OpenPGP key (ed25519 signing, cv25519 encryption) without a
/// passphrase and returns its fingerprint.
fn make_key(gpg: &Path, home: &Home, user_id: &str) -> String {
    let no_passphrase = ["--pinentry-mode", "loopback", "--passphrase", ""];
    let mut args = no_passphrase.to_vec();
    args.extend(["--quick-gen-key", user_id, "ed25519", "sign,cert", "never"]);
    run(gpg, home, &args, b"");
    let listing = run(gpg, home, &["--with-colons", "--list-keys", user_id], b"");
    let fingerprint = String::from_utf8_lossy(&listing)
        .lines()
        .find_map(|line| line.strip_prefix("fpr:"))
        .map(|rest| rest.trim_matches(':').to_owned())
        .unwrap();
    let mut args = no_passphrase.to_vec();
    args.extend(["--quick-add-key", &fingerprint, "cv25519", "encr", "never"]);
    run(gpg, home, &args, b"");
    fingerprint
}

fn account(email: &str) -> Account {
    let endpoint = Endpoint {
        host: "mail.example.org".into(),
        port: 993,
        security: Tls::Tls,
    };
    Account {
        id: "acc".into(),
        display_name: "Me".into(),
        email: email.into(),
        imap: endpoint.clone(),
        smtp: Endpoint {
            port: 465,
            ..endpoint
        },
        username: email.into(),
        colour: "#336699".into(),
        signature: String::new(),
        save_sent_copy: true,
        auth: crate::auth::AuthKind::Password,
    }
}

fn draft(to: &str, text: &str) -> Draft {
    Draft {
        to: vec![Address {
            name: None,
            email: to.into(),
        }],
        subject: "Plans".into(),
        text: text.into(),
        ..Draft::default()
    }
}

fn composed(account: &Account, draft: &Draft) -> Vec<u8> {
    crate::smtp::compose(account, draft, false, 1_796_965_093)
        .unwrap()
        .raw
}

fn protected(
    crypto: &GnuPg,
    account: &Account,
    draft: &Draft,
    protection: Protection,
) -> Result<Vec<u8>, CryptoProblem> {
    let public = crypto.keys(protection.protocol, false)?;
    let secret = crypto.keys(protection.protocol, true)?;
    let to: Vec<String> = draft.to.iter().map(|a| a.email.clone()).collect();
    let keys = plan(
        protection,
        &public,
        &secret,
        std::slice::from_ref(&account.email),
        &to,
        &[],
        &HashSet::new(),
    );
    assert!(keys.complete(), "{keys:?}");
    protect(crypto, &composed(account, draft), protection, &keys)
}

#[test]
fn openpgp_round_trips_through_gnupg() {
    let Some((gpg, _)) = tools() else {
        eprintln!("skipped: GnuPG (gpg) is not installed on this host");
        return;
    };
    let home = Home::new(&gpg);
    let me = make_key(&gpg, &home, "Me <me@x.org>");
    make_key(&gpg, &home, "Ann <ann@y.org>");
    let crypto = GnuPg::with_home(Some(gpg.clone()), None, home.path.clone());
    let keys = crypto.keys(Protocol::OpenPgp, false).unwrap();
    assert_eq!(keys.len(), 2);
    assert!(keys
        .iter()
        .all(|key| key.secret && key.can_encrypt && key.can_sign));
    let account = account("me@x.org");
    let text = "Meet at noon.\nThe door code is 4711.\n-- \nMe";
    let message = draft("ann@y.org", text);

    // Signed and encrypted: the server sees only ciphertext.
    let both = Protection {
        protocol: Protocol::OpenPgp,
        sign: true,
        encrypt: true,
    };
    let raw = protected(&crypto, &account, &message, both).unwrap();
    let wire = String::from_utf8_lossy(&raw);
    assert!(wire.contains("multipart/encrypted"));
    assert!(wire.contains("Subject: Plans"));
    assert!(
        !wire.contains("4711"),
        "the text is not readable on the wire"
    );
    let opened = open(&crypto, &raw).expect("a protected message");
    let security = opened.body.security.as_ref().unwrap();
    assert_eq!(security.problem, None);
    assert!(security.encrypted);
    let signature = security.signature.as_ref().unwrap();
    assert_eq!(signature.state, SignatureState::Good);
    assert_eq!(signature.fingerprint.as_deref(), Some(me.as_str()));
    assert!(signature.matches_sender);
    assert!(signature.trusted, "own key is ultimately trusted");
    assert!(opened
        .body
        .text
        .as_deref()
        .unwrap()
        .contains("door code is 4711"));
    assert_eq!(opened.body.header.subject, "Plans");
    assert!(opened.raw.is_some());

    // Signed only: readable, and a changed byte breaks the signature.
    let sign = Protection {
        protocol: Protocol::OpenPgp,
        sign: true,
        encrypt: false,
    };
    let raw = protected(&crypto, &account, &message, sign).unwrap();
    assert!(String::from_utf8_lossy(&raw).contains("multipart/signed"));
    let opened = open(&crypto, &raw).unwrap();
    let security = opened.body.security.unwrap();
    assert!(!security.encrypted);
    assert_eq!(security.signature.unwrap().state, SignatureState::Good);
    assert!(opened.body.text.unwrap().contains("4711"));
    let tampered = String::from_utf8_lossy(&raw)
        .replace("4711", "4712")
        .into_bytes();
    let opened = open(&crypto, &tampered).unwrap();
    assert_eq!(
        opened.body.security.unwrap().signature.unwrap().state,
        SignatureState::Bad
    );

    // Inline PGP, as older programs send it.
    let block = run(
        &gpg,
        &home,
        &[
            "--armor",
            "--trust-model",
            "always",
            "-r",
            "me@x.org",
            "--encrypt",
        ],
        b"Inline secret 99\n",
    );
    let mut inline = b"From: Ann <ann@y.org>\r\nTo: me@x.org\r\nSubject: Old style\r\nContent-Type: text/plain\r\n\r\n".to_vec();
    inline.extend_from_slice(&block);
    let opened = open(&crypto, &inline).unwrap();
    assert_eq!(opened.body.security.as_ref().unwrap().problem, None);
    assert!(opened.body.text.unwrap().contains("Inline secret 99"));

    // Not for any key here: the reason comes back and nothing is shown.
    let stranger = crypto_for_stranger(&gpg);
    let raw = protected(&crypto, &account, &message, both).unwrap();
    let opened = open(&stranger.0, &raw).unwrap();
    assert_eq!(
        opened.body.security.unwrap().problem,
        Some(CryptoProblem::NoSecretKey)
    );
    assert!(opened.raw.is_none());
}

fn crypto_for_stranger(gpg: &Path) -> (GnuPg, Home) {
    let home = Home::new(gpg);
    make_key(gpg, &home, "Stranger <s@z.org>");
    (
        GnuPg::with_home(Some(gpg.to_path_buf()), None, home.path.clone()),
        home,
    )
}

#[test]
fn openpgp_keys_import_export_and_delete() {
    let Some((gpg, _)) = tools() else {
        eprintln!("skipped: GnuPG (gpg) is not installed on this host");
        return;
    };
    let home = Home::new(&gpg);
    let fingerprint = make_key(&gpg, &home, "Ann <ann@y.org>");
    let source = GnuPg::with_home(Some(gpg.clone()), None, home.path.clone());
    let exported = source.export(Protocol::OpenPgp, &fingerprint).unwrap();
    assert!(String::from_utf8_lossy(&exported).contains("BEGIN PGP PUBLIC KEY BLOCK"));
    assert_eq!(
        source.delete(Protocol::OpenPgp, &fingerprint),
        Err(CryptoProblem::Refused),
        "a key with its secret part is never removed here"
    );

    let other = Home::new(&gpg);
    let target = GnuPg::with_home(Some(gpg.clone()), None, other.path.clone());
    let summary = target.import(Protocol::OpenPgp, &exported).unwrap();
    assert_eq!((summary.considered, summary.imported), (1, 1));
    let keys = target.keys(Protocol::OpenPgp, false).unwrap();
    assert_eq!(keys.len(), 1);
    assert!(!keys[0].secret);
    assert_eq!(keys[0].emails, vec!["ann@y.org"]);
    assert_eq!(
        target.import(Protocol::OpenPgp, b"not a key"),
        Err(CryptoProblem::Malformed)
    );
    target.delete(Protocol::OpenPgp, &fingerprint).unwrap();
    assert!(target.keys(Protocol::OpenPgp, false).unwrap().is_empty());
    assert_eq!(
        target.export(Protocol::OpenPgp, &fingerprint),
        Err(CryptoProblem::NotFound)
    );
}

#[test]
fn smime_round_trips_through_gpgsm() {
    let Some((gpg, Some(gpgsm))) = tools() else {
        eprintln!("skipped: GnuPG (gpgsm) is not installed on this host");
        return;
    };
    let home = Home::new(&gpg);
    let parameters = home.path.join("cert.txt");
    std::fs::write(
        &parameters,
        "Key-Type: RSA\nKey-Length: 2048\nKey-Usage: sign, encrypt\nSerial: random\n\
         Name-DN: CN=Me\nName-Email: me@x.org\n",
    )
    .unwrap();
    let certificate = run(
        &gpgsm,
        &home,
        &[
            "--pinentry-mode",
            "loopback",
            "--passphrase",
            "",
            "--armor",
            "--gen-key",
            &home.arg(&parameters),
        ],
        b"",
    );
    let crypto = GnuPg::with_home(None, Some(gpgsm.clone()), home.path.clone());
    crypto.import(Protocol::Smime, &certificate).unwrap();
    let keys = crypto.keys(Protocol::Smime, false).unwrap();
    assert_eq!(keys.len(), 1);
    let key = &keys[0];
    assert!(key.secret && key.emails.contains(&"me@x.org".to_owned()));
    // The self-signed certificate is its own trusted root here.
    std::fs::write(
        home.path.join("trustlist.txt"),
        format!("{} S relax\n", key.fingerprint),
    )
    .unwrap();

    let account = account("me@x.org");
    let message = draft("me@x.org", "S/MIME text 7319");
    let both = Protection {
        protocol: Protocol::Smime,
        sign: true,
        encrypt: true,
    };
    let raw = protected(&crypto, &account, &message, both).unwrap();
    let wire = String::from_utf8_lossy(&raw);
    assert!(wire.contains("application/pkcs7-mime; smime-type=enveloped-data"));
    assert!(!wire.contains("7319"));
    let opened = open(&crypto, &raw).unwrap();
    let security = opened.body.security.as_ref().unwrap();
    assert_eq!(security.problem, None, "{security:?}");
    assert!(security.encrypted);
    let signature = security.signature.as_ref().unwrap();
    assert_eq!(signature.state, SignatureState::Good, "{signature:?}");
    assert!(signature.matches_sender);
    assert!(opened.body.text.unwrap().contains("S/MIME text 7319"));

    let sign = Protection {
        protocol: Protocol::Smime,
        sign: true,
        encrypt: false,
    };
    let raw = protected(&crypto, &account, &message, sign).unwrap();
    let opened = open(&crypto, &raw).unwrap();
    assert_eq!(
        opened.body.security.unwrap().signature.unwrap().state,
        SignatureState::Good
    );
}
