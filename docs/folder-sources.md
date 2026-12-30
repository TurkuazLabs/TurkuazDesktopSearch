<!--
Dosya Yolu: REPO_ROOT/docs/folder-sources.md
Amac: P0.08 konum politikasini ve kabul testlerini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: Harici ve istege bagli ag klasorleri.
Bagimli Oldugu Katman: Documentation
-->

# Selected folder sources (P0.08)

The native desktop app retains one explicit selected-folder scope. It does not enumerate disks, discover network hosts or request administration. The default selection denies ordinary UNC roots and remote drive letters. Choose the network permission explicitly before scanning a trusted mapped drive or ordinary UNC share. Windows may use the signed-in user's existing network authentication; no credentials are collected or stored by the app.

| Windows-reported source | Policy |
| --- | --- |
| Fixed drive (NTFS or other filesystem) | Existing normal-user bounded folder scanner; session identity required; full native ID required for encrypted cache and live watcher |
| Removable or optical | Memory only, explicit scan/refresh; directory identity required |
| Network (mapped or ordinary UNC) | Explicit opt-in, memory only, explicit scan/refresh; directory identity required |
| Unknown, invalid, RAM disk, device/verbatim paths, special IPC shares | Rejected |

A USB drive can report itself as fixed; the policy uses the operating system drive classification, not the physical bus. See [GetDriveTypeW](https://learn.microsoft.com/windows/win32/api/fileapi/nf-fileapi-getdrivetypew). Nonfixed scans never call the cache store or watcher even if the user selected a saved-cache mode. Unavailable full native identity falls back to nonzero legacy volume/file identity for the current session only. If neither is available, the scope is rejected. This may limit certain removable or SMB filesystems or share roots. No snapshot format change. The library's default scan still denies UNC, and its snapshot codec denies UNC scopes.

P0.09 verifies source type and identity for all admitted roots around scan/search. When no watcher is available, including fixed drives, the worker checks at idle (nominal two seconds). Full native ID or legacy identity is mandatory for every desktop session; identity-less roots fail closed. Any failed check clears the catalogue and displayed rows and requires explicit scan. A slow idle check invalidates the catalogue after eight seconds from launch; it cannot force the OS to cancel an in-flight call. The interface remains responsive, but another scan must wait for the cooperative worker to finish. No automatic reconnect, write, indexing outside the selected root, or new file-content search. Changes to files can be missed until manual refresh. No atomic path/ACL protection or guaranteed unique cross-server identity; OS-reported identity is best effort. A changed path or media can race a check. Existing reparse, canonical scope, depth, entry, candidate and result budgets remain.

## Acceptance protocol

Default CI tests lexical policy without contacting a server; direct synthetic temporary-directory identity replacement and cancellation, and native control admission/reset. Do not mount a real drive or access a real share in default CI.

On a normal-user Windows 10/11 target with disposable fixtures, verify:
- Fixed NTFS regression (native cache/watch). FAT32/exFAT local and removable media, optical if available.
- Search created names with Unicode/Turkish, nested paths and extension filters.
- Removal, same-letter replacement and unavailable identity; old rows must clear after failed checks. Check idle and query cases.
- Existing authorized mapped drive and UNC share, denied permission by default, opt-in search, disconnected share and remap. Confirm no cache read/write or watcher in nonfixed sessions.
- Denied subdirectory, junction/reparse path, permission changes and OS timeouts; no additional authentication/elevation.
- Compare actual scan-to-search latency versus fixed local and record exact hardware, file count, OS and identity/failure behavior.

Physical fixtures and target-device acceptance are separate from synthetic CI.
