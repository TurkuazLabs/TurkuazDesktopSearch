<!--
Dosya Yolu: REPO_ROOT/docs/desktop-result-integration.md
Amac: Ortak sonuc kontrati ve masaustu tuketim sinirlarini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.05f guvenli entegrasyon adayi; broker henuz yok.
Bagimli Oldugu Katman: Search Core | Desktop | NTFS Result Publication
-->

# Desktop result integration

## Implemented

- `search-core::RelativePaths` is the common bounded, owned, Windows-relative
  UTF-16 result shape. It has no root, file ID, metadata attributes, denial
  count, rejected name, completeness flag or query. Shared syntax validation
  rejects empty components, traversal, streams, rooted/drive/namespace names,
  device aliases, control characters, malformed UTF-16 and trailing dot/space.
  The NTFS resolver and both result producers use the same component policy.
- Global shape limits: 1000 rows, 1,048,576 UTF-16 units total, 32,760 units per
  path, 256 components per relative path, 255 units per component. Lower
  request limits remain enforced by each producer. Rejection of an individual
  row leaves the shape unchanged. Structural validity is **not** authorization.
- `LiveNtfsIndex::search_current_user` retains its existing current-process
  access check before building the common shape. Its wrapper can be consumed
  into that shape in a trusted context. It does not provide a root or token
  binding or permission to publish it to an arbitrary process.
- The current `FolderIndex::search_batch` performs the existing scoped
  current-user access checks, encodes only relative ordinary components, and
  returns a `ScopedSearchResults` with the captured root and query. The native
  worker now uses this path, not the previous absolute-path vector. The
  portable compatibility method still returns full paths reconstructed from
  its own scope. Only normal Windows path syntax is supported in result rows;
  filename variants that cannot be represented by the common policy are
  omitted, including on portable fixture hosts.
- The folder backend streams exact matches and checks cancellation during a
  no-match scan (every 256 records), at candidate checks and before return.
  The folder query limit is 512 UTF-16 units (the native edit control limit).
  Work is capped at 1024 exact matches, output at 200 whole rows and 262144
  relative UTF-16 units. These are logical bounds, not time or RSS guarantees.
  A result can be truncated below 200 rows; no completeness claim.
- The window matches the currently selected folder, active catalogue and exact
  query before display. It reconstructs paths component-by-component from the
  independently selected root, and the existing task gate discards cancelled
  replies. A stale root or query cannot supply a new root or override the
  current request. No files are opened, executed or modified by the consumer.
  No additional user entry point, network, service, installation or elevation.

## Security and future NTFS integration

Security owner: project maintainer. Data class: sensitive local paths. The
shared shape does not authenticate a requester, bind a volume identity, or
prove access. It must never be used to launder arbitrary raw names.

The existing desktop executable still links only search-core. Actual whole-volume
NTFS indexing needs a separately approved design: keep raw metadata in a trusted
process; authenticate the actual local requester rather than trusting supplied
user IDs; independently bind the requested volume and request generation;
authorize each candidate under the verified requester token without privilege
bypass; return only the bounded shared result shape plus authenticated request
correlation; reject stale/cancelled/mismatched responses and reauthorize file
actions. A persistent privileged service, IPC endpoint, token impersonation,
or raw metadata sharing is not implemented or authorized by P0.05f. Do not
pass raw catalogue data to an unprivileged process merely for authorization.

Path-mode checks remain best effort, non-atomic and same-user only. File and
ACL changes after verification, drive remounts and timing side channels remain
unresolved. No proof of actual standard-user raw NTFS search, cross-user
isolation, real disk latency or complete Windows interaction/render acceptance.

## Acceptance

Portable tests exercise shared structural bounds, invalid input omission,
exact Unicode roundtrip, cancellation with no matches, scoped response
acceptance/rejection, candidate work limits, and missing root/path behavior.
NTFS synthetic tests consume the shared shape after mock native verification.
Windows hidden-window tests exercise actual list-box publication using a
synthetic folder (including stale root/query rejection), not a live normal-user
raw disk or privileged broker. Existing Windows and Linux CI gates remain.
No production release is authorized.
