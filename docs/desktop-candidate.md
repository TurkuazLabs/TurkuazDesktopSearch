<!--
Dosya Yolu: REPO_ROOT/docs/desktop-candidate.md
Amac: Ilk Windows ekraninin kapsam ve kabul sinirlarini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.05 aday kaydi.
Bagimli Oldugu Katman: Documentation
-->

# P0.05 desktop candidate

P0.11 supersedes the original initial folder-only UI described below: [default general search and native menus](general-search-menu.md) now use a user-initiated memory-only fixed-drive candidate, with optional selected-folder mode. The original folder-specific authorization/cache/live mechanics remain in that mode. Native interactive acceptance remains pending.

## Run

Windows 10/11 target, normal user token only. From the repository root, use
`cargo run --locked -p turkuaz-desktop-search`. This is the sole application
entrypoint. No installer, whole-volume persistent index, keyboard shortcut registration,
startup scan or service. The version in the title comes from Cargo metadata.

The native window contains a folder path, explicit scan/cancel controls,
a filename query, a scrollable bounded list of full paths, and textual
status. Appearance settings below the results allow three palettes and an automatic selection. No file
opening, shell execution, clipboard export, or destructive operation.

## Appearance

The P0.05b appearance manager keeps one existing native window and three
semantic client palettes (light, dark, Turkuaz), derived from the reviewed
design baseline at commit `95f9ea8361a83fe71d93b470db725437115c9476`.
No private standard document or runtime network lookup is required.

- Default and reset: automatic, local time, light from 07:00 inclusive
  until 19:00 exclusive. Manual choices override automatic behavior.
  The time inputs accept HH:MM, including midnight-spanning schedules;
  invalid or equal start times do not replace the active schedule.
- The alternative Windows preference reads the current-user app theme
  preference on a best-effort basis; an unknown/missing value falls back
  to local time with a textual status. Local time, setting changes and
  high contrast are reevaluated at least on a one-second UI poll while
  the message loop is running. This also catches resumed/changed clocks.
- A single versioned DWORD under
  `HKCU\Software\TurkuazLabs\TurkuazDesktopSearch\AppearanceV1`
  stores only selection, method and both minutes. Missing or invalid
  values default safely. Reset changes appearance only. A failed write
  is reported without losing the current in-memory selection.
- The client background, edit/list colors, labels and pushbuttons use the
  palette. Native selection, scrollbars, combobox drop-down chrome, title bar
  and message boxes can retain OS styling; dark title bar is best effort.
  When Windows high contrast is active or cannot be checked, the native
  system colors take precedence. No theme change recreates the controls,
  restarts the process, discards results or cancels an operation.
- This candidate does not claim visually verified full theme coverage,
  accessibility certification or DPI acceptance. Real Windows 10/11
  rendering, actual system theme/high-contrast transitions, hover/focus
  states, keyboard navigation and edit/list selection contrast require
  interactive validation.

## Boundary and limits

- The GUI accepts only a drive-letter path on a fixed local drive. The raw
  MFT/USN adapter is not a dependency of the desktop executable. P0.05c
  adds internal [raw candidate path resolution](ntfs-path-candidates.md), and P0.05d adds [native root/current-process checks](ntfs-native-verification.md), not cross-user authorization or NTFS UI publication.
- No elevation is requested. Failure to establish a non-elevated process
  token blocks startup.
- Traversal is explicit, read-only, rejects reparse points, skips
  inaccessible directories and non-regular objects, and caps depth at
  64 and visited entries at 250,000. The skipped count is not a count of
  all inaccessible descendants. Cancellation or exhausted entry capacity
  discards the unfinished catalogue.
- Search uses the current-user path catalogue, verifies root containment,
  checks directory-list and file-read access at query time, and caps visible
  results at 200, examining up to 1024 exact current matches and retaining up
  to 262144 relative UTF-16 units. Results may be incomplete even below the row
  cap. File contents are not read. P0.05f uses the common relative result shape
  and binds each batch to the exact selected root and query. A new query/root
  clears previous results; canceled or outdated replies are discarded. See
  [desktop result integration](desktop-result-integration.md).
- Filesystem calls are not atomic handle-relative operations. Concurrent
  renames, ACL changes, reparse replacements, and access revocation after
  a result was displayed are not fully handled. A privileged service must
  not reuse this path checker as its authorization decision. Actual Windows
  ACL/junction tests, fixed-drive/substituted-drive behavior, and full
  privileged path authorization are prerequisites to wider publication.
- Cancellation is cooperative between filesystem operations, not a promise
  to interrupt blocked I/O. Only one background task is active at a time.
  A 100 ms query debounce limits work; the path-mode performance is not the
  compact NTFS synthetic benchmark.

P0.06a implements a bounded folder snapshot codec. P0.06b adds optional current-user encrypted storage on the existing window, with three modes: memory only (default), use saved index or scan, and refresh from disk. Remove saved cache deletes only the application snapshot, not the in-memory index or searched files. Cached candidate counts are marked stale; paths added while closed may be missing until refresh. P0.06c tracks the explicitly selected scope after Tara, reconciling dirty directories and rerunning the current query without walking unchanged descendant trees. If notification continuity is lost or a bounded reconcile fails, clear results and require Tara again. Tracking unavailable at startup is reported; manual scan mode remains usable.
See [folder snapshots](folder-snapshots.md).

## Advanced query controls

After scanning, type a name, multiple terms, quoted phrase, wildcard or `ext:` filter. Select all/files/folders and Unicode/Turkish/sensitive matching in the existing window. The query and both controls are captured together for each worker. Changing any of them clears old results. The status reports bounded incomplete searches rather than falsely implying that every matching item was examined. No query or filter history is saved. See [advanced queries](advanced-query.md).

## Acceptance matrix

| Check | Candidate coverage |
| --- | --- |
| Portable index, filtered-before-limit, cancellation, capacity and deleted result | Synthetic CI tests |
| Symlink root and subtree | Unix synthetic CI test; Windows junction/reparse test pending |
| Windows desktop executable | Windows build, ABI and hidden-window controls/synthetic folder result publication smoke test |
| Current-user encrypted folder cache | Windows synthetic DPAPI, directory identity, encrypted file replacement/removal and opt-in controls tests; actual normal-user workflow and cross-login behavior pending |
| Elevated/normal launch, folder scan, keyboard navigation and cancel | Windows interactive verification pending |
| Native ACL revocation, reparse race, hard links, drive removal | NOT RUN |
| Light/dark/Turkuaz/automatic, persistence | Resolver/contrast/encoding tests, isolated HKCU roundtrip and hidden native control preservation test; interactive rendering pending |
| High contrast, OS theme clock/resume events | Adapter implemented; target-device behavioral/render validation pending |
| DPI/zoom, screen reader, focus, long paths, responsive layout | NOT RUN; target-device smoke needed |
| Real-world folder/NTFS performance | NOT RUN; prior synthetic core benchmarks remain separate |

The shared theme manager and scoped folder UI remain candidate work. No claim
of full theme-standard acceptance or privileged NTFS authorization is made.
These gaps prevent production acceptance.
No production release is authorized.
