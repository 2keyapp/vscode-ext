# CLAUDE.md — OS20 Workbench (VS Code extension)

Read `docs/adr/0001-embedding-os20.md` before changing anything. Summary:

- **Rust does the work; TypeScript only wires VS Code.** `extension/src/*.ts`
  registers commands, the status bar and the `vscode://` URI handler, and
  forwards to the helper. Do not add AuthN, licence, AuthZ or OS20 logic to
  TypeScript.
- **OS20 application code goes in `crates/os20-app`** (or new crates under
  `crates/`), with no VS Code, billing or 2key types. Expose it as a
  `CommandSpec` in `os20_app::commands()` and a match arm in `os20_app::run`.
- **Every OS20 command is gated by the helper** (`crates/os20-sidecar/src/rpc.rs`
  `run_command`): a verified, device-bound licence holding the command's
  `offering`, then (advisory) `dp-rust::authorize` for its `action`. Never
  bypass the gates, never treat a local allow as authoritative: OS20 servers
  re-check.
- **2key SDK crates are pinned** in the root `Cargo.toml` (`dp-rust`,
  `dp-rust-sdk`, `two-key-core`, same `rev`). Bump all three together.
- **The OS20 AuthZ catalog is bundled** (`crates/os20-sidecar/assets/os20-catalog.json`).
  Regenerate with `node scripts/export-os20-catalog.mjs ../2key-billing-sdks`;
  do not hand-edit it.
- **Secrets:** keys, session and licences live only in the SDK `FileKeyStore`
  under VS Code global storage. Never return private keys, session tokens or
  the enrollment pull token over RPC, and never log them.
- Keep files under ~500 lines; split into focused modules.

## Commands

```bash
cargo fmt && cargo clippy --all-targets -- -D warnings && cargo test
scripts/build-sidecar.sh                   # helper into extension/bin/<platform>
cd extension && npm ci && npm run compile
cd extension && npx vsce package --target linux-x64
```

Testing against a local billing: `docs/TESTING.md`.

## RPC (helper ↔ extension)

One JSON object per line on stdin/stdout: `{"id","method","params"}` →
`{"id","result"}` or `{"id","error":{"code","message"}}`. Methods: `status`,
`auth.signInEmail|socialStart|complete|signOut`, `licence.linkUrl|accept|clear`,
`machine.register|refresh|status`, `authz.check|profiles`, `app.commands|run`.
Add new methods in `rpc.rs`; keep error `code`s stable (the UI branches on them).
