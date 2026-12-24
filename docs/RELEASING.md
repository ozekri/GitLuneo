# Releasing GitLuneo on Windows

The version in `Cargo.toml` is the source of truth. Use three numbers, such as `0.4.0`, and the matching Git tag `v0.4.0`. Use a patch for fixes, a minor release for new features or behavior changes during 0.x, and 1.0 once the supported behavior and compatibility expectations are stable.

## Build a candidate

1. Update the version, run `cargo check` to refresh the root entry in `Cargo.lock` and update [the changelog](../CHANGELOG.md). Review the lockfile diff.
2. Run the [contributor checks](../CONTRIBUTING.md) and review any dependency or license changes. Check for local paths, private examples, credentials, screenshots and caches in the tree.
3. The Windows workflow checks formatting, Clippy and tests on pull requests. A code push to main or a manual run also creates a seven-day artifact named `gitluneo-windows-x64` after testing both packages. These runs do not create a release. Windows runners consume Actions minutes in private repositories.
4. Review the installer, portable ZIP and `SHA256SUMS.txt` on a clean Windows x64 profile. Check Git detection, browser sign-in, device code fallback and migration from a previous token profile. Check the English default on a fresh profile, French on a pre-0.4.3 workspace, language switching and persistence, first launch without Git, offline browsing, account selection and switching, the branch graph, IDE launching, upgrading and uninstalling. Use dummy data. Check that the installer leaves other files alone.
5. On an interactive Windows desktop, check that closing quits by default. Enable **Keep running when closed**, close the window and make a commit in a tracked test repository. Verify the unread icon, the mini dashboard, the matching branch history, test notifications, the mute setting after restart and **Quit GitLuneo**. Check idle CPU and private working set after the renderer has been released.

### Local packaging

Use PowerShell 7, Python 3, 7-Zip and the Windows [build prerequisites](../CONTRIBUTING.md). Keep the checkout, Cargo cache and target directory outside personal profile paths. Native dependencies can embed source paths even when Rust paths are remapped. Adjust the drive as needed.

```powershell
$env:CARGO_HOME = 'D:\Build\cargo'
$env:CARGO_TARGET_DIR = 'D:\Build\target'
$compiler = & ./scripts/nsis.ps1
./scripts/package.ps1 -Makensis $compiler -Tag v0.5.5
```

The NSIS helper verifies the compiler download and extracts it to a temporary directory. You may instead supply the path to an installed NSIS 3.13 compiler. The packaging script checks the x64 binary and version, collects dependency notices and writes the three build outputs to `dist`. The update manifest is created separately.

Use a disposable Windows profile with no existing GitLuneo installation for the installer test. It briefly creates an uninstall entry and Start menu shortcut. The optional window check needs an interactive desktop.

```powershell
./scripts/smoke.ps1 -TestWindow
./scripts/test-git.ps1 -Online
```

The optional Git component is selected when Git is absent. Use `/NOGIT` before `/D=...` for unattended installs that must never add Git. The online test downloads and checks the official package without executing it. On a clean disposable Windows machine also test setup with Git absent. If the official signing identity changes, verify the upstream change before updating the publisher check.

The optional desktop upgrade test needs Python 3.11+ with `cryptography`. Run `./scripts/upgrade-smoke.ps1 -WithInstaller` on a disposable profile. It uses a temporary test key and a simulated older client to exercise corruption, rollback, both upgrades and cleanup. The local debug target will contain the test client until the next regular build.

## Prepare and sign the draft

1. Push the reviewed commit and matching version tag. The tag triggers a Windows build, tests and a draft release. The draft job can refresh an **unsigned draft only**. Never reuse a released tag. Do not publish from CI.
2. Review the tag, Windows run and release notes. The signed update payload for both editions is the unmodified portable ZIP. Keep all four files in its root. Changing the installer layout or adding system dependencies requires an upgrade plan for older clients.
3. On the original signing PC, use the same Windows account, Python 3.11+ with `cryptography` and `pywin32` installed in the interpreter environment, Git and an authenticated GitHub CLI with Actions read and repository contents write access. From the reviewed checkout, within the seven-day artifact retention period, run

   ```powershell
   python -I scripts/sign-update.py
   ```

   The command verifies the local and remote tags, the embedded public key, the successful tag build, the draft against the tested artifact, the checksums, ZIP layout and executable version. It signs the Windows x64 tag, byte length and SHA-256 digest locally with Ed25519. Only `GitLuneo-update.json` is uploaded. Repeating the command verifies an existing identical manifest. Neither command nor workflow publishes the draft.
4. Check that the draft contains `GitLuneo-Setup-x64.exe`, `GitLuneo-Portable-x64.zip`, `SHA256SUMS.txt` and `GitLuneo-update.json`. Check the release notes, download both packages and verify their hashes. The update signature is independent of Windows Authenticode. Document SmartScreen warnings for executables without Authenticode.
5. Publishing a stable public release marked as latest is a separate manual decision. Test the README links while signed out after publication. A push to a branch or a private draft will never offer an in-app update.

## Signing key

The existing private key is protected by Windows DPAPI for the signing user in `%LOCALAPPDATA%\GitLuneoSigning\ed25519.dpapi`. Keep it only on this PC, outside the checkout, cloud sync and GitHub Actions. Never upload or commit it. The public verification key is in `src/update/public-key.hex`. The one-time initialization has already been completed. Do not generate a new key for each release.

Loss of the signing PC or Windows profile may prevent future updates for existing clients. Plan key rotation while the old key is still usable by shipping a transition release signed by that key. If the key is lost or compromised, direct users to a separately verified manual reinstall with the new public key.
