# Security

Report vulnerabilities privately through [GitHub private vulnerability reporting](https://github.com/ozekri/GitLuneo/security/advisories/new) when available. If unavailable, open an issue asking for a private reporting channel without revealing the vulnerability. Never post credentials or private repository contents.

Include the app version, Windows version, a minimal reproduction with dummy data, the expected behavior and the impact. Security fixes target the latest release.

Install packages only from the official GitHub Releases page. A checksum can detect a damaged download. It does not establish an independent publisher identity. The first builds do not have an Authenticode signature.

In-app updates accept newer stable releases only. The client and the temporary installer verify an Ed25519 signature over the Windows x64 package version, size and SHA-256 digest using the public key embedded in GitLuneo. The signing key stays on the maintainer's Windows PC. This protects in-app updates. Check the source of the initial installer or ZIP separately. Keep the installation directory writable only by trusted users.

The OAuth device flow uses a public client ID. Never put a client secret in the application. Do not share device codes, callback URLs or tokens. Enter only a code from your own GitLuneo window on GitHub. To remove an authorization, use your GitHub settings.

Only add repositories you trust. Git operations may use local Git configuration and hooks. Review destinations before confirming remote changes.
