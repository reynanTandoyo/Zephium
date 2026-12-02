# Upstream

Based on the exact crates.io async-imap 0.11.3 package (packaged from async-email/async-imap commit `24b5aa39d4865f10e6665267f56113bab94ee257`). The normalized `Cargo.toml`, `Cargo.toml.orig`, `src`, README, CHANGELOG, `rustfmt.toml` and both licenses are the package contents; CI files, the package `Cargo.lock` and `.gitignore` are not carried.

Why it is vendored: async-imap 0.11.3 and the newest release 0.12.0 both depend on `pin-utils`, which RUSTSEC-2026-0441 reports as unmaintained (repository archived 2026-10-01) with no safe upgrade. The fork keeps `cargo deny --locked check advisories` green without an advisory exception.

Patch (the only change, `[patch.crates-io]` in the root `Cargo.toml` points here):

- `Cargo.toml`: the `pin-utils` dependency is removed. `Cargo.toml.orig` stays as upstream wrote it.
- `src/lib.rs`: `#[macro_use] extern crate pin_utils;` removed.
- `src/client.rs` (`Session::conn`, `Connection::stream`) and `src/extensions/idle.rs` (`IdleStream::stream`, `Handle::session`): each `unsafe_pinned!` field accessor is replaced by a plain method returning `Pin::new(&mut self.get_mut().field)`. Every type involved is `Unpin` (the impls already require `T: Unpin`), so the projection needs no unsafe code and behaves the same.

Remove this directory and the `async-imap` line in the root `[patch.crates-io]` once a released async-imap no longer depends on `pin-utils`.
