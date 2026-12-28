<!--
Dosya Yolu: REPO_ROOT/docs/ntfs-path-candidates.md
Amac: Ham NTFS yol adayi ve sonraki yetki dogrulama sinirini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.05c tasarim, tehdit modeli ve kabul.
Bagimli Oldugu Katman: Documentation
-->

# P0.05c NTFS path candidates

The internal live index now supports bounded root-to-leaf reconstruction.
A sorted lookup of full 64-bit file references and original 32-bit ordinals
replaces the transient baseline duplicate set. The lookup is built once
during live catalogue construction. A binary lookup is used per unchanged
parent; the live delta shadows every base identity, including tombstones.
No full paths are stored for all records. The retained lookup costs typically
16 bytes per base record plus its own vector metadata, excluding allocator
overhead; the benchmark reports its actual estimated capacity.

## Contract

`LiveNtfsIndex::resolve_candidate(root, file, limits)` returns a borrowed,
untrusted volume-relative candidate only in the caught-up state.
`root` must be the independently verified full root file reference of that
exact opened volume session, not an assumed record number. The resolver
requires an observed self-parent directory root that is not marked reparse;
if the root record is absent or its actual native representation differs,
the candidate is rejected. P0.05d implements a separate native binding probe and bound-candidate method;
actual raw-volume fixture acceptance is still pending. Root itself is not a
filename result. See [native verification](ntfs-native-verification.md).

The candidate has exact UTF-16 names, full identities and observed attributes
of each component, in root-to-leaf order. The optional serialization has
only backslash-separated relative components, no namespace/drive prefix,
leading separator or terminator. The caller must NOT resolve it against CWD,
pass it to a shell, or display it as an authorized user result. It is metadata,
not a currently verified path; no filesystem I/O is performed.

- Missing/stale references, cycles, non-directory parents, observed reparse
  points/tombstones, invalid root and pending/invalid catalogue fail closed.
- Full sequence bits are never discarded. Directory rename/move is reflected
  in descendants without rebuilding their index entries; a deleted ancestor
  invalidates its descendants' candidates.
- Reject ambiguous Win32 components: separators, colon/alternate streams,
  NUL/control characters, dot/dot-dot, trailing spaces/dots, DOS device aliases
  (including extension cases and superscript digits), malformed UTF-16,
  names over 255 UTF-16 units. The raw source names remain preserved in the
  compact catalogue. Some legal names are deliberately omitted from this
  restricted candidate mode.
- Explicit defaults: 128 non-root components, 32,760 relative UTF-16 units;
  hard depth cap 256; separator units count toward length. Native absolute path
  length checks and filesystem-specific rules are additional requirements.
- Reparse point change events now invalidate the live catalogue and require
  rebuilding instead of continuing to use stale reparse attributes. Other
  metadata-only changes are not claimed current. This is deliberately a
  conservative rebuild policy and can cause more rebuilds.

## Trust boundary and threat model

Data owner: project maintainer. Data class: sensitive local metadata.
Threats include stale sequence identities, namespace traversal/alternate
streams, hard-link aliases, directory replacement, reparse redirection,
volume remount/reassignment, ACL revocation and privileged metadata
disclosure. The resolver only mitigates malformed or inconsistent catalogue
input and known changes. Native authorization is a separate security gate.

The existing desktop executable still does not depend on the raw NTFS crate.
No elevated service, broker, new process privilege or permission change is
introduced. P0.05d adds a same-session root binding probe and current-process handle-based
checks. A future publication adapter still must authenticate the requester and
verify current access in that requester's security context, not an elevated
collector's token. Authorize before publication/result limiting and never return
denied names, paths, counts or diagnostic details to an unprivileged client.
Real Windows ACL and hard-link tests remain required. Never treat lexically
safe metadata, a successful candidate resolution or the existing folder UI
as a substitute for that verification.

## Verification

Synthetic tests cover full sequence IDs, root constraints, Unicode, unsafe
components, missing ancestors, loops, bound exhaustion, duplicate lookup
entries, directory rename/move/delete, deleted leaf reuse, pending publication
and reparse-change invalidation. Run a repeatable release-profile benchmark:

```sh
cargo +1.85.1 test --release --locked -p turkuaz-ntfs-indexer --lib live::tests::benchmark_candidate_paths -- --ignored --nocapture
```

It builds a million synthetic records (one root, 1,000 directories and
998,999 leaves), measures retained lookup construction separately and measures
21 batches of 200 two-component candidate resolutions plus UTF-16
serialization. It excludes filesystem I/O, ACL, actual NTFS/USN records and
UI rendering. The exact candidate CI logs provide the measurements.
Actual raw-volume root binding, actual journal semantics, case-sensitive aliases,
hard-link visibility, race/adversarial ACL checks and end-to-end authorized
GUI results are NOT RUN / not implemented as applicable.

## References

- [USN_RECORD_V2](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-usn_record_v2)
- [Naming files, paths and namespaces](https://learn.microsoft.com/en-us/windows/win32/fileio/naming-a-file)
