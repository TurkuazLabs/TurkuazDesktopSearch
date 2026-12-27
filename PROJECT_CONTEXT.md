<!--
Dosya Yolu: REPO_ROOT/PROJECT_CONTEXT.md
Amac: Kapsam ve proje kimligini kaydeder.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.01 kabul kosullari.
Bagimli Oldugu Katman: Documentation
-->

# Project context

| Field | Value |
| --- | --- |
| Repository | [TurkuazLabs/TurkuazDesktopSearch](https://github.com/TurkuazLabs/TurkuazDesktopSearch) |
| Repository ID | 1514058576 |
| GOAL | Fast, offline, local desktop search on Windows |
| CANONICAL_ENTRYPOINT | Future desktop application; no application entrypoint exists yet. P0.01 library API: `SearchIndex` |
| DELIVERABLE | A dependency-free Rust workspace and in-memory file-name search baseline |
| ACCEPTANCE | Build, format, Clippy and synthetic unit tests on Windows and Linux |
| IN_SCOPE | Portable library, project documentation, test workflow |
| NON_GOALS | Raw disk access, USN Journal, persistent index, privileged service, GUI, installer, release, production performance claims |
| License | MPL-2.0 for project-authored source and build configs; maintainer selected 2026-12-28 |
| BLOCKERS | Windows filesystem integration and real performance not tested |
| REPO_BRANCH | P0.01 feature branch targeting main |

## Privacy and security

Data class: local file names and paths can contain sensitive user information. Security owner: project maintainer. Ship no telemetry or network access. P0.01 accepts synthetic or explicitly provided paths and never opens them. Future system-wide indexing must enforce access boundaries and a least-privilege service design before exposing results. Dependency and release security gates will be evaluated as those surfaces are added.
