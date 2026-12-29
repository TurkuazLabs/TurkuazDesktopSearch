<!--
Dosya Yolu: REPO_ROOT/AGENTS.md
Amac: Proje gelistirme ve teslim sinirlarini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.01 yerel ajan kurallari.
Bagimli Oldugu Katman: Documentation
-->

# Development instructions

- Target repository: TurkuazLabs/TurkuazDesktopSearch. Verify the current remote, branch, HEAD, open pull requests and CI before making changes.
- Preserve the independent Rust core. Keep Windows APIs and desktop rendering outside the portable library.
- Use format-native metadata comments in technical files and small documented public APIs. Preserve exact paths; avoid implicit working-directory storage.
- Do not add telemetry, remote indexing, privileged services, dependencies or installation side effects without an explicit design decision. Never include real personal filenames, secrets or machine-specific paths in tests or diagnostic reports.
- Default general search uses an explicitly maintainer-approved startup scan of admitted local fixed drive scopes and user-initiated refresh, with explicit partial coverage and optional native folder selection. Keep theme/settings in logical native menus or on-demand settings panels; do not add duplicate entrypoints. General mode is memory-only; selected-folder policy remains intact.
- Keep tests synthetic and report the actual commands and results separately from CI and Windows runtime evidence.
- The maintainer applies BURAK DEV STANDARD v3.6.0. Its private source material is not distributed through this public repository.
- Project-authored source is MPL-2.0; preserve its SPDX notices, upstream licenses, and the source-distribution requirements of MPL. Do not relicense third-party material or imply a trademark grant.
- Use one scoped feature branch and a draft PR until tests are verified. Do not merge, tag, create a release or change the selected license without maintainer authorization.
