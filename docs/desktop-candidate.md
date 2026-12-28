<!--
Dosya Yolu: REPO_ROOT/docs/desktop-candidate.md
Amac: Ilk Windows ekraninin kapsam ve kabul sinirlarini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.05 aday kaydi.
Bagimli Oldugu Katman: Documentation
-->

# P0.05 desktop candidate

## Run

Windows 10/11 target, normal user token only. From the repository root, use
`cargo run --locked -p turkuaz-desktop-search`. This is the sole application
entrypoint. No installer, persistent settings, keyboard shortcut registration,
startup scan or service. The version in the title comes from Cargo metadata.

The native window contains a folder path, explicit scan/cancel controls,
a filename query, a scrollable bounded list of full paths, and textual
status. It uses native system controls and accessibility colors. No file
opening, shell execution, clipboard export, or destructive operation.

## Boundary and limits

- The GUI accepts only a drive-letter path on a fixed local drive. The raw
  MFT/USN adapter is not a dependency of the desktop executable.
- No elevation is requested. Failure to establish a non-elevated process
  token blocks startup.
- Traversal is explicit, read-only, rejects reparse points, skips
  inaccessible directories and non-regular objects, and caps depth at
  64 and visited entries at 250,000. The skipped count is not a count of
  all inaccessible descendants. Cancellation or exhausted entry capacity
  discards the unfinished catalogue.
- Search uses the current-user path catalogue, verifies root containment,
  checks directory-list and file-read access at query time, and caps visible
  results at 200. File contents are not read. A new query/root clears
  previous results; canceled or outdated replies are discarded.
- Filesystem calls are not atomic handle-relative operations. Concurrent
  renames, ACL changes, reparse replacements, and access revocation after
  a result was displayed are not fully handled. A privileged service must
  not reuse this path checker as its authorization decision. Actual Windows
  ACL/junction tests, fixed-drive/substituted-drive behavior, and full
  privileged path authorization are prerequisites to wider publication.
- Cancellation is cooperative between filesystem operations, not a promise
  to interrupt blocked I/O. Only one background task is active at a time.
  A 200 ms query debounce limits work; the path-mode performance is not the
  compact NTFS synthetic benchmark.

## Acceptance matrix

| Check | Candidate coverage |
| --- | --- |
| Portable index, filtered-before-limit, cancellation, capacity and deleted result | Synthetic CI tests |
| Symlink root and subtree | Unix synthetic CI test; Windows junction/reparse test pending |
| Windows desktop executable | Windows build, ABI and hidden-window control smoke test |
| Elevated/normal launch, folder scan, keyboard navigation and cancel | Windows interactive verification pending |
| Native ACL revocation, reparse race, hard links, drive removal | NOT RUN |
| Light/dark/Turkuaz/automatic, persistence, high contrast | NOT RUN; system controls only in this candidate |
| DPI/zoom, screen reader, focus, long paths, responsive layout | NOT RUN; target-device smoke needed |
| Real-world folder/NTFS performance | NOT RUN; prior synthetic core benchmarks remain separate |

The first UI candidate deliberately retains native appearance pending a
single shared theme manager and target Windows rendering tests. It does not
claim theme-standard acceptance. These gaps prevent production acceptance.
No production release is authorized.
