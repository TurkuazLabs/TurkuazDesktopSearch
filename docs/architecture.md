<!--
Dosya Yolu: REPO_ROOT/docs/architecture.md
Amac: Arama motoru mimarisini ve risk sinirlarini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.05 tasarim kaydi.
Bagimli Oldugu Katman: Documentation
-->

# Architecture

## Current

`search-core` is a portable Rust library. Callers insert a file or directory path; the index stores the original path and a lowercased copy of the final path component. Search is a bounded linear substring scan, returning original paths in insertion order. An empty query or zero result limit returns no matches.

The original path-based API remains a correctness baseline for callers providing paths. P0.03's `VolumeIndex` stores only volume-session file/parent references, attributes, exact UTF-16 name units and folded UTF-8 keys in shared pools. Hot search keys contain a 32-bit end offset and 32-bit bigram mask. Candidates are always verified using exact substring matching. Matching uses Rust Unicode lowercasing; it is not full Unicode case folding or Turkish locale-specific matching. Invalid Unicode uses replacement characters only in the match key; original paths and UTF-16 units are preserved in their respective APIs.

`ntfs-indexer` is now an independent workspace member. Its safe portable decoder validates the V2.0 record lengths, filename bounds and enumeration progress; raw UTF-16 names and full 64-bit file/parent references are preserved. The Windows-only adapter opens an explicitly selected local NTFS volume with read-only access, owns the handle, and reuses a 256 KiB I/O buffer. Each page is validated before it is returned; errors terminate that enumeration. No raw-sector parser or journal creation. See [NTFS enumeration](ntfs-enumeration.md).

The native adapter can consume a fresh enumeration into the compact index, with explicit logical limits and cancellation checks between I/O pages. An error or cancellation discards the unfinished index. An EOF-complete enumeration is not a consistent filesystem snapshot or access-filtered catalogue. See [compact index](compact-index.md).

P0.04 adds the same-handle, read-only USN journal query/read adapter and bounded name delta layered over the compact base. An in-memory checkpoint is captured before initial enumeration, then checked before and after journal page reads. Results are blocked until the observed tail is reached and rename pairs are resolved. Errors invalidate the live catalogue; a fresh baseline is required. See [journal tracking](journal-tracking.md).

P0.05 adds `desktop-app`, the native Windows executable and its independent current-user folder catalogue. The executable depends on the portable path search API only; it cannot access the raw NTFS index. Scanning and bounded matching are dispatched to a single background task with cancellation. A current-user filesystem check filters candidates before the result cap. This path-mode adapter is deliberately not a privileged authorization service. See [desktop candidate](desktop-candidate.md).

P0.05c adds a sorted full-reference lookup and a bounded raw parent-chain resolver to the tracked catalogue. Changed/removed parents are resolved against the current live overlay, not the base. The result contains exact component names and identities, never an authorized path. P0.05d adds an explicit GUID-root/by-ID binding probe on the opened volume, and handle-relative current-process read checks with identity, reparse and link validation. It refuses elevated/impersonating processes. P0.05e adds a cancellable streaming match visitor and a bounded result collector: each current candidate must be resolved and natively verified before its relative UTF-16 path is retained. No per-candidate failures, counts or raw metadata leave this result API. P0.05f shares the relative UTF-16 result shape and structural component policy in the portable core, and binds folder results to the current native window's selected root/query. The desktop still does not link raw NTFS APIs. See [desktop result integration](desktop-result-integration.md). Privileged-to-requester publication, actual raw-volume binding and native acceptance remain future gates. See [result publication](ntfs-result-publication.md). See [native verification](ntfs-native-verification.md). See [NTFS path candidates](ntfs-path-candidates.md).

P0.06a adds a bounded binary codec to the scoped folder catalogue. Only structurally valid relative candidate paths are encoded; exact selected/canonical root and an independently supplied directory identity are checked before restore. Restored candidates use the existing disclosure-time checks and are explicitly stale. P0.06b adds a private Windows-only storage adapter to the existing desktop executable: independently read native directory ID, current-user DPAPI, fixed LocalAppData cache target, bounded I/O, exclusive temporary file and checked replacement, explicit refresh/removal and fresh-scan fallback. The default remains memory-only. Cached searches also check the native directory identity before and after the path disclosure checks. No raw volume persistence or automatic startup behavior. P0.06c adds a separate native ReadDirectoryChangesW watcher for the explicitly selected folder, armed before scanning, with a bounded channel and loss detection. The portable folder layer validates notification names and reconciles affected parent listings and newly created/changed trees; updates are built off-thread and published only as complete batches. Search still checks access at disclosure and native root identity. See [live folder tracking](folder-live.md). See [folder snapshots](folder-snapshots.md).

P0.07 extends the portable path index with a compiled, bounded name predicate. It uses pre-folded Unicode and optional distinct pre-folded Turkish keys in one boxed string per path, optional sensitive matching, whole-name wildcards, AND/quoted terms and OR extension alternatives. The desktop applies file/folder type at disclosure with current metadata and retains existing path authorization/limits. Request binding includes raw text, type and case. Compact/raw NTFS APIs and snapshot bytes are unchanged. See [advanced queries](advanced-query.md).

## Planned boundaries
- Volume identity beyond one session, native same-volume root and component verification, full hard-link handling, incremental compaction and durable snapshot/checkpoint versioning.
- `search-service`: explicit privilege separation, authorized access to results, journal checkpoints and safe rebuilds on gaps.
- Extend the existing desktop application with virtualized rows, persistent settings, approved theme controls and authorized NTFS integration; do not add a parallel UI.

Protect path and permission information. Do not assume a globally indexed file is visible to an unprivileged caller. Test ACL changes, hard links, junctions, volume removal and journal reset before claiming system-wide correctness.

## Performance targets (unmeasured)

Target: one million entries searched within 50 ms under a documented workload, initial NTFS indexing within 10 seconds on a suitable SSD, and low idle resource consumption. Measure latency percentiles, peak memory and index build time on named hardware and realistic data before publishing any claim.
