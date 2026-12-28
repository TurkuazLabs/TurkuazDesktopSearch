<!--
Dosya Yolu: REPO_ROOT/docs/folder-snapshots.md
Amac: Klasor snapshot bicimi, kaynak sinirlari ve guvenli geri yukleme.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.06a codec adayi; uretim depolama etkin degil.
Bagimli Oldugu Katman: Folder Catalogue | Search Core
-->

# P0.06a scoped folder snapshots

## Goal and boundary

Restore the existing normal-user folder catalogue without recursively enumerating
every directory. The new library methods `FolderIndex::encode_snapshot` and
`FolderIndex::restore_snapshot` encode/decode a binary buffer. A native caller
must independently acquire and recheck the selected directory's filesystem
identity from a trusted handle, not from a user-supplied value or the snapshot.
The current window still uses the explicit scan workflow. No raw MFT records,
USN journal data, content, privileged service, external crate or production
snapshot disk writes are added. Tests write only synthetic fixtures.

The binary format is chosen to preserve exact UTF-16 names, stream bounded
records and avoid a database dependency. It is not SQLite or a durable journal.
It is discardable and versioned, rather than a user document format.

## V1 little-endian format

| Field | Size |
| --- | --- |
| Magic TDSFOLD followed by NUL | 8 bytes |
| Version (1), reserved flags (0) | 2 + 2 |
| Valid candidate row count | 4 |
| Independently acquired root identity: volume serial, full file ID | 8 + 16 |
| Selected and canonical root comparisons | Each u16 length, UTF-16 LE units |
| Relative candidate rows in insertion order | Each u16 length, UTF-16 LE units |
| CRC-32/ISO-HDLC of all preceding bytes | 4 |

Root strings are used only for exact comparison to the independently selected
and canonicalized root. They never select a root from the cache. Relative paths
use the same conservative syntax as shared search results; malformed entries
reject the entire restore. Unsupported versions/flags, extra bytes, truncation,
over-limit data, mismatched root/identity and cancellation also reject the batch.
CRC detects accidental corruption, not malicious writes or authentication.
No skipped/denied count, ACL grant, timestamps, contents or query history
is written into the buffer.

Limits: 64 MiB serialized buffer, 250000 rows, 32767 UTF-16 units per compared
root, existing 32760 units and 256 components per relative path, and 32 Mi
logical units across reconstructed absolute paths (including the root prefix).
The latter bounds root-prefix amplification from untrusted serialized data.
These are logical limits, not a strict RSS quota. Cancellation is checked during
row traversal and at each 64 KiB checksum chunk. No partial catalogue is
returned. Unsupported filename syntax is omitted at encoding, consistent with
the existing folder result policy; structurally invalid rows at decoding reject
the entire input.

## Freshness and authorization

A restored catalogue has `is_cached() == true`. It may miss newly created
or renamed paths; deleted or inaccessible candidates are filtered by the
existing current-user disclosure checks. The root is rechecked at both ends,
but its physical identity is supplied and must be checked by the native
adapter around each operation. No durable permission, cross-user isolation
proof, race-free filesystem view, automatic incremental scan or complete
freshness is claimed. A restored catalogue cannot be encoded again as though
freshly scanned. Its indexed count describes restored candidates; skipped
count is not retained and must not be represented as a new scan statistic.

## Pending native storage/UX gate

Security owner: project maintainer. Filename buffers are sensitive. Do not
write them unprotected. For Windows integration use an explicit cache choice
on the existing selected-folder workflow, native same-root handle identity,
current-user DPAPI encryption (not machine-wide), a verified current-user
LocalAppData location, bounded reads, exclusive temporary writes and checked
replacement/cleanup. Cache failure falls back to a fresh scan with honest
status. The user must be able to refresh and remove the saved cache. Do not
store plaintext snapshots, use CWD or write under an installation directory.
Do not persist raw NTFS metadata or activate automatic startup scanning.
Physical root binding, Windows storage durability/ACL/reparse race behavior,
DPAPI and actual UI behavior remain NOT RUN/not implemented in this stage.

Microsoft references for the next storage adapter:
[DPAPI protection](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptprotectdata),
[DPAPI unprotection](https://learn.microsoft.com/en-us/windows/win32/api/dpapi/nf-dpapi-cryptunprotectdata),
[known folder path](https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shgetknownfolderpath).

## Acceptance

Windows and Linux tests: actual synthetic cache file roundtrip and Unicode,
wrong scope and synthetic directory identity, missing/replaced root, checksum
and truncation, malformed path/header/count/length/trailing data (even with
recomputed checksum), cancellation, bounded allocation logic, stale deletion
and new file omission, empty catalogue, and refusal to re-save a restored
catalogue. An explicit release-profile 100K-generated-path benchmark measures
codec encode and restore times and serialized size, excluding actual disk I/O,
encryption, recursive filesystem scan and UI. Test identities are synthetic,
not proof of actual Windows root identity. Unix additionally checks a replaced
symlink root. No production release authorized.
