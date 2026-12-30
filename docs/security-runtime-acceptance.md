<!--
Dosya Yolu: REPO_ROOT/docs/security-runtime-acceptance.md
Amac: P0.09 guvenlik ve runtime kabul kapilarini kaydeder.
Modul - Markdown
Version: 0.1.0
Aciklama: Sentetik CI ve gercek Windows UAT kaniti ayridir.
Bagimli Oldugu Katman: Documentation
-->

# Security and Windows runtime acceptance (P0.09)

Security owner: project maintainer. File names, paths and cached indexes are sensitive personal metadata. The canonical executable remains the normal-user selected-folder UI: no service, raw-volume desktop engine, telemetry, file-content indexing, network discovery or elevation. Encrypted storage is opt-in, only on a verified fixed source in the current user's application data. The raw NTFS crate is an independent internal prototype, not part of the desktop executable.

| Finding / control | Risk | Candidate mitigation / evidence |
| --- | --- | --- |
| TDS-SEC-001 | A leaf-first metadata probe can touch an already redirected ancestor before rejecting it. Medium, same-user path/remote I/O. | Check ordinary ancestors root-first, stop before inspecting the redirected descendant. Scan and reconcile preserve canonical scope and reparse rejection; portable negative fixture checks rejected ancestor before a missing leaf. |
| TDS-SEC-002 | A fixed drive with unavailable live watcher could retain a same-name replacement catalogue. Medium, stale result integrity. | Require full or legacy native directory identity on all desktop sessions; verify around scan/search and during idle checks when watcher is absent. Native temporary root replacement/cancel and real hidden-window worker fixture. |
| TDS-SEC-003 | Same-name cache directory replacement could redirect an in-progress stored-cache operation. Medium, same-user data integrity. | Bind Store to the actual full directory ID; verify before read/write/remove and temporary cleanup. Replacement sentinel test verifies no access/update/remove through old Store. Exclusive temp write and cancellation preserved. |
| TDS-SEC-004 | Unexpected crate/plugin dependency or raw NTFS desktop linkage. Medium, least privilege and supply chain. | Locked offline Cargo metadata gate, exact 3-crate workspace and MPL manifest metadata; desktop graph contains only the dependency-free portable core. Existing checkout pin and read-only token retained. |

Path and identity rechecks are best effort, not atomic no-reparse/ACL enforcement or defense against arbitrary same-account interference. Concurrent rename/reparse/ACL changes can still race operations. Directory or legacy identity can be unsupported on some devices; the application refuses such scopes instead of silently continuing. A slow OS call can delay cancellation and source verification; no automatic retry or reconnect. The cache protocol still has a crash window and no claim of directory-handle-relative atomic replacement. No persistent cache or watcher for sources reported as nonfixed. The physical bus of a drive is not inferred.

## Automated gate

Run existing locked Rust 1.85.1 format, Clippy, build, workspace tests and core benchmarks on Windows and Linux. The CI metadata step verifies the offline package graph and manifest license declarations; it is not a full license or secret scanner. Third-party Cargo vulnerability scanning is not applicable to the current zero-external-crate graph; OS/toolchain patching and upstream GitHub Action provenance are separate. Full repository/commit-history secret scanner, independent security audit, release SBOM, signature/provenance and runner isolation assessment are not covered by these tests. Package-related evidence belongs to P0.10; do not mark it PASS until verified.

Windows default smoke creates 48 generated files and a Unicode PDF in a unique temporary directory. It uses the existing View/start, real worker, source validation, search, query supersession and native result list path, then drops the watcher and checks that same-name root replacement clears the index. It does not change app preferences, connect to shares, read real user directories, open raw volumes, or save the real application cache.

The existing workflow also runs the larger fixture in release profile:

```powershell
cargo +1.85.1 test --release --locked -p turkuaz-desktop-search --bin turkuaz-desktop-search windows::runtime_tests::benchmark_native_worker_pipeline -- --ignored --exact --nocapture
```

The fixture creates 2,048 TXT files, one PDF and eight subdirectories (2,057 indexed entries). TDS_RUNTIME_SCAN measures scan start through worker completion and index acceptance; TDS_RUNTIME_QUERY measures the edit through actual list publication, including the 100 ms debounce and test polling. The debounce was reduced from 200 ms after the initial P0.09 fixture showed the fixed input delay dominated short queries; single-worker cancellation and stale-result rejection remain mandatory. Cases include one exact match, capped 200 matches, Turkish/extension filter, missing name and superseding query. Counts are correctness assertions. Durations are observations, not portable SLA thresholds. A bounded 30 s fixture wait detects hangs; it is not a production OS I/O timeout. The generated fixture is smaller than a real installation. Hosted runner measurements are not user hardware guarantees, and elevated test runners do not prove the application's production normal-token entry gate.

## Manual target gate (not replaced by CI)

Use a fresh, normal-user Windows 10/11 test account and disposable folders/media. Start the existing desktop executable; do not run it elevated. Record exact executable SHA, build/run, OS version, CPU/RAM, filesystem and approximate synthetic entry count, timings, observed errors and pass/fail/not-run; never attach actual user paths, names or credentials.

- Confirm standard user launch, elevated refusal, title/version, light/dark/turquoise/automatic appearance, high contrast, keyboard navigation and DPI scaling (100/150/200%).
- Scan a temporary folder and check exact, Unicode/Turkish, extension, wildcard and missing results; cancel and change selected root during scan/search. Confirm visible results clear and old replies cannot reappear.
- Test denied subdirectory with a distinct local account/ACL, junction and ancestor replacement (including non-existent descendants), permission revocation and same-name root replacement while watcher/idle fallback are active. Confirm no unintended redirected network access and no unauthorized output. Race testing remains separate; use no live user data.
- Verify memory-only default; opt-in DPAPI cache write, restart restore, cache refresh, removal, damaged cache and access failure. Check separate account cannot decrypt another account's snapshot, using disposable test identities. Offline changes require rescan.
- Verify create/delete/rename/move live notifications, overflow/rescan, removable FAT32/exFAT, optical if available, authorized mapped/UNC, disconnect/remap and cancellation. See [folder sources](folder-sources.md).
- Compare cold scan, warm restore, edit-to-result latency including permission checks, responsiveness and memory on progressively larger generated fixtures. Report exact environment; do not conflate synthetic compact-core latency with real desktop latency.
- Raw-volume NTFS fixture, non-elevated whole-volume requester authorization, completeness and broker security remain separate blocked work, not features of the current desktop package.

Do not label the candidate production-ready from CI alone. Test packaging may proceed as explicitly marked QA-only; merge, tag and release require maintainer approval.

## P0.13 security finding and startup scope review

TDS-SEC-013 (medium, maintainer): general drive enumeration could be followed by a remap to a nonfixed local drive before SourceSession::open, which formerly performed directory identity I/O before checking the Fixed class. General-only open now rejects nonfixed types before identity I/O, with no network opt-in. Source identity is still checked before/after worker operations; path-based checks cannot guarantee atomic remap/reparse/ACL safety. Tests exercise denied network before filesystem identity, pre-cancellation, and existing drive admission / replacement coverage. Old native and portable boundaries are retained: current normal token, no raw-volume dependency, no file-content reads in indexing, no default cache write, no elevation/service/telemetry. No binary mutation or packaging change is intended to evade detections. Kaspersky incident remains open, exact detected device hash unknown, no execution/distribution clearance. See docs/windows-qa-package.md.

## P0.15 - Dosya erisim sinirlari

- TDS-SEC-015 (orta): Windows aygit adlari ve gecersiz bilesenler daha once sonuc asamasinda elenebiliyordu. Secili klasor, genel tarama ve canli degisiklik isleme artik girdiyi alt yol erisiminden once dogrular. Genel tarama atlanan girdilerde kapsam eksigini bildirir. Unix sentetik testinde gecersiz klasorun altina inilmez.
- TDS-SEC-016 (orta): Son dosya kontrol ve acma arasinda baglantiya donusebilir. Windows okuma yetkisi kontrolu son baglantiyi izlemeden acilan nesnenin turunu denetler. Normal dosya ve ayni dosyaya baglanti ayri sinanir. Ust klasor degisimi ve daha sonraki Explorer islemleri icin atomiklik garantisi yoktur.
- Bu bulgular Kaspersky tespitinin nedenini kanitlamaz. Cihazdaki dosyanin SHA-256 degeri bilinmiyor. Calistirma ve dagitim onayi yok.

## P0.16 - Sonuc yetkisi

TDS-SEC-017 / TDS-SEC-018: Sonuc gosteriminde Windows dizinleri icin listeleme ve nitelik okuma izni ayni tutamacla denetlenir. Baglanti reddedilir. Kokten itibaren ilk erisim hatasinda durulur. Dosya okuma izni kontrolu korunur, icerik okunmaz. Gercek tarama yine dizinleri listeler. Bu islem atomik degildir. Ust dizinin es zamanli degistirilmesi, gercek kullanici ACL testleri ve Kaspersky olayi acik kalir.

## P0.17 - QA kaydi

2026-12-30: P0.16 (649ee0114d49, run 52681667311) icin Kaspersky
indirmeyi engelledi. Bildirilen ad VHO:Trojan-Spy.Win32.Convagent.gen.
Olay kaydi istemci dosya ozeti icermiyor. Tespit nedeni belirlenmedi.
Ortak sonuc siniri gereksiz dosya erisimini azaltir. Bu degisiklik
antivirus dogrulamasi degildir. Calistirma ve dagitim onayi yok.
