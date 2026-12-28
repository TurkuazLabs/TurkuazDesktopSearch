<!--
Dosya Yolu: REPO_ROOT/PROJECT_CONTEXT.md
Amac: Kapsam ve proje kimligini kaydeder.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.04 kabul kosullari.
Bagimli Oldugu Katman: Documentation
-->

# Project context

| Field | Value |
| --- | --- |
| Repository | [TurkuazLabs/TurkuazDesktopSearch](https://github.com/TurkuazLabs/TurkuazDesktopSearch) |
| Repository ID | 1514058576 |
| GOAL | Fast, offline, local desktop search on Windows |
| CANONICAL_ENTRYPOINT | Future desktop application; no application entrypoint exists yet. Library APIs: portable `VolumeIndex` and Windows-only `LiveNtfsIndex` via `NtfsEnumerator`; `SearchIndex` retained as a compatibility baseline |
| DELIVERABLE | Compact volume-session base plus bounded journal delta, same-handle live polling, in-memory checkpoint validation and fail-closed rebuild signal; no external crates |
| ACCEPTANCE | Build, format, Clippy and synthetic unit tests on Windows and Linux; native NTFS ABI test on Windows; synthetic end-to-end page ingestion and error/cancellation tests; release-profile 1M-entry benchmark and 10K-change delta benchmark; journal parser, create/delete/rename/move, gap/reset, limit, cancellation and partial publication tests; separate disposable-volume runtime test |
| IN_SCOPE | Portable compact index, read-only journal query/read and internal delta integration, synthetic correctness and performance tests, documentation, test workflow |
| NON_GOALS | Raw sector access, disk writes, journal creation or modification, automatic background service, durable checkpoints, access-filtered user-facing results, persistent index, privileged service, GUI, installer, release, production performance claims |
| License | MPL-2.0 for project-authored source and build configs; maintainer selected 2026-12-28 |
| BLOCKERS | Disposable NTFS runtime test, accurate path and hard-link resolution, volume identity across remounts, ACL enforcement, point-in-time snapshot, actual journal event semantics and real performance not verified |
| REPO_BRANCH | Existing draft feature branch feat/p0-01-search-core targeting main; P0.04 continuation |

## Privacy and security

Data class: local file names and paths can contain sensitive user information. Security owner: project maintainer. Ship no telemetry or network access. The portable core accepts supplied paths and never opens them. The native adapter reads sensitive metadata only from explicit local NTFS drive selections and never elevates itself, writes to a volume, or logs records. Its compact base and live delta store sensitive raw metadata in memory; it does not resolve paths, persist data, or grant visibility. It is not an authorization boundary. Future system-wide indexing must enforce access boundaries and a least-privilege service design before exposing results. Dependency and release security gates will be evaluated as those surfaces are added.
