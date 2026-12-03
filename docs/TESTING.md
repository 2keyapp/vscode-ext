# Testing against a local OS20 billing

How the skeleton was tested on 2026-12-02, and how to repeat it. Everything
runs on one machine; nothing touches os20-billing.t.2key.app.

## Setup

A local OS20 billing instance (billing server, portal, the OS20 catalog and
Stripe in test mode) run by the 2key team, plus 2key's owner tool (`dp-cli`)
to approve machine requests. Billing must check credentials against the OS20
AuthZ catalog; the org owner's root grants must cover the OS20 actions. Point the extension at it with the settings below.

## Extension settings for local billing

```json
"os20.billingUrl": "<local billing origin>",
"os20.licencePublicKeyFile": "<public half of the dev licence key>",
"os20.sidecarPath": "<repo>/target/debug/os20-sidecar"
```

## What was checked

| Step | Result |
|------|--------|
| Email sign-in through the helper, `status` shows the user | pass |
| Browser sign-in: `auth.socialStart` returns billing's proxy → Google URL; billing accepts the `vscode://` callback | pass up to the provider (no Google account used) |
| `licence.linkUrl` → billing 303 to `portal/link/<id>?return=vscode%3A%2F%2F…` | pass |
| Portal keeps the return URI through sign-in, device registration and Stripe checkout | pass |
| Stripe test checkout (4242…), webhooks 200, subscription created | pass |
| Portal opens `vscode://2key.os20-workbench/license?link=…&licenses=…` | pass |
| Helper accepts it; `holds workbench` true; `os20.hello` runs | pass (refused with `NOT_ENTITLED` before) |
| Same licence on another device key | refused, `LicenseDeviceMismatch` |
| Tampered licence | refused, `LicenseInvalid` |
| `machine.register` → owner `csr approve` → `machine.refresh` → `active`; endorsed cert verifies against the Platform root | pass (after giving the offering machine-seat capacity) |
| Local AuthZ: profile allow, deny and explicit deny | pass |
| OS20 grants from billing (2026-12-03): owner approves the machine with `dp-cli csr approve --grants <os20 catalog> --profile package_maintainer --scope org=@acme --scope resource=@acme`; the credential carries those grants and the helper allows `modify` on `@acme/…` drafts, refuses released items, `@other`, `@acmex`, another entity and `package.publish` | pass |
| Same with `--profile ci_service`: `package.publish` to staging allowed, production refused, `package.sign` refused with `EXPLICIT_DENY` | pass |
| Compiled `extension.js` with a stand-in `vscode` API: activation, status bar, commands, deep links | pass |
| Real VS Code window | not run |

## Automated

```bash
cargo test                     # helper + app crate
cd extension && npm run compile
```
