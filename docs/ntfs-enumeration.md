<!--
Dosya Yolu: REPO_ROOT/docs/ntfs-enumeration.md
Amac: P0.02 native NTFS adaptor kontrati ve test sinirlarini tanimlar.
Modul - Markdown
Version: 0.1.0
Aciklama: Guvenli veri okuma, sayfalama, risk ve dogrulama.
Bagimli Oldugu Katman: Documentation
-->

# NTFS enumeration (P0.02)

## Contract

- No automatic scan: the caller selects one ASCII drive letter. Local fixed/removable volumes only; the root filesystem name must be NTFS.
- The Windows adapter uses `CreateFileW` with read-only access, shared read/write (not exclusive), and `OPEN_EXISTING`. It only requests `FSCTL_ENUM_USN_DATA` with `MFT_ENUM_DATA_V0`; it neither enables privileges nor performs raw sector reads or writes.
- Enumeration starts at cursor zero, with the full nonnegative USN range, and uses a reusable 256 KiB output buffer. It reads one page at a time, validates the next cursor and each V2.0 record, and preserves full file/parent references and raw UTF-16 code units. Unsupported versions are errors, never silently dropped. Any error terminates the session; discard an incomplete result. Only `ERROR_HANDLE_EOF` ends enumeration normally.
- References are scoped to the opened volume session, not globally stable identifiers. Drive-letter remounts, hard links, junctions, missing parents, and concurrent changes require later work. Volume root preflight is not a race-free identity check. No consistent snapshot, permission decision or path resolution is claimed.
- Callers can stop between pages by dropping the reader; the synchronous kernel request is not interruptible by this API. No persistent state or logs. No user-facing results until the authorization design is implemented.

## Threat / acceptance record

Owner: project maintainer. Data: sensitive local filenames and metadata. Boundary: explicitly selected volume, OS permissions, driver response, safe parser. Main risks: malformed variable-length records, partial scans presented as complete, sensitive metadata exposed across user boundaries, drive reassignment. Parser/ABI tests cover the first two structurally; runtime and ACL acceptance are unresolved. No new dependency, service, network, installer or release.

## Verification

The default workspace CI must run format, Clippy, build and tests on Windows and Linux. Tests use synthetic byte buffers; Windows also checks V0 input ABI. Ordinary CI does not open a real disk.

Optional Windows runtime acceptance for a maintainer-created disposable NTFS VHD or test volume containing only synthetic files:

1. Independently confirm the selected drive is disposable, not the system or a personal data volume. Ensure the volume already supports USN enumeration. Do not enable or modify journals on real data disks for this test.
2. Create three synthetic fixture entries on that disposable drive: a root file `tds-ntfs-fixture.marker`, directory `tds-ntfs-fixture-dir` and its child `tds-ntfs-fixture-child.txt`. Use unique names.
3. From the repository root, set environment variable `TDS_TEST_NTFS_DRIVE` to exactly the selected drive letter (no colon) and run `cargo +1.85.1 test --locked -p turkuaz-ntfs-indexer --test ntfs_volume -- --ignored` with authorized access. The tests refuse a missing fixture, read to EOF, check the child/parent references and check that EOF remains terminal. A second test exercises the compact-index ingestion and child/parent name search on the isolated volume. A third test exercises tracked-index bootstrap and catch-up on a quiet fixture with an active existing USN journal. None of these tests outputs names from the volume or writes to it.
4. Record exact commit, Windows edition/build, volume type, result and elapsed time. Repeat on Windows 10 and 11 before claiming both. Separately verify permission denial, unsupported filesystem, removal and interrupted enumeration in a controlled test environment.

Status at implementation: native runtime NOT RUN. Real disk performance and security acceptance remain pending. The source adapter is not a runnable desktop program.

## API references

- [FSCTL_ENUM_USN_DATA](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ni-winioctl-fsctl_enum_usn_data)
- [MFT_ENUM_DATA_V0](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-mft_enum_data_v0)
- [USN_RECORD_V2](https://learn.microsoft.com/en-us/windows/win32/api/winioctl/ns-winioctl-usn_record_v2)
- [CreateFileW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-createfilew)
- [DeviceIoControl](https://learn.microsoft.com/en-us/windows/win32/api/ioapiset/nf-ioapiset-deviceiocontrol)
- [GetDriveTypeW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getdrivetypew)
- [GetVolumeInformationW](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-getvolumeinformationw)
