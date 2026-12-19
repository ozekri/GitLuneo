# Privacy and local data

GitLuneo does not send analytics to its developer or use a GitLuneo server. Local browsing does not require a GitHub account. The welcome screen lists GitLuneo sessions and any GitHub.com accounts saved by Git Credential Manager on this PC.

## What leaves this PC

GitLuneo connects directly to GitHub.com for sign-in, repository and branch metadata, activity, commits, pull requests, workflow runs and operations you request. The device flow requests the GitHub OAuth `repo` scope to access private repositories and support write operations. GitHub may require an organization to approve access. The copy button places the temporary user code on the Windows clipboard. Enter it only at [GitHub](https://github.com/login/device).

GitLuneo stores OAuth access and refresh tokens in Windows Credential Manager for the current Windows user. No tokens go into SQLite. Git credentials for Git commands and previously saved Git accounts remain separate. If Git is absent and you keep the optional installer component selected, setup queries the official Git for Windows releases on GitHub and downloads its signed x64 installer.

While online, GitLuneo checks GitHub approximately every two minutes and the open project about every 30 seconds when focused. **Pause** suspends synchronization. It keeps cached results. Opening links, starting an editor or running Git may invoke other applications with their own network behavior.

Update checks contact GitHub's public Releases API without account credentials. GitHub receives the IP address and an app version in the user agent. Checks start after the first window appears and repeat every six hours when online. They are off by default in local mode. An explicit **Automatique** choice in **Réglages** applies even in local mode or during a sync pause. You can also check manually. A check can fetch a small signature file. Downloading the app itself requires confirmation. No updater service runs after you quit.

## What stays on the PC

The installer and ZIP use the same unencrypted SQLite file at `%LOCALAPPDATA%\GitLuneo\workspace.sqlite3`. It can contain private repository names, paths, branch names, commit IDs, up to 500 detected changes, selected folders, favorites and settings. Commit details fetched for the graph are kept in memory. Anyone with access to the Windows profile may be able to read the cache.

- **Réglages → Compte GitHub** lets you change accounts. A successful account change replaces the previous GitHub snapshot and clears remote activity and favorites. A failed sign-in retains the previous account.
- **Déconnecter GitLuneo** removes the active GitLuneo credential, clears the GitHub snapshot and favorites and switches to local mode. **Effacer mes données** also removes all GitLuneo credentials for this Windows user. Git Credential Manager keeps its saved logins. You can revoke GitLuneo in [GitHub settings](https://github.com/settings/applications).
- Local project folders remain available on this Windows profile across account changes. Use separate Windows profiles for separate local access.
- **Réglages → Effacer mes données** resets the workspace, settings and tracked folders after confirmation. The repositories themselves remain on disk. Uninstalling keeps the cache. To remove the cache file manually, close all copies and remove only the GitLuneo cache file above.

Before sharing logs or screenshots, redact account names, private projects, paths and credentials.
