# Changelog

## 0.5.5

- Distinguish successful, cancelled, in-progress and failed workflow runs by color and icon in Actions.

## 0.5.4

- Browse open pull requests and recent workflow runs in separate PRs and Actions tabs. Each tab loads only its own GitHub data and keeps its scroll position.

## 0.5.3

- The tray moon and bell now clear the corresponding notification when you open an activity or keep it fully visible for 600 ms in the focused window. Other unseen alerts stay unread.
- The same rule applies to branch tips, commits in branch history, pull requests and failed workflow attempts. Opening the update dialog acknowledges the displayed version.
- Reading takes place in memory and pauses when the app is hidden, minimized or out of focus.

## 0.5.2

- Find the closest shared commit in branch history, including when a branch splits from another feature branch. Select the comparison in the toolbar to locate the marked commit without hiding older history.
- Compare local branches on this PC and use read-only comparisons for GitHub branches when necessary. The suggested reference is inferred from current history and can change after merges or rebases.

## 0.5.1

- Refresh a single GitHub repository without rebuilding the entire repository list. Targeted and full syncs now share branch and pull request detection.
- Save routine preferences without rewriting the workspace cache. Existing 0.5.0 profiles are read automatically.
- Open the selected checkout directly from Activity and the mini dashboard, and avoid repeated editor lookups.
- Separate account, activity, settings and refresh code. Remove redundant popup state and unused Git directory data.

## 0.5.0

- Open the mini dashboard from the bell or the moon near the Windows clock. Select an event to see its branch, pull request, failed workflow or app update.
- Pick event types, restrict activity to favorites and send a test notification in **Settings → Notifications**. Windows alerts are grouped and hide project details by default.
- Enable **Keep running when closed** to stay in the notification area. Hiding or minimizing the window releases its renderer and switches local monitoring to Git metadata. Double-click the moon to restore GitLuneo or right-click it to mute alerts or quit.

## 0.4.5

- See added and deleted lines beside each commit in the graph and branch history. Hover or open a commit for exact counts.
- GitHub returns counts with history. Local diffs run in the background for visible commits and compare merges with their first parent.

## 0.4.4

- Sign in through Git Credential Manager in your browser or with a device code. GitLuneo no longer asks you to create or paste a personal token.
- Windows Setup detects Git and downloads the latest official Git for Windows with Git Credential Manager when missing. A failed download can be retried.
- GitLuneo blocks remote writes by default on new sign-ins. GitHub may grant broader access to Git Credential Manager. See [Privacy](PRIVACY.md).
- Reconnect the same account to keep your favorites. Remove obsolete personal tokens on GitHub separately.

## 0.4.3

- Choose English or French on the welcome screen or in Settings. Changes take effect immediately and persist on this PC.
- New profiles start in English. Existing workspaces keep French until you switch.
- Activity labels follow your language, including events saved by older versions. Repository names, branches and commit messages keep their original text.
- The Windows installer offers both languages. The [French README](README.fr.md) remains available.

## 0.4.2

- Choose a fine-grained personal access token on GitHub. Start in read-only mode and select specific repositories. The write option changes only the Contents permission.
- Review privacy before connecting. Switch back to local read-only enforcement or disconnect and finish revocation on GitHub.
- The previous OAuth login is disabled. Choose a new token to resume sync. Revoke the old GitLuneo OAuth authorization in GitHub settings.
- GitLuneo no longer picks up broader Git Credential Manager credentials. Local Git operations and browsing remain available.

## 0.4.1

- Sign in directly with a GitHub device code. GitLuneo verifies the account and opens its repositories automatically, even without Git. Previously saved Git accounts remain available.
- Store GitLuneo sessions in Windows Credential Manager and renew expiring tokens.
- Detect Git during setup. If missing, offer to install the latest official Git for Windows x64 after checking its SHA-256 digest and Windows publisher signature.

## 0.4.0

First Windows release candidate.

- Browse GitHub.com repositories and local Git projects from one native Windows app.
- Compare local, fetched and live branch tips, trace first parents and inspect merges.
- Jump from activity to a branch, open pull requests and Actions runs or continue in Cursor and VS Code.
- Review local and GitHub branch operations before confirming them.
- Choose a saved account, sign in with Git Credential Manager or stay local. Disconnect or reset app data in settings.
- Install for one Windows user or run the extracted x64 ZIP. Both use a shared per-user cache.
- Check for stable updates in Settings, defer or cancel a download, and restart after signature verification. GitLuneo attempts to restore the previous files if the new version fails to start.

The interface is in French. Git for Windows with Git Credential Manager is required for GitHub sign-in. The initial Windows executables do not carry Authenticode signatures.
