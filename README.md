<!--
Dosya Yolu: REPO_ROOT/README.md
Amac: Proje kimligi ve gelistirme baslangici.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.05 aday bilgisi.
Bagimli Oldugu Katman: Documentation
-->

# Turkuaz Desktop Search

A privacy-first, offline desktop search project targeting Windows 10 and 11.

## Development status

P0.04 extends the compact, immutable in-memory index: full file and parent references, exact UTF-16 names, shared name pools, and a lightweight candidate filter with exact substring verification. The read-only NTFS adapter can build this index from an explicitly selected volume; the original path-based search API remains available for regression and compatibility. The live adapter can query and read an existing USN journal and apply a bounded in-memory name delta without rereading the MFT for each change. Publication requires validated catch-up; ambiguity, a gap, a reset or exhausted delta capacity requires a fresh baseline. P0.05c adds bounded, untrusted NTFS parent-chain candidate resolution from the caught-up raw catalogue; P0.05d adds a GUID-root/by-ID binding probe and non-elevated current-process handle verification. P0.05e adds bounded, current-process result publication: exact matches are streamed, resolved and verified before collecting relative UTF-16 paths. No rejected names, candidate IDs or denial counts are returned. P0.05f gives the NTFS result API and folder backend a common bounded relative UTF-16 path contract; the existing GUI consumes scoped folder batches and rejects obsolete scope/query replies. Actual raw-volume acceptance and authenticated requester authorization before NTFS GUI publication remain pending. See [desktop result integration](docs/desktop-result-integration.md). See [result publication](docs/ntfs-result-publication.md). See [native verification](docs/ntfs-native-verification.md). Durable volume identity/checkpoints and automatic journal polling are also pending. See [NTFS path candidates](docs/ntfs-path-candidates.md).

P0.05 introduces the first Windows desktop executable, using native controls and a separate unprivileged, explicitly selected local-folder catalogue. This is a scoped folder-search candidate, not a whole-volume NTFS GUI. No automatic disk scans, service, elevation request, or telemetry. See [desktop candidate and limitations](docs/desktop-candidate.md).

On Windows, build and start the candidate from the repository root with `cargo run --locked -p turkuaz-desktop-search`. Start as a normal user. Startup prepares the memory-only general catalogue from accessible mounted fixed drive letters within documented budgets. A simple loading view is shown until completion, cancellation or failure; then type a filename directly. To narrow the scope choose **Klasör seç…** or type an absolute folder path and press **Yenile / Tara**. Network folder admission remains explicitly opt-in under **Araçlar**. Appearance is in the native **Görünüm** menu; Açık, Koyu, Turkuaz and Otomatik (local time or Windows preference) are per-user preferences. The application does not install anything.

P0.06a adds a bounded versioned folder snapshot codec. P0.06b adds opt-in Windows current-user DPAPI storage and native directory identity checks, with load-or-build, refresh and remove controls. The default is memory-only; no startup scan or automatic cache read. Cached results may omit new files until refreshed. The candidate still requires normal-user Windows interactive acceptance. See [folder snapshots](docs/folder-snapshots.md). P0.06c starts a read-only selected-folder watcher before the explicit scan and reconciles changed parent listings and new/changed descendant trees. Notification loss invalidates the catalogue and requires an explicit refresh. The saved cache is not automatically updated, and changes while the program is closed can still be missing. See [live folder tracking](docs/folder-live.md).

P0.07 adds advanced filename queries (e.g. `rapor 2026 ext:pdf,xlsx`, `*.pdf`, quoted phrases) and native file/folder and Unicode/Turkish/case-sensitive controls. See [advanced query syntax and limits](docs/advanced-query.md). The old library substring API and snapshot format remain compatible.

P0.08 adds removable/optical folders and optional mapped/UNC network folders. For network paths explicitly select **Ağ erişimine izin ver** before scanning. Windows uses the current user's existing permissions. External-source sessions are memory-only, with manual refresh and best-effort source identity checks. Fixed disks retain the existing watcher/cache policy. See [folder sources](docs/folder-sources.md).

P0.09 hardens ancestor traversal, session identity and cache-directory replacement checks. Windows CI exercises the real selected-folder worker through hidden native controls on generated temporary files and records scan/query timing. Normal-user interactive and physical-device tests remain separate. See [security and runtime acceptance](docs/security-runtime-acceptance.md).

P0.10 adds a commit-bound [Windows x64 portable QA packaging pipeline](docs/windows-qa-package.md). The unsigned QA artifact is available only after a successful exact-candidate workflow, not a production release or installer.

P0.11 makes [general search and the native menu](docs/general-search-menu.md) the default experience. The general catalogue is memory-only and capped, may omit paths, and requires refresh for new files; it is not a raw NTFS whole-volume GUI. The optional selected-folder mode retains its existing live/cache behavior.

See [project context](PROJECT_CONTEXT.md), [architecture](docs/architecture.md) and [roadmap](docs/roadmap.md).

## Developer checks

Install Rust 1.85.1 with rustfmt and Clippy, then run from the source root:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --locked
cargo test --workspace --locked
cargo bench --locked -p turkuaz-search-core --bench compact_index
cargo test --release --locked -p turkuaz-search-core --lib query::tests::benchmark_advanced_query -- --ignored --nocapture
```

No third-party crate dependencies; the desktop executable uses the Windows system APIs. Windows and Linux CI exercise the portable core, synthetic journal parser, delta recovery, page ingestion and path candidate resolution, and the [one-million-entry benchmark](docs/compact-index.md); Windows CI also compiles the native adapter and checks its ABI. Live volume enumeration is opt-in and not part of the default CI. See the [NTFS fixture test protocol](docs/ntfs-enumeration.md).

## License

Project-authored source code and build configurations are licensed under the [Mozilla Public License 2.0 (MPL-2.0)](LICENSE). Modifications to MPL-covered source files distributed to recipients remain under MPL-2.0. Independent modules and third-party material retain their respective terms. Trademark rights are not granted by this license. No production release is available.

### P0.12 - Theme and result navigation candidate

- Neutral light/dark surfaces with blue selection; Turkuaz remains separate.
- Native paint state is independent of view/event borrowing. Native owner-drawn menu, buttons, combo choices and two-column result rows share theme roles.
- Select a row and use **Klasöründe göster**, the File menu, or double-click. The worker rechecks the same authorized search; Explorer selects the result without opening the document. Generic file/folder glyphs do not access file associations.
- Interactive Windows 10/11 appearance, DPI, system-managed title bar/scrollbar/picker and actual Explorer launch still require physical-device QA.

### P0.13/P0.14 - Security and startup candidate

Fixed-only admission precedes directory identity I/O. Startup uses the existing bounded general worker and hides search controls/menu until completion or cancellation/failure. No extra privilege, external scanner, network discovery or persistent general index. Kaspersky adjudication and physical-device QA remain pending; no execution clearance or production release.
