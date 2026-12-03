# OS20 Workbench

The OS20 Engineering Workbench for VS Code. Sign-in, the licence and permissions
go through 2key billing for OS20.

## Getting started

1. **OS20: Sign In** — signs in through your browser.
2. **OS20: Get a Licence** — opens the OS20 portal for this device. Subscribe
   (US$25 per month or US$250 per year per user), and the licence comes back
   to VS Code by itself. **OS20: Paste a Licence** is the manual fallback.
3. **OS20: Register This Machine** — optional: gives this VS Code install a
   machine identity in your organization, which your organization owner
   approves.

The status bar shows who is signed in and whether this device is licensed.
**OS20: Show Account and Licence** prints the details.

## Settings

| Setting | Default | Meaning |
|---------|---------|---------|
| `os20.billingUrl` | `https://os20-billing.t.2key.app` | 2key billing for OS20 |
| `os20.licencePublicKeyFile` | bundled key | PEM of billing's licence public key |
| `os20.signInProvider` | `google` | Browser sign-in provider |
