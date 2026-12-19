# Contributing to GitLuneo

Start from an issue describing what the user sees, how to reproduce it and which version you tested. Keep pull requests focused and include before-and-after screenshots for UI changes. Use fictitious data in examples.

Write commit subjects, commit bodies and the main documentation in English. Provide English and French for every user-facing label. Use `tr!` or `tr_format!` with English first. Keep repository names, branch names and commit messages unchanged.

Use Windows x64, stable Rust MSVC, the Visual Studio C++ Build Tools, the Windows SDK and Git for Windows.

```powershell
cargo fmt --check
cargo clippy --locked --all-targets --all-features -- -D warnings
cargo test --locked
cargo run --locked
```

The normal suite uses synthetic data and disposable repositories. Tests marked as ignored may use local repositories, installed editors or a real GitHub account. Do not enable them in pull request workflows. Never upload a real workspace cache or raw personal screenshots.

The development feature `qa` can capture native windows using a cache in `GITLUNEO_QA`. Keep that directory outside the checkout. Use an isolated Windows profile and synthetic data for public documentation.

Keep network requests and repository scans off the UI thread, test on a 940 × 640 window, and ensure the UI can return to idle. For packaging, see [Releasing](docs/RELEASING.md).

Contributions are distributed under [MIT](LICENSE). Use [private reporting](SECURITY.md) for security issues.
