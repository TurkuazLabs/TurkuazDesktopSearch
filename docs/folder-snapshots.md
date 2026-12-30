<!--
Dosya Yolu: REPO_ROOT/docs/folder-snapshots.md
Amac: Klasor snapshot bicimi, kaynak sinirlari ve guvenli geri yukleme.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.06a codec, P0.06b istege bagli Windows depolama adayi.
Bagimli Oldugu Katman: Folder Catalogue | Search Core
-->

# P0.06a/b scoped folder snapshots

## Goal and boundary

Restore the existing normal-user folder catalogue without recursively enumerating
every directory. The new library methods `FolderIndex::encode_snapshot` and
`FolderIndex::restore_snapshot` encode/decode a binary buffer. A native caller
must independently acquire and recheck the selected directory's filesystem
identity from a trusted handle, not from a user-supplied value or the snapshot.
The current window still uses the explicit scan workflow. P0.06b permits a
single optional encrypted folder cache. No raw MFT records, USN journal data,
content, privileged service or external crate is added. Tests write only
synthetic fixtures, not the actual application cache.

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
proof, race-free filesystem view, or complete freshness is claimed. P0.06c watches changes after the explicit scan starts, but does not replay offline changes or automatically update the saved snapshot; see [live folder tracking](folder-live.md). A restored catalogue cannot be encoded again as though
freshly scanned. Its indexed count describes restored candidates; skipped
count is not retained and must not be represented as a new scan statistic.

## P0.06b native storage and controls

The current window offers memory-only (default), load-or-build and refresh.
Only the latter two modes opt in; no automatic scan or cache I/O at startup.
The one saved snapshot belongs to the last explicitly saved folder. A missing,
invalid, mismatched or unavailable cache falls back to a fresh scan; failure
to save is reported without invalidating the fresh scan. Refresh bypasses
restore. Remove cache deletes the saved application file only; the current
in-memory index remains. Selecting memory-only does not erase an older cache.

Security owner: project maintainer. The adapter resolves the current user's
LocalAppData through SHGetKnownFolderPath, only accepting fixed-drive,
non-reparse directories. It stores only DPAPI-protected bytes at
`%LOCALAPPDATA%\TurkuazLabs\TurkuazDesktopSearch\folder-v1.dpapi`.
No machine-scope flag or interactive DPAPI prompts; no plaintext file writes.
The native selected-root identity comes from FILE_ID_INFO on a directory handle
and is rechecked around restore, save, and cached searches. No directory
identity is taken from the file itself as authority. Reads are bounded by
65 MiB and reject nonregular/reparse targets. Writes use exclusive temporary
files in the same directory, sync before replacement, check cancellation and
the target before rename, and attempt cleanup on failure. A pre-replacement
failure leaves the previous file in place. Abrupt termination may leave an
encrypted temporary file; power-loss durability, secure deletion, rollback
protection and races with same-user processes are not guaranteed.

DPAPI is at-rest protection, not a defense against the same logged-in user's
malware or an administrator. Plaintext exists in process memory. This is not
a privileged authorization boundary. OS path checks and rename are not
race-free handle-relative transactions. Normal-user Windows runtime,
cross-login behavior, ACL/junction races, interrupted operations and
interactive UI remain acceptance gates.

Microsoft references:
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
encryption, recursive filesystem scan and UI. Codec test identities are synthetic. Windows-only synthetic fixture tests separately exercise actual native directory identity, DPAPI encrypt/decrypt, invalid ciphertext, encrypted cache replacement, cancellation, removal, nonregular target refusal, known-folder resolution and opt-in mode selection. These are not full normal-user desktop or cross-login acceptance. Unix additionally checks a replaced
symlink root. No production release authorized.
