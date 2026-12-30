<!--
Dosya Yolu: REPO_ROOT/docs/journal-tracking.md
Amac: USN gunlugu takip ve yeniden olusturma kontratini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.04 read-only journal, delta sinirlari ve native kabul.
Bagimli Oldugu Katman: Documentation
-->

# USN journal tracking (P0.04)

## Session and publication

The Windows adapter uses only `FSCTL_QUERY_USN_JOURNAL` and `FSCTL_READ_USN_JOURNAL` in addition to the existing read-only MFT enumeration. It never creates, deletes, resizes, or otherwise modifies a journal. It requests all reasons with no wait for new records; clients call bounded `refresh` operations between idle periods. Do not busy-loop. Kernel requests are synchronous; cancellation is checked between requests, not inside kernel I/O.

1. On a fresh handle, query the existing journal ID and NextUsn before MFT enumeration.
2. Build the compact base. Refuse observed duplicate file identities in a tracked catalogue; P0.05c retains a sorted full-reference lookup for parent-chain resolution. Validate the initial checkpoint again after enumeration; do not open a second drive handle for the same session.
3. Poll the journal using the signed USN cursor (not the MFT enumeration cursor). Validate bounds, V2.0 records, reason flags, ordering and progress. Check journal ID and available range before and after each returned page. A trimmed or reset journal, invalid cursor, unsupported record version, I/O failure, ambiguous event or exhausted delta budget invalidates the catalogue. No partial page is published.
4. Apply changes to a bounded in-memory delta keyed by full 64-bit references, shadowing all obsolete base matches before the result limit. Advance checkpoint only after successful processing of a whole page. Cancellation retains a private resumable cursor but blocks publication. A page budget can pause catch-up without losing the cursor.
5. Search is available only when caught up to the most recently queried tail and no rename is awaiting its new name. This is an eventual catalogue, not a point-in-time snapshot. A write after the last poll is visible on a later successful poll.

## Event policy and limitations

- Create and unambiguous rename-new records update name, parent and attributes. Delete takes precedence over accumulated creation/rename flags and creates a tombstone. Rename-old temporarily suppresses the reference; an unmatched old name blocks publication, including at tail. A later new-name record may resolve it. Mixed old/new flags require a prior pending rename or a matching repeated close record; otherwise rebuild. Conflicting repeated creation and resurrection of a deleted full identity also require rebuild.
- A hard-link change or observed duplicate baseline identity is not guessed; the tracked catalogue fails closed. Existing unobserved hard links are not fully represented by MFT enumeration. Real journal reason accumulation and multi-handle behavior require Windows fixture validation; conservative rebuilds or waiting for rename can occur. If an unmatched rename does not resolve, the caller must discard and rebuild (future service retry policy).
- A reparse-point change now invalidates the tracked catalogue and requests a rebuild. Content-only and other metadata changes are not name edits. Attributes from non-name changes and ACL security are not guaranteed current; no user-facing, authorized path results yet. See [raw path candidate contract](ntfs-path-candidates.md).
- Explicit delta limits cover touched identities (including tombstones), live raw name units and folded bytes. No in-place compact pool rewrite or background compaction. Reaching a limit requests rebuild; caller owns the rebuild, not automatic disk side effects.
- Checkpoint is scoped to a single open handle and only publicly observable in the caught-up state. No persistence or restart-token acceptance. Restart or remount requires a new baseline; durable identity and checkpoint persistence are P0.06 work.

## Verification and safety

Owner: maintainer. Data: sensitive raw local metadata, never logs or telemetry. Unit tests use synthetic journal bytes and a simulated source (create/delete/rename/move, ambiguous accumulated flags, gap/reset, ordering, cancellation, source failures, capacity and duplicate references). Windows ABI and existing synthetic performance CI remain required. An opt-in Windows test bootstraps the same tracked index against a designated disposable quiet NTFS fixture already having an active USN journal. Native runtime remains NOT RUN until authorized fixture availability. Before production, run controlled creates, deletes, renames across handles, journal rollover/recreation, volume removal, hard links and access checks. Do not change the journal on a personal/system volume.

## Synthetic delta performance

The release-profile benchmark creates a compact base of one million synthetic records, then applies 12,500 decoded synthetic journal events (10,000 touched identities: 5,000 deletes, 2,500 renames, 2,500 creates) in 125 pages. The apply timer excludes base construction, duplicate detection, fixture generation, journal byte decoding and kernel I/O. It checks that deleted/renamed old names are absent, new names and unchanged references are correct, and all pages are consumed without rebuilding the base. Four query timings use 21 warm samples and nearest-rank p95. This is not native disk performance or a live-watch latency measurement.

```sh
cargo +1.85.1 test --release --locked -p turkuaz-ntfs-indexer --lib live::tests::benchmark_live_delta -- --ignored --nocapture
```

## Microsoft documentation

- [FSCTL_QUERY_USN_JOURNAL](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_query_usn_journal)
- [FSCTL_READ_USN_JOURNAL](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_read_usn_journal)
- [USN_JOURNAL_DATA_V0](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-usn_journal_data_v0)
- [READ_USN_JOURNAL_DATA_V0](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-read_usn_journal_data_v0)
- [USN_RECORD_V2](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-usn_record_v2)
