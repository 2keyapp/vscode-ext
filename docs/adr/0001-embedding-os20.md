# ADR-0001: Embedding OS20 application code in the Workbench extension

**Status:** Accepted for the skeleton (2026-12-02). Revisit when the first real
OS20 feature lands.

## Context

OS20 wants its application code inside a VS Code extension. The request was
"preferably all code in Rust", using the 2key Rust SDK for client-side AuthN
and AuthZ, sold as a US$25/month or US$250/year per-user subscription from a
dedicated OS20 billing instance (`os20-billing.t.2key.app`).

Constraints that shape the design:

- **VS Code loads only JavaScript.** An extension's entry point is a JS module
  run in the extension host (Node). Something has to be JS.
- **The 2key Rust SDK is native-only.** `two-key-core` uses `ureq` +
  `native-tls`; `dp-rust-sdk` uses `reqwest` + `tokio` + `rustls`. Neither
  builds for `wasm32-unknown-unknown`, so the SDK cannot run inside the
  extension host as WebAssembly.
- **The SDK comes from `2keyapp/2key-core-sdk`** as a pinned git dependency
  (one `rev` for `dp-rust`, `dp-rust-sdk` and `two-key-core`).

## Decision

### Shape: Rust helper process + thin TypeScript entry point

```text
VS Code extension host (Node)                 os20-sidecar (Rust, per platform)
┌──────────────────────────────┐  stdio      ┌─────────────────────────────────┐
│ extension/src/extension.ts   │  JSON lines │ rpc.rs      method dispatch     │
│  commands, status bar,       │ ──────────▶ │ session.rs  sign-in (Better Auth)│
│  vscode:// URI handler       │ ◀────────── │ device.rs   device key, link    │
│ extension/src/sidecar.ts     │             │ licence.rs  verify (two-key-core)│
│  spawn + request/response    │             │ machine.rs  enroll (dp-rust-sdk) │
└──────────────────────────────┘             │ authz.rs    authorize (dp-rust)  │
                                             │ ── gates ──▶ os20-app (OS20 code)│
                                             └─────────────────────────────────┘
```

- The TypeScript is a **shim**: it registers commands, shows the status bar,
  receives `vscode://2key.os20-workbench/{auth,license}` deep links and
  forwards everything to the helper. It makes **no** AuthN, licence or AuthZ
  decision. Keep it that way.
- The helper (`crates/os20-sidecar`) is the same pattern as rust-analyzer: a
  native binary per platform, shipped inside a platform-specific VSIX
  (`vsce package --target linux-x64|darwin-arm64|darwin-x64|win32-x64`).
- OS20 application code lives in **`crates/os20-app`**, a plain Rust library
  with no VS Code, billing or 2key types. The helper calls it only after the
  gates below pass.

Rejected alternatives:

| Option | Why not |
|--------|---------|
| WebAssembly in the extension host | The SDK does not build for wasm32 (TLS, keyring, tokio). |
| napi-rs native addon | Ties the binary to Node ABI and Electron versions; a crash takes down the extension host. A separate process isolates both. |
| All TypeScript with `@2key/browser-sdk` | Contradicts "all code Rust"; would duplicate licence/AuthZ logic the Rust core already has. |

### Gates every OS20 command passes

`rpc.rs::run_command`:

1. **Licence (authoritative on the client).** A billing licence, verified
   offline against the tenant's licence public key (`two-key-core`
   `LicenseVerifier`) and bound to this device's key (SKI), must hold the
   command's `offering` (`workbench`) in a live subscription.
2. **AuthZ (advisory).** If the command names an OS20 `action` and this
   machine holds a CapabilityCredential, `dp-rust::authorize` must allow it
   against the bundled OS20 catalog (`assets/os20-catalog.json`, exported from
   `@2key/catalog-os20`). The OS20 server is the real PEP and always
   re-checks; a client allow never overrides a server deny.

### Identity pieces

| Piece | Key | Where it comes from |
|-------|-----|---------------------|
| Human session | Better Auth session token | Browser sign-in (`/sign-in/social` + native deep link) or email/password on test billing |
| Device key | Ed25519, `os20/device.key` | Generated on first run; signs the device link; its SKI is in the licence |
| Licence | ES256 JWS (payload v4) | Portal, after checkout, via the `vscode://…/license` deep link (or paste) |
| Machine identity | Ed25519, `identity/machine.key` | `machine.register` → owner approves → `machine.refresh` pulls the Platform-endorsed cert + CapabilityCredential |

All of it is stored by the SDK's `FileKeyStore` (0600 files) under VS Code's
global storage for the extension.

## How to embed OS20 code

1. Put the logic in `crates/os20-app` (more crates under `crates/` are fine;
   keep them free of VS Code and 2key types). Split files before they pass
   ~500 lines.
2. Declare the command in `os20_app::commands()`:
   ```rust
   CommandSpec {
       id: "os20.package.publish",
       title: "OS20: Publish Package",
       offering: "workbench",            // billing offering that must be held
       action: Some("package.publish"),  // OS20 AuthZ action, or None
   }
   ```
3. Implement it in `os20_app::run` (match on `id`). It receives a `Caller` and
   the JSON params the extension sent; return JSON.
4. Expose it in VS Code: add the command to `extension/package.json`
   (`contributes.commands`) and register it in `extension.ts` with a one-line
   `helper.call('app.run', { id, params })`. No other TypeScript.
5. UI beyond commands (tree views, webviews): the TypeScript renders, Rust
   computes. Add an RPC method in `rpc.rs` that returns the data; the webview
   posts messages to `extension.ts`, which forwards them to the helper.
6. Calls to OS20 servers: from Rust. Authenticate with the machine
   certificate (mTLS, `identity/platform-endorsed.crt` + `machine.key`) or the
   member's billing JWT (`session.rs::billing_jwt`). The server re-runs AuthZ.
7. Test in Rust (`cargo test`); the gates are covered in the helper's tests.

## Consequences

- One native build per platform; CI matrix builds four VSIX files.
- **Where a person's OS20 grants come from:** the machine credential. When the
  org owner approves this install's machine request with an OS20 profile
  (`dp-cli csr approve --grants <catalog> --profile <name> --scope org=@acme`),
  billing checks the grants fit the owner's and the credential carries them;
  `machine.refresh` pulls it and `authz.check` uses it. Without a profile the
  machine only gets `machine.connect`.
- What the OS20 billing instance must provide: device links that accept a
  signed `return` URI and a portal that hands the licence back to it, and
  `vscode://` allowed as a sign-in callback scheme. The extension also needs
  that instance's licence public key (`extension/assets/licence-public.pem`),
  and it must check credentials against the OS20 AuthZ catalog.
