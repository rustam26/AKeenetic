# Developing AKeenetic

[English overview](README.md) · [Русская версия](README.ru.md)

## Build

Use a Mac with Apple Command Line Tools, Node.js 24 or later with npm, and a recent stable Rust toolchain installed through rustup. Both lockfiles are checked in. Run commands from the repository root unless noted.

```sh
npm ci
rustup component add rustfmt clippy
npm run tauri -- dev
```

The development build can access a real router. Use the browser tests for simulated responses.

For a universal build supporting Apple Silicon and Intel, install both Rust targets and build the app bundle.

```sh
rustup target add aarch64-apple-darwin x86_64-apple-darwin
npm run tauri -- build --target universal-apple-darwin --bundles app
```

Open `src-tauri/target/universal-apple-darwin/release/bundle/macos/AKeenetic.app`. Local builds use an ad hoc signature. For public distribution, sign with Developer ID and notarize the app.

## Checks

Install Google Chrome for the UI tests. They simulate router, Keychain and biometric responses. The default Rust suite uses fixtures and a loopback server.

```sh
npm test
npm audit
cd src-tauri
cargo fmt --all --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
cargo install cargo-audit --locked --version 0.23.0
cargo audit
```

The three optional network tests query iplist and RIPEstat. To run them, set `ROUTING_CFG` to the path of a synthetic router configuration, then run `cargo test --locked -- --ignored` in `src-tauri/`. Do not use a private configuration in CI. Test physical Touch ID, the macOS network permission prompt and router firmware separately.

## Project layout

- `src/app.js` handles sign-in, navigation and the active connection. Each module in `src/features/` renders one section.
- `src-tauri/src/commands/` implements the application commands. `session.rs` owns pending plans and their execution order.
- `src-tauri/src/router.rs` handles RCI requests. `touch.m` calls LocalAuthentication and Security through the Rust bridge in `touch.rs`.

## Translations

Add Russian and English text together in `src/locale.js`. Use the same numbered placeholders in both languages. Keep translated labels separate from API keys, commands and user-provided names. Escape dynamic values before inserting them into HTML.

The frontend sends the selected language with each command. Use `tr!` and `tr_fmt!` for Rust messages. Use `locale::inherit` for child threads that generate messages. Keep the two `InfoPlist.strings` resources in sync. The operating system controls its own dialogs.

Check both languages in the light and dark UI scenarios. Update the localized screenshots in `docs/images/` with synthetic data when the interface changes.

## Reporting problems

Include the macOS version, router model, firmware version, app language and minimal steps to reproduce. Redact server addresses, usernames, keys and device identifiers. Do not share private profiles, Keychain data or backups.
