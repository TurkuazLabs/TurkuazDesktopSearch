<!--
Dosya Yolu: REPO_ROOT/PROJECT_CONTEXT.md
Amac: Kapsam ve proje kimligini kaydeder.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.02 kabul kosullari.
Bagimli Oldugu Katman: Documentation
-->

# Project context

| Field | Value |
| --- | --- |
| Repository | [TurkuazLabs/TurkuazDesktopSearch](https://github.com/TurkuazLabs/TurkuazDesktopSearch) |
| Repository ID | 1514058576 |
| GOAL | Fast, offline, local desktop search on Windows |
| CANONICAL_ENTRYPOINT | Future desktop application; no application entrypoint exists yet. Library APIs: `SearchIndex` and the Windows-only `NtfsEnumerator` adapter |
| DELIVERABLE | Portable search baseline plus a read-only NTFS metadata reader, dependency-free |
| ACCEPTANCE | Build, format, Clippy and synthetic unit tests on Windows and Linux; native NTFS ABI test on Windows; separate disposable-volume runtime test |
| IN_SCOPE | Portable library, Windows NTFS metadata adapter, synthetic and opt-in integration tests, documentation, test workflow |
| NON_GOALS | Raw sector access, disk writes, journal creation or incremental tracking, access-filtered user-facing results, persistent index, privileged service, GUI, installer, release, production performance claims |
| License | MPL-2.0 for project-authored source and build configs; maintainer selected 2026-12-28 |
| BLOCKERS | Disposable NTFS runtime test, accurate path and hard-link resolution, volume identity across remounts, ACL enforcement, snapshot consistency and real performance not verified |
| REPO_BRANCH | Existing draft feature branch feat/p0-01-search-core targeting main; P0.02 continuation |

## Privacy and security

Data class: local file names and paths can contain sensitive user information. Security owner: project maintainer. Ship no telemetry or network access. The portable core accepts supplied paths and never opens them. The P0.02 native adapter reads sensitive metadata only from explicit local NTFS drive selections and never elevates itself, writes to a volume, or logs records. It is not an authorization boundary. Future system-wide indexing must enforce access boundaries and a least-privilege service design before exposing results. Dependency and release security gates will be evaluated as those surfaces are added.
