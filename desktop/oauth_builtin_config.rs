//! Fork-owned (T-233, DEC-025): build-time source of the built-in Google
//! client secret, shared with `build.rs` through `mod`.
//!
//! The secret is read from the git-ignored `desktop/oauth-builtin.local.json`
//! (`{"google":{"client_secret":"..."}}`) or from the environment variable
//! `ZEPHIUM_GOOGLE_CLIENT_SECRET` (the variable wins), and handed to the crate
//! as the compile-time variable of the same name. Neither the value nor the
//! file is ever printed. Without either, the build has no built-in client.

use std::{env, fs, path::Path};

pub const SECRET_VARIABLE: &str = "ZEPHIUM_GOOGLE_CLIENT_SECRET";
pub const LOCAL_FILE: &str = "oauth-builtin.local.json";
const MAX_FILE_BYTES: u64 = 16 * 1024;
const MAX_SECRET_BYTES: usize = 256;

/// A usable secret: bounded printable ASCII without spaces.
pub fn secret_ok(secret: &str) -> bool {
    !secret.is_empty()
        && secret.len() <= MAX_SECRET_BYTES
        && secret.bytes().all(|byte| byte.is_ascii_graphic())
}

/// The secret in a local file's text, if it holds a usable one.
pub fn secret_from_json(text: &str) -> Option<String> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let secret = value.get("google")?.get("client_secret")?.as_str()?.trim();
    secret_ok(secret).then(|| secret.to_owned())
}

/// The environment value wins over the file.
pub fn pick(variable: Option<String>, file: Option<String>) -> Option<String> {
    variable
        .map(|value| value.trim().to_owned())
        .filter(|value| secret_ok(value))
        .or(file)
}

/// Emits the cargo directives. Prints the variable name, never its value
/// except inside `rustc-env`, which cargo does not show.
pub fn emit(manifest_dir: &Path) {
    let path = manifest_dir.join(LOCAL_FILE);
    println!("cargo:rerun-if-env-changed={SECRET_VARIABLE}");
    println!("cargo:rerun-if-changed={}", path.display());
    let file = fs::metadata(&path)
        .ok()
        .filter(|meta| meta.is_file() && meta.len() <= MAX_FILE_BYTES)
        .and_then(|_| fs::read_to_string(&path).ok())
        .and_then(|text| secret_from_json(&text));
    if let Some(secret) = pick(env::var(SECRET_VARIABLE).ok(), file) {
        println!("cargo:rustc-env={SECRET_VARIABLE}={secret}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_google_secret_from_the_local_file_text() {
        assert_eq!(
            secret_from_json(r#"{"google":{"client_id":"a","client_secret":" s3cret_-x "}}"#),
            Some("s3cret_-x".to_owned())
        );
        assert_eq!(secret_from_json("{}"), None);
        assert_eq!(secret_from_json("not json"), None);
        assert_eq!(secret_from_json(r#"{"google":{"client_secret":""}}"#), None);
        assert_eq!(
            secret_from_json(r#"{"google":{"client_secret":"a b"}}"#),
            None
        );
        assert_eq!(secret_from_json(r#"{"google":{"client_secret":5}}"#), None);
    }

    #[test]
    fn the_environment_wins_and_a_bad_value_falls_back() {
        assert_eq!(
            pick(Some("env".into()), Some("file".into())),
            Some("env".to_owned())
        );
        assert_eq!(pick(None, Some("file".into())), Some("file".to_owned()));
        assert_eq!(
            pick(Some("bad value".into()), Some("file".into())),
            Some("file".to_owned())
        );
        assert_eq!(pick(Some(String::new()), None), None);
    }
}
