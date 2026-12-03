# vscode-ext — OS20 Workbench

A VS Code extension skeleton embedding the 2key SDK: sign-in, a per-user
OS20 subscription (US$25/month or US$250/year) from the OS20 billing instance,
machine identity and local AuthZ. All logic is Rust; a thin TypeScript entry
point wires it into VS Code.

```text
extension/            VS Code entry point (TypeScript shim) + manifest
crates/os20-sidecar/  Rust helper: 2key AuthN, licence, Machine AuthN, AuthZ
crates/os20-app/      OS20 application code (put OS20 features here)
docs/adr/             Design decisions — start with 0001-embedding-os20.md
docs/TESTING.md       Local billing test setup and what was verified
scripts/              Helper build, OS20 catalog export
```

## Build

Needs Rust (stable) and Node 20+. The 2key SDK crates come from
`2keyapp/2key-core-sdk` as a pinned git dependency.

```bash
cargo test
scripts/build-sidecar.sh                       # host platform
cd extension && npm ci && npm run compile
npx vsce package --target linux-x64            # or darwin-arm64, darwin-x64, win32-x64
```

Install the VSIX with **Extensions → … → Install from VSIX**.

## Use

| Command | What it does |
|---------|--------------|
| OS20: Sign In | Browser sign-in (or email/password on test billing) |
| OS20: Get a Licence | Opens the portal for this device; the licence comes back by itself |
| OS20: Paste a Licence | Manual fallback |
| OS20: Register This Machine | Machine identity; the org owner approves |
| OS20: Check Machine Approval | Pulls the certificate once approved |
| OS20: Check a Permission | Local AuthZ check (advisory) |
| OS20: Hello Workbench | Sample OS20 command, gated by the licence |
| OS20: Show Account and Licence | Everything the helper knows |

Settings: `os20.billingUrl` (default `https://os20-billing.t.2key.app`),
`os20.licencePublicKeyFile`, `os20.signInProvider`, `os20.sidecarPath` (dev).

## Adding OS20 code

See `docs/adr/0001-embedding-os20.md` ("How to embed OS20 code") and
`CLAUDE.md`.
