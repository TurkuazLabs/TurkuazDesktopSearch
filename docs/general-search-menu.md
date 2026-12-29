<!--
Dosya Yolu: REPO_ROOT/docs/general-search-menu.md
Amac: Varsayilan genel arama, native secici ve ust menu kabul kontrati.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.11 genel arama ve masaustu kullanilabilirlik adayi.
Bagimli Oldugu Katman: Presentation | Application | Filesystem
-->

# General search and native menu (P0.11)

The default scope is the mounted local drive letters that Windows classifies
as fixed. The search edit is enabled as soon as the normal-user application
opens; typing a valid nonempty query starts a memory-only candidate catalogue
on a background worker after the existing debounce. Nothing is scanned merely
on startup. During the first scan the latest text/filter selection remains
editable, a real visited-candidate count is displayed, and cancellation is
cooperative. Once built, the same in-memory filename search supports existing
literal/advanced syntax, Turkish case and file/folder filters.

General mode enumerates admitted fixed drive letters, checks each source
session before/after building and searching, and rejects drive-set or identity
changes during periodic idle checks. No raw NTFS, elevation, service, content
read, network directory traversal, persistence or whole-volume watcher.
Removable/optical/network sources remain available only through optional
selected-folder mode (network requires explicit opt-in). Some USB drives may
be classified as fixed by Windows.

A breadth-first candidate walk checks ordinary ancestors and canonical
containment before traversing directories. The current-user scoped result
contract rechecks visibility, type, accessible parent directories and leaf
before disclosure. This is best-effort path-based authorization, not
atomic handle-relative access. The total scan budget of 1,000,000 visited
entries and 128 MiB of candidate path bytes is divided across discovered
drives; per-drive frontier, depth and result budgets are also bounded.
Path bytes are a logical budget, not a process memory guarantee. A partial
catalogue is retained and explicitly indicated when limits or omitted
locations make coverage incomplete. No claim of exhaustive disk coverage.
All scopes together publish at most 200 displayed rows and 256 Ki UTF-16
result units. General mode does not watch changes or save its index; deleted
or inaccessible candidates are checked at publication, new paths require
Refresh. First scan time on a physical machine is not yet measured.

## Native UI

The original single window has native Dosya, Duzenle, Gorunum, Araclar and
Yardim menus. File offers general scope, folder selection, refresh, cancel
and exit; Edit offers current search focus/copy/paste/clear; View offers
theme and automatic method selections, an on-demand appearance panel and
appearance-only reset; Tools offers selected-folder cache and network opt-in;
Help offers usage and actual version. Theme/menu changes preserve query and
result state. Default search workspace has no persistent theme panel.
Menus use Windows system menu rendering; custom theme state remains in the
existing themed controls. No imitation of a specific application's menu art.

The folder picker uses the native Windows shell folder dialog with no
new-folder action. On cancellation or a nonrepresentable path the current
scope stays unchanged. Selecting a folder updates the location and starts
the existing selected-folder scanner. General mode returns with a blank
location and the existing query, and rebuilds when required.

## Acceptance

- Synthetic native fixture uses two isolated fixed-directory scopes via
  injected roots; default typing launches a general worker, publishes both
  results, filters, retains search state on menu theme changes, switches to
  folder and back, rechecks deletion, and invalidates replaced roots.
- Portable library fixture verifies partial capacity, path-byte limit,
  cancellation and existing visibility checks.
- Existing normal-user guard, folder watcher, encrypted selected-folder
  snapshots, raw-index isolation and synthetic benchmark gates remain.
- Real Windows 10/11 normal-user interactive startup, menu keyboard and
  folder picker confirm/cancel, DPI and 3-theme rendering, physical general
  scan coverage/time/RSS and raw whole-volume NTFS acceptance remain
  independent manual gates. No installer/release/merge authorization.
