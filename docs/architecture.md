<!--
Dosya Yolu: REPO_ROOT/docs/architecture.md
Amac: Arama motoru mimarisini ve risk sinirlarini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.01 tasarim kaydi.
Bagimli Oldugu Katman: Documentation
-->

# Architecture

## Current

`search-core` is a portable Rust library. Callers insert a file or directory path; the index stores the original path and a lowercased copy of the final path component. Search is a bounded linear substring scan, returning original paths in insertion order. An empty query or zero result limit returns no matches.

The prototype allocates one folded name per entry and a full path per entry, retaining duplicates. It is a correctness baseline, not a compact or tuned index. Matching uses Rust Unicode lowercasing; it is not full Unicode case folding or Turkish locale-specific matching. Non-Unicode filenames may use replacement characters for matching, while the returned path is preserved without lossy conversion.

## Planned boundaries

- `ntfs-indexer`: read-only Windows volume enumeration via documented Windows APIs; no raw disk parser in the initial design.
- `search-index`: stable file identity, parent links, compact name storage, snapshot versioning and benchmark-driven lookup.
- `search-service`: explicit privilege separation, authorized access to results, journal checkpoints and safe rebuilds on gaps.
- `desktop-ui`: one canonical Windows desktop application with cancellation and virtualized results.

Protect path and permission information. Do not assume a globally indexed file is visible to an unprivileged caller. Test ACL changes, hard links, junctions, volume removal and journal reset before claiming system-wide correctness.

## Performance targets (unmeasured)

Target: one million entries searched within 50 ms under a documented workload, initial NTFS indexing within 10 seconds on a suitable SSD, and low idle resource consumption. Measure latency percentiles, peak memory and index build time on named hardware and realistic data before publishing any claim.
