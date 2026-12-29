<!--
Dosya Yolu: REPO_ROOT/PROJECT_CONTEXT.md
Amac: Kapsam ve proje kimligini kaydeder.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.05 kabul kosullari.
Bagimli Oldugu Katman: Documentation
-->

# Project context

| Field | Value |
| --- | --- |
| Repository | [TurkuazLabs/TurkuazDesktopSearch](https://github.com/TurkuazLabs/TurkuazDesktopSearch) |
| Repository ID | 1514058576 |
| GOAL | Fast, offline, local desktop search on Windows |
| CANONICAL_ENTRYPOINT | Windows executable `turkuaz-desktop-search` (`crates/desktop-app/src/main.rs`); independent raw-NTFS library APIs retained, not linked into the executable |
| DELIVERABLE | P0.04 core plus native scoped folder-search UI, current-user folder catalogue, bounded/cancellable worker, filtered results and persistent appearance preference and internal bounded NTFS parent-chain candidate resolver and native root/current-process access verification and bounded current-process result publication API plus shared relative result contract and existing native folder-result consumption; P0.06a bounded binary folder snapshot encoding/restore and stale-candidate reauthorization; P0.06b opt-in DPAPI storage, native root identity, refresh and removal; no external crates |
| ACCEPTANCE | Build, format, Clippy and synthetic unit tests on Windows and Linux; native NTFS ABI test on Windows; synthetic end-to-end page ingestion and error/cancellation tests; release-profile 1M-entry benchmark, 10K-change delta benchmark and 200-result candidate path benchmark; journal parser, create/delete/rename/move, gap/reset, limit, cancellation and partial publication tests; authorization-before-limit, denial omission and fatal-batch discard tests; shared path format, root/query rejection and native folder result display smoke tests; version/scope/corruption/cancellation/limit snapshot tests, real synthetic file roundtrip and 100K synthetic codec benchmark; separate disposable-volume runtime test; scoped folder fixtures, native ABI, and manual Windows interaction/theme/DPI/access checks |
| IN_SCOPE | Portable compact index, read-only journal query/read and internal delta integration and raw parent-chain candidate resolution, current-user local folder catalogue and desktop UI, versioned folder snapshot codec and opt-in encrypted application cache, synthetic correctness and performance tests, documentation, test workflow |
| NON_GOALS | Raw sector access, raw volume writes, journal creation or modification, automatic background service, durable raw NTFS checkpoints, privileged NTFS user-facing results, raw NTFS persistent index, automatic unprotected folder snapshot storage, privileged service, installer, release, production performance claims |
| License | MPL-2.0 for project-authored source and build configs; maintainer selected 2026-12-28 |
| BLOCKERS | Disposable NTFS runtime test, actual raw-volume root/identity fixture, authenticated cross-user requester publication and hard-link completeness, volume identity across remounts, ACL enforcement, point-in-time snapshot, actual journal event semantics and real performance not verified; normal-user Windows end-to-end cache/DPAPI, cross-login isolation, interruption and reparse/ACL acceptance and live incremental freshness pending; theme settings implemented; theme rendering, high contrast, DPI and Windows desktop interaction/access acceptance pending |
| REPO_BRANCH | Existing draft feature branch feat/p0-01-search-core targeting main; P0.06b continuation |

## Privacy and security

Data class: local file names and paths can contain sensitive user information. Security owner: project maintainer. Ship no telemetry or network access. The portable core accepts supplied paths and never opens them. The native adapter reads sensitive metadata only from explicit local NTFS drive selections and never elevates itself, writes to a volume, or logs records. Its compact base and live delta store sensitive raw metadata in memory; the raw parent-chain resolver produces only untrusted relative metadata candidates; P0.05d adds a separate root binding and current-process handle check, not a requester publication grant. P0.05e restricts the new current-process search response to owned, verified-at-access-time relative paths, with explicit work/result/size bounds and generic fatal errors; raw APIs remain internal-use only. It does not persist raw data or grant cross-user visibility. It is not an authorization boundary. Future system-wide indexing must enforce access boundaries and a least-privilege service design before exposing results. Dependency and release security gates will be evaluated as those surfaces are added.

The Windows desktop candidate refuses elevated or unverifiable tokens and links only the portable core; P0.05f consumes bounded relative folder results under the current selected scope/query, rejecting stale/cancelled replies. The shared raw-free result syntax is not authorization. Its folder catalogue uses current-user filesystem access, rejects reparse traversal and rechecks candidate paths at disclosure. No privileged metadata crosses this boundary. P0.06a supports an in-memory serialized folder candidate snapshot requiring independently acquired directory identity, with bounded decoding and exact scope matching. P0.06b permits only an explicitly selected, current-user DPAPI-protected folder cache in verified fixed-drive LocalAppData. Default scans do not read or write it. A cached search checks native root identity before and after the existing access checks. Refresh and removal are explicit; no automatic incremental freshness or race-free guarantee. This is a best-effort path-based check, not a race-free privileged ACL implementation. See [desktop candidate](docs/desktop-candidate.md).
