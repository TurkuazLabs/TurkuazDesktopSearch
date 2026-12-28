<!--
Dosya Yolu: REPO_ROOT/docs/ntfs-native-verification.md
Amac: Gercek Windows disk kok ve handle bazli dogrulama sinirini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.05d salt-okunur native yetki adayi, tehdit ve test siniri.
Bagimli Oldugu Katman: Documentation
-->

# P0.05d native root and current-process access verification

## Scope

The raw NTFS library gains an explicit `LiveNtfsIndex::bind_root` operation.
It obtains the selected drive's OS volume GUID root, opens the root and
queries its full NTFS 64-bit reference plus 64-bit volume serial. It reopens
that file ID using `OpenFileById` with the original volume handle as hint,
then compares identity, directory/reparse state and normalized GUID root.
Drive remapping or unavailable/ambiguous identity rejects the binding.
The binding is in-memory, scoped to the existing session; it is not a
durable remount identity. No file scan, journal creation or write is added.
The by-ID probe is identity-only (directory metadata access); it must
never be used as an access grant.

`resolve_bound_candidate` uses only that checked root, subject to the raw
catalogue caught-up and parent-chain rules. Missing root record or unsupported
native behavior fails closed. Existing raw API remains an internal catalogue
contract. The desktop executable still does not link raw NTFS metadata.

## Access verification

`verify_current_user_candidate` only accepts the current process with a
non-elevated, low/medium-integrity token and no thread impersonation.
Unknown token checks fail closed. This deliberately refuses the ordinary
elevated raw-volume enumeration scenario rather than confusing administrator
access with the desktop user's access. It is not a requester-token broker.
No token privileges are enabled, no access token is supplied by a caller,
no impersonation is used by the production verifier.

- Reopen the bound GUID root with directory list/traverse/read-attributes
  rights; compare the actual root, volume, reference and GUID again.
- Open each validated single component relative to its live parent handle
  using `NtOpenFile`, with no backup intent or write/delete rights, no
  reparse following and no delete sharing. Directories require list and
  traverse; files require read-data and read-attributes rights. No contents
  are read. Cross-check current type, reparse attributes, full reference,
  volume serial and file link count (exactly one for non-directory files).
- Hold and recheck the handle chain during the bounded operation; any
  denied/open/metadata/identity/limit/cancellation failure rejects it.
  Cancellation is cooperative between synchronous native calls.
- Return only success/failure, not the denied paths or contents. Error
  codes are internal and must not cross a requester privilege boundary.
  Access can still be revoked after a handle is opened or verification
  ends. The method is not a lasting grant, a complete race-free publication
  protocol, or a proof that the verified name remains current.

## Threat boundary

Security owner: project maintainer. Data class: sensitive local names and
identities. Same-volume reopening addresses drive-letter substitution;
handle-relative single-component opens reduce lexical escape and parent
replacement; full-reference and link checks reject stale/ambiguous objects.
Existing hard-link completeness, unobserved native metadata changes, actual
remount behavior, subsequent ACL changes, case-sensitive alias semantics and
publication under another user are still unverified. NTFS serial and GUID
are not a cryptographic volume identity.

No privileged service, IPC, impersonation of another user, or GUI access
to the raw catalogue is introduced. P0.05e adds a bounded current-process result collector; it is not a cross-user publication boundary. See [result publication](ntfs-result-publication.md). A future requester publication boundary must
authenticate the requester, run the required checks in the verified
requester's security context without privilege bypass, enforce cancellation
and bounded candidate traversal, authorize before counting or disclosure,
and not leak rejected records. Do not pass raw metadata to a normal-user
process merely to perform authorization there.

## Verification and fixture isolation

- Portable identity policy tests: full sequence and 64-bit volume serial,
  reparse/type/link rejection, name-free failure vocabulary.
- Windows native tests: actual GUID-root probe with an ordinary temporary
  file as the documented volume hint; synthetic temporary directory/file
  handle walk, stale identity, cancellation, hard links, replaced parent,
  actual temporary-file DACL read denial and restoration, thread
  self-impersonation rejection, layout/ABI, reparse fixture when OS permits.
  The self-impersonation test only uses its own process identity and reverts.
  The DACL test modifies only its disposable synthetic file, then removes
  the temporary deny ACE. No personal paths, raw volume scans or journal
  changes in default CI.
- Reparse permission unavailable is reported explicitly, not a real reparse
  PASS. Hosted runner token context differs from an interactive standard-user
  desktop. Native walk tests exercise the I/O layer even on elevated CI;
  this does not prove the public current-user end-to-end access gate.
- The existing ignored journal fixture now also checks binding using the
  original raw-volume handle and raw candidate path on an explicitly selected
  disposable NTFS volume with a marker and active USN journal. Do not run
  against a system or personal volume. Actual raw-volume binding, root record
  behavior, real non-elevated end-to-end, ACL revocation/races, volume removal
  and authorized GUI publication remain separate acceptance gates.

## Microsoft API references

- [GetVolumeNameForVolumeMountPointW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getvolumenameforvolumemountpointw)
- [OpenFileById](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-openfilebyid)
- [GetFinalPathNameByHandleW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getfinalpathnamebyhandlew)
- [BY_HANDLE_FILE_INFORMATION](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/ns-fileapi-by_handle_file_information)
- [FILE_ID_INFO](https://learn.microsoft.com/en-us/windows/win32/api/winbase/ns-winbase-file_id_info)
- [NtOpenFile](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/wdm/nf-wdm-ntopenfile)
- [OBJECT_ATTRIBUTES](https://learn.microsoft.com/en-us/windows/win32/api/ntdef/ns-ntdef-_object_attributes)
