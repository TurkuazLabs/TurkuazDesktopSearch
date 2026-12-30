<!--
Dosya Yolu: REPO_ROOT/docs/roadmap.md
Amac: Gelistirme asamalarini izler.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.05 hedef listesi.
Bagimli Oldugu Katman: Documentation
-->

# Roadmap

| Stage | Scope | State |
| --- | --- | --- |
| P0.01 | Portable Rust baseline, tests, architecture | Candidate; Windows/Linux CI passed on P0.01 |
| P0.02 | Native NTFS enumeration and file identity | Draft candidate; live fixture test pending |
| P0.03 | Compact index and reproducible search benchmarks | Candidate; Windows/Linux synthetic CI passed |
| P0.04 | USN Journal tracking, restart recovery and rebuild | Draft candidate; in-memory catch-up, rebuild on discontinuity; native acceptance pending |
| P0.05 | Original desktop UI and privilege boundary | Draft candidate: scoped native UI and current-user folder adapter; three palettes/automatic preferences and raw parent-chain candidate and native root/current-process verification and bounded current-process result publication and shared relative result consumer in the existing native folder GUI implemented; raw-volume/broker authorization, theme render/DPI and interaction acceptance pending |
| P0.06 | Persistent snapshots and fast startup | P0.06a bounded codec; P0.06b opt-in encrypted Windows storage, native root binding and refresh/removal controls implemented; P0.06c scoped live notification and bounded affected-directory reconciliation candidate; offline freshness, native normal-user runtime and performance acceptance pending |
| P0.07 | Filters, Unicode and Turkish search behavior | Candidate: compiled AND/quoted terms, wildcard, extension OR, current file/folder and Unicode/Turkish/sensitive filters in existing window; request binding, budget status and synthetic filename benchmark; interactive and raw NTFS integration acceptance pending |
| P0.08 | Optional non-NTFS and network folders | Candidate: scoped removable/optical and explicitly permitted mapped/UNC network folders, memory-only external sessions with identity checks; physical FAT/exFAT/SMB acceptance pending |
| P0.09 | Security, Windows runtime and performance acceptance | Candidate: root-first metadata checks, all-session native identity, bound cache directory, native worker/list smoke and filesystem timing fixture, locked dependency isolation gate; normal-user physical-device and distribution acceptance pending |
| P0.10 | Installer/portable test packaging | Portable QA packager and CI artifact contract implemented; exact CI, normal-user device acceptance and TurkuazInstaller validation pending |
| P0.11 | Default general search, optional folder selector and native menus | Candidate: memory-only mounted fixed-drive catalogue, bounded coverage, native folder picker and menu-based settings; exact CI and physical-device acceptance pending |

| P0.12 | Neutral themes, native render and Explorer reveal | Candidate: render state independent of mutable view; themed menus, filters, typed result rows and explicit verified reveal; physical-device theme/DPI/Explorer acceptance pending |

| P0.13 | Security audit and source admission | Candidate: fixed-only source classification before identity I/O; existing privilege, source identity, scope and dependency gates retained; exact Kaspersky result unresolved, no execution clearance |
| P0.14 | Startup loading and automatic general index | Candidate: same bounded worker and single native window, hidden workspace/menu, indeterminate status, cancellation/failure recovery, no automatic network or persistent index; physical-device QA pending |
| P0.15 | Girdi adi ve acilan dosya kontrolu | Aday, cihaz kabul testi ve Kaspersky sonucu bekliyor |
| P0.16 | Sonuc erisimi kokten baslar, Windows dizin izni tutamacla dogrulanir | Aday, cihaz kabul testi bekliyor |
| P0.17 | Genel aramada ortak sonuc siniri | Aday, yerel antivirus uyarisi acik |
| P0.18 | Windows klasor bildirimi icin izleyiciye ozel olay | Aday, normal kullanici kabul testi bekliyor |

Content search and optional local semantic search are later modules, not required dependencies of file-name search. No release is authorized by this document.
