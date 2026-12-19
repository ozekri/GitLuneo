# Privacy and local data

GitLuneo does not send analytics to its developer or use a GitLuneo server. Local browsing does not require a GitHub account. The welcome screen only lists accounts previously connected with a GitLuneo fine-grained token.

## What leaves this PC

GitLuneo connects directly to GitHub for repository and branch information, commits, pull requests, workflow runs and operations you request. The [fine-grained token form](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/managing-your-personal-access-tokens) proposes a 90-day expiration and read access to Contents, Pull requests and Actions. GitHub includes metadata and public repository access. Select specific private repositories under one owner. Organization policies may restrict access. Optional write mode raises only Contents to read/write. Local Git operations remain independent.

Your token goes into Windows Credential Manager under your Windows account after GitHub confirms the login and repository listing. It never goes into SQLite. Paste only into GitLuneo and clear your clipboard, including history. For HTTPS clone, push and remote branch deletion GitLuneo passes a repository-specific authorization header to the Git process. Only work with trusted Git installations, repositories and hooks. No fallback to separate Git Credential Manager credentials is used. If Git is missing, Windows setup can fetch the official Git for Windows installer from GitHub after checking the download and publisher signature.

**Revocation requires GitHub confirmation.** Switching to read-only mode in GitLuneo blocks remote writes in this app. GitHub enforces the actual permissions of the pasted token. Replacing a token or deleting the local copy does not revoke it. Choose **Revoke access**, then delete your token in [GitHub settings](https://github.com/settings/personal-access-tokens). Remove previous tokens separately. After 0.4.1, revoke the old GitLuneo authorization in [Authorized OAuth Apps](https://github.com/settings/applications). Old OAuth grants are never reused. Reconnecting the same account or disconnecting deletes its old local GitLuneo grant.

While online, GitLuneo checks GitHub approximately every two minutes and the open project about every 30 seconds when focused. **Pause** suspends synchronization. It keeps cached results. Opening links, starting an editor or running Git may invoke other applications with their own network behavior.

Update checks contact GitHub's public Releases API without account credentials. GitHub receives the IP address and an app version in the user agent. Checks start after the first window appears and repeat every six hours when online. They are off by default in local mode. An explicit **Automatic** choice in **Settings** applies even in local mode or during a sync pause. You can also check manually. A check can fetch a small signature file. Downloading the app itself requires confirmation. No updater service runs after you quit.

## What stays on the PC

The installer and ZIP use the same unencrypted SQLite file at `%LOCALAPPDATA%\GitLuneo\workspace.sqlite3`. It can contain private repository names, paths, branch names, commit IDs, up to 500 detected changes, selected folders, favorites and settings. Commit details fetched for the graph are kept in memory. Anyone with access to the Windows profile may be able to read the cache.

- **Settings → GitHub account** lets you change accounts. A successful account change replaces the previous GitHub snapshot and clears remote activity and favorites. A failed sign-in retains the previous account.
- **Sign out of GitLuneo** removes the active GitLuneo credential, clears the GitHub snapshot and favorites and switches to local mode. **Clear my data** also removes all GitLuneo credentials for this Windows user. Git Credential Manager keeps its saved logins.
- Local project folders remain available on this Windows profile across account changes. Use separate Windows profiles for separate local access.
- **Settings → Clear my data** resets the workspace and tracked folders after confirmation. It keeps your language choice. The repositories themselves remain on disk. Uninstalling keeps the cache. To remove the cache file manually, close all copies and remove only the GitLuneo cache file above.

Before sharing logs or screenshots, redact account names, private projects, paths and credentials.
