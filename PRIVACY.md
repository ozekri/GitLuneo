# Privacy and local data

GitLuneo does not send analytics to its developer or use a GitLuneo server. Local browsing does not require a GitHub account. The welcome screen lists only sessions previously authorized through Git Credential Manager in GitLuneo.

## What leaves this PC

GitLuneo uses [Git Credential Manager](https://github.com/git-ecosystem/git-credential-manager) (GCM) from Git for Windows. Choosing **Sign in with Git** starts the browser flow. **Use a device code instead** starts GCM’s device flow. Use only a code from a sign-in you started. GitLuneo never asks for your password, a personal access token or a two-factor code.

**Read only applies inside GitLuneo.** [GCM requests OAuth access](https://github.com/git-ecosystem/git-credential-manager/blob/main/src/GitHub/GitHubHostProvider.cs) for repositories, workflows and gists. The [GitHub scopes](https://docs.github.com/en/apps/oauth-apps/building-oauth-apps/scopes-for-oauth-apps) can allow reading and writing public and private repositories. Check the GitHub authorization before continuing. Organization policies may limit access. Use local mode if these permissions are too broad.

Each new authorization starts with remote writes blocked in GitLuneo. **Settings → Privacy and access → Read and write → Save access settings** enables pushes, remote merges and remote branch deletion. Returning to read-only mode blocks those actions in the app. Neither choice changes GitHub permissions. Local operations remain available.

GCM uses a [one-time credential exchange](https://github.com/git-ecosystem/git-credential-manager/blob/main/docs/credstores.md#passthroughno-op-no-credential-store) with its shared store disabled for this process. GitLuneo checks the GitHub account and repository listing before saving its own session in Windows Credential Manager. It never writes the session token to SQLite. GitLuneo contacts GitHub directly for repositories, branches, commits, pull requests, workflow runs and actions you request. HTTPS Git operations receive a repository-specific authorization header. Only work with trusted installations, repositories and hooks.

**Revocation requires GitHub confirmation.** Choose **Settings → Revoke access**, confirm and revoke **Git Credential Manager** in [Authorized OAuth Apps](https://github.com/settings/applications). This may affect other Git tools. To disconnect only this app, choose **Settings → GitHub account → Sign out of GitLuneo**. Local sign-out leaves GitHub authorizations in place.

When upgrading from a version before 0.4.4, GitLuneo pauses sync until you reconnect. Signing in to the same account retains favorites. GitLuneo never reuses old personal tokens or its former OAuth grant. Delete any [obsolete GitLuneo tokens](https://github.com/settings/personal-access-tokens) from 0.4.2 or 0.4.3 and revoke the old GitLuneo OAuth app from 0.4.1 on GitHub.

Setup contacts GitHub to download Git for Windows when needed and checks its SHA-256 digest and Windows publisher signature before installation. Opening an editor or running Git may invoke other applications with their own network behavior.

Update checks contact GitHub's public Releases API without account credentials. GitHub receives the IP address and an app version in the user agent. Checks start after the first window appears and repeat every six hours when online. They are off by default in local mode. An explicit **Automatic** choice in **Settings** applies even in local mode or during a sync pause. You can also check manually. A check can fetch a small signature file. Downloading the app itself requires confirmation. No updater service runs after you quit.

## Background activity and notifications

Open **Settings → Notifications** to choose events, filter by favorites or mute Windows alerts. The bell opens the same mini dashboard as the moon near the clock. Windows alerts omit repository, branch and workflow names by default. **Show details** lets Windows display these names, including on the lock screen if Windows allows it. Windows manages its own notification history.

Closing the main window quits by default. **Keep running when closed** or **Hide now** leaves GitLuneo running in the notification area. Right-click the moon and choose **Quit GitLuneo** to stop monitoring. There is no separate service or automatic startup.

While hidden, GitLuneo watches local Git metadata. Normal GitHub sync runs roughly every two minutes while connected and includes up to five recent pull request numbers per repository. **Failed GitHub Actions** is off by default. Turning it on checks eligible repositories in rotation, at most four additional checks per minute. Updates between checks may be missed. Opening the mini dashboard can fetch line counts for visible GitHub commits. **Favorites only** filters alerts and optional workflow checks. Your workspace still syncs all accessible repositories.

The mini dashboard holds up to 60 entries in memory. Unread flags and notification messages are not saved by GitLuneo. Existing activity and recent local commits can reappear as read items after restart.

## What stays on the PC

The installer and ZIP use the same unencrypted SQLite file at `%LOCALAPPDATA%\GitLuneo\workspace.sqlite3`. It can contain private repository names, paths, branch names, commit IDs, recent pull request numbers, up to 500 detected changes, selected folders, favorites and settings. Commit details fetched for the graph are kept in memory. Anyone with access to the Windows profile may be able to read the cache.

- **Settings → GitHub account** lets you change accounts. A successful account change replaces the previous GitHub snapshot and clears remote activity and favorites. A failed sign-in retains the previous account.
- **Sign out of GitLuneo** removes the active GitLuneo credential, clears the GitHub snapshot and favorites and switches to local mode. **Clear my data** also removes all GitLuneo credentials for this Windows user. Git Credential Manager keeps its saved logins.
- Local project folders remain available on this Windows profile across account changes. Use separate Windows profiles for separate local access.
- **Settings → Clear my data** resets the workspace and tracked folders after confirmation. It keeps your language choice. The repositories themselves remain on disk. Uninstalling keeps the cache. To remove the cache file manually, close all copies and remove only the GitLuneo cache file above.

Before sharing logs or screenshots, redact account names, private projects, paths and credentials.
