# Security

Report vulnerabilities privately through [GitHub private vulnerability reporting](https://github.com/ozekri/GitLuneo/security/advisories/new) when available. If unavailable, open an issue asking for a private reporting channel without revealing the vulnerability. Never post credentials or private repository contents.

Include the app version, Windows version, a minimal reproduction with dummy data, the expected behavior and the impact. Security fixes target the latest release.

Install packages only from the official GitHub Releases page. A checksum can detect a damaged download. It does not establish an independent publisher identity. The first builds do not have an Authenticode signature.

In-app updates accept newer stable releases only. The client and the temporary installer verify an Ed25519 signature over the Windows x64 package version, size and SHA-256 digest using the public key embedded in GitLuneo. The signing key stays on the maintainer's Windows PC. This protects in-app updates. Check the source of the initial installer or ZIP separately. Keep the installation directory writable only by trusted users.

Choose a dedicated fine-grained personal token with minimal repository access. The default is read-only. Verify the permissions and expiration on GitHub. Never share your token, paste it into a support chat or include it in a screenshot. Clear your clipboard after use. Remove obsolete tokens and the legacy 0.4.1 OAuth authorization on GitHub. See [Privacy](PRIVACY.md).

Only add repositories you trust. Git operations may use local Git configuration and hooks. Review destinations before confirming remote changes.
