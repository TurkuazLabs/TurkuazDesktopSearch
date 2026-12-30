<!--
Dosya Yolu: REPO_ROOT/docs/compact-index.md
Amac: Kompakt indeks kontrati, performans ve kabul sinirlarini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.03 tasarim ve sentetik benchmark.
Bagimli Oldugu Katman: Documentation
-->

# Compact volume-session index (P0.03)

The application goal remains one offline Windows desktop search UI. This is an internal portable data structure, not a second executable or an authorization boundary. The original path-based `SearchIndex` is unchanged for compatibility.

## Storage and query

- `VolumeIndexBuilder` copies full file/parent references, attributes and exact UTF-16 units into shared storage. Entries are immutable after `finish`; duplicate references are retained and insertion order is preserved. There is no per-entry owned path or owned name allocation in the finished compact index.
- Cold metadata has two 64-bit references, a 32-bit attribute field and a 32-bit cumulative raw-name end. Hot keys have a 32-bit cumulative lowercase UTF-8 name end and 32-bit mask. On the current 64-bit layouts this is 32 bytes of metadata/key storage per entry before pool capacity, allocator overhead and the name bytes.
- For a query, the byte-bigram mask eliminates some nonmatches. Any true byte substring has a subset of the name's bigrams. Collisions can only cause extra candidate checks; exact substring matching is always required. One-byte queries have no bigram filter. Search is still worst-case linear, not a full inverted index.
- Lowercase is Rust Unicode lowercase, not locale-specific case folding. Invalid UTF-16 is lossy only in the match key, never in the raw result. Query results borrow names and are bounded by the caller's limit.
- Logical limits for record count, raw name units and folded bytes are mandatory. Offsets are cumulative checked 32-bit values. A rejected record leaves previous logical records intact. Geometric vector growth means capacity and peak memory can exceed logical size; limits are not an OS memory quota.

## Native ingestion

`NtfsEnumerator::build_index` consumes a fresh (cursor zero) read-only enumeration, using the portable builder. It checks cancellation before and after every synchronous page and publishes the index only on successful EOF. Any source, allocation/limit or cancellation failure returns an error without a partial index. The OS request itself is not cancellable through this API. The integration is tested with synthetic page input, not actual volumes in CI.

The index is scoped to one opened volume session, not a globally durable file identity. It contains no pathname reconstruction, hard-link resolution, authorization, or USN-consistent filesystem snapshot. Record USNs are not retained in the compact base; P0.04 adds a separate same-handle in-memory journal checkpoint and bounded live delta. See [journal tracking](journal-tracking.md). Do not expose records across privilege boundaries before ACL enforcement. No disk writes, telemetry or persistent index.

## Reproducible benchmark

From repository root with the pinned toolchain:

```sh
cargo +1.85.1 bench --locked -p turkuaz-search-core --bench compact_index
```

One million deterministic synthetic names and identical file/parent references and attributes. The heap reference stores each raw name and folded name separately. Both implementations use the same Unicode lowercase substring semantics, insertion order and limit of 100 results. Every query's complete bounded results are checked for equality before timing. Fixed queries: common, late match, absent, single-byte absent and Unicode. One warmup and 21 release-profile samples per query/implementation; report nearest-rank p50 and p95, build time (including fixture generation), and owned capacity bytes.

Capacity estimates include the index/heap value and backing allocation capacities; exclude allocator overhead, OS RSS, peak build memory, other process allocations and test fixture temporaries. Both indexes reside in the benchmark process, so process memory is not the compact index footprint. Hosted runner measurements vary with CPU scheduling and OS; no absolute latency threshold is a CI gate. Actual hardware and Windows 10/11 isolated NTFS acceptance remain separate. The production speed target is not verified by synthetic CI.

## Acceptance

- Existing portable search regression tests.
- UTF-16 preservation, full reference and duplicate preservation, exact match equivalence, substring/mask collision tests, empty/limit behavior, offset and pool bounds.
- Simulated pages: EOF publication, source error, budget error and cancellation without a published partial index.
- Windows/Linux format, lint, locked build, unit tests and benchmark correctness checks.
- Actual NTFS enumeration remains opt-in and NOT RUN until a designated disposable volume is available. No release or main merge authorized.
