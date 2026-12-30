<!--
Dosya Yolu: REPO_ROOT/docs/folder-live.md
Amac: Canli klasor takibi, sinirlar ve kabul kapilarini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.06c aday kontrati.
Bagimli Oldugu Katman: Windows Adapter | Folder Catalogue
-->

# P0.06c scoped live folder tracking

After an explicit folder scan request, a dedicated worker opens a non-elevated
directory notification handle, independently compares its native FILE_ID_INFO
to the selected directory, and arms ReadDirectoryChangesW before scanning or
restoring a snapshot. Name, directory, attribute and security notifications
are dirty hints, not a log of trusted filesystem operations. The same native
directory identity is checked periodically and around each cached/watched
search and reconciliation. If opening the watcher fails, manual folder mode
remains available and tracking is marked unavailable.

The adapter uses one asynchronous operation, a DWORD-aligned 64 KiB buffer,
a bounded eight-page channel and a private manual-reset event. A background
thread owns the handle, buffer and OVERLAPPED until completion; shutdown
signals cancellation and drains outstanding I/O on that worker, not the UI.
The app does not monitor unselected drives, start a service, request elevation,
or persist any notification log. Filename notifications are sensitive and
remain in RAM. No additional dependencies.

The portable decoder validates the whole page, actions, record alignment,
offsets, and exact relative UTF-16 path components. A zero-byte completion,
malformed record, watcher discontinuity, root change or queue overflow
invalidates live results. The dirty set is limited to 256 distinct paths and
256 Ki UTF-16 units per batch. A batch exceeding limits requires explicit
Tara/refresh; no partial result is installed.

The reconcile worker resolves currently existing parent directory identities
by path (including canonical spelling); if a parent disappeared, it ascends
to an existing ordinary parent. It enumerates affected immediate parent
listings, removes disappeared child trees, and walks only new/explicitly
dirty child directories. It retains unaffected descendant paths, while
building a new in-memory search index. Work is capped at 25,000 visited
entries per batch and 250,000 catalogue entries. An unexpectedly large or
inaccessible parent may require a full explicit refresh. In-memory index
reconstruction is still proportional to the catalogue size; this is not
an indexed mutable tree or a zero-copy update. No full disk traversal on
every notification. Cancellation, failure or overflow never installs a
partially reconciled index. Existing current-user disclosure checks remain
mandatory and old query replies are suppressed while changes are pending.

A restored snapshot remains potentially stale: notifications do not cover
changes while the application was closed. Live updates do not rewrite the
encrypted saved snapshot. Explicit refresh remains required for a fresh
persisted snapshot. No automatic startup scan, no saved raw NTFS catalogue,
no claim of atomic filesystem consistency, instant notification delivery,
race-free authorization or full namespace completeness. File/parent
renames, short-name aliases, access revocation, substituted drives,
reparse races and directory replacement require real target-device testing.
A live status describes monitoring, not a guarantee of complete freshness.

Security owner: project maintainer. Native watcher data is sensitive file-name
metadata; no logs, writes to watched folders or elevated broker are added.
No automatic gap-triggered full scan; the existing refresh operation is the
explicit recovery path. The watcher may fail or lag on unsupported filesystems
or intense workloads. The Windows runtime and real latency remain acceptance
gates.

Tests: portable synthetic notification parser (invalid/malformed/overflow),
batch merge limit, rename/create/delete/move, new and removed subtrees,
cancellation, unavailable root and Unix link rejection; Windows synthetic
native directory notification and reconciliation plus hidden-window stale
result rejection. Actual normal-user interactive acceptance is separate.

Microsoft references:
[ReadDirectoryChangesW](https://learn.microsoft.com/windows/win32/api/winbase/nf-winbase-readdirectorychangesw),
[FILE_NOTIFY_INFORMATION](https://learn.microsoft.com/windows/win32/api/winnt/ns-winnt-file_notify_information),
[CancelIoEx](https://learn.microsoft.com/windows/win32/fileio/cancelioex-func).

## P0.18 - Windows olay yonetimi

Her izleyici kendi adsiz olayini kullanir. Islem tamamlanmadan ayni olay
ve tampon tekrar kullanilmaz. Is parcacigi degisiklikte uyanir ve en gec
50 ms bekleme suresinden sonra iptal istegini yeniden kontrol eder.
Bu sure disk isleminin veya iptal tamamlanmasinin ust siniri degildir.
Iptalden sonra bekleyen islem sonuclanana kadar kaynaklar korunur.
Olay olusturulamazsa canli takip devre disi kalir. Genel arama kapsaminda
degisiklik yoktur. Testler ayri klasorler, tekrar kurma ve iptali kapsar.
