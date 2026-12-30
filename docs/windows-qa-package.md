<!--
Dosya Yolu: REPO_ROOT/docs/windows-qa-package.md
Amac: P0.10 Windows portable test paketi ve kabul sinirlari.
Modul - Markdown
Version: 0.1.0
Aciklama: QA dagitim kontrati.
Bagimli Oldugu Katman: Build / CI / Documentation
-->

# Windows x64 portable QA candidate

The existing Windows CI job checks out the exact PR head (or event commit),
runs the core/build/runtime gates, and builds the native executable in release
profile, with the pinned Rust toolchain, locked offline dependency graph and
explicit x64 MSVC target. The only entry point remains the desktop executable.
The candidate is unsigned and labeled QA-TEST-ONLY, not a release.

After the package step succeeds, the workflow uploads a 14-day QA artifact
with a commit-bound portable ZIP, `qa-receipt.json` and `SHA256SUMS.txt`.
The ZIP contains the EXE, license, Turkish QA instructions, application-crate
CycloneDX inventory, and exact Git source archive under MPL-2.0. The static
gate verifies PE32+ x64 GUI identity, unsigned status, the fixed archive
inventory, hashes and extraction into a path with spaces. The native PE32+ CLR directory must be empty; every source archive blob is checked against the exact Git tree with LF-preserving archive settings. Git SHA-1 here identifies Git blobs; package integrity remains SHA-256. It does not launch
the extracted executable. Trust the package only after the same run's
Windows and Linux jobs pass; download requires GitHub authentication.
The receipt records the build and static package checks, not a publisher
signature, exhaustive OS/toolchain SBOM, or clean-device runtime acceptance.

## P0.12 security incident / QA hold

On 2026-12-29 the maintainer reported Kaspersky heuristic detection
`VHO:Backdoor.MSIL.Convagent.gen` on the download named
`TurkuazDesktopSearch-Windows-x64-QA-fbc0f35e4ff3.zip`.
The original GitHub Actions artifact (run 52564878826, artifact 18163271971)
was retrieved and its server-reported SHA-256, both archive checksums,
receipt file hashes and all 73 source blobs (after CRLF to LF normalization)
were independently checked without execution. The native x64 GUI EXE has no
CLR directory, is unsigned and imports Windows system libraries; this does
not establish a malware-free verdict. The original download's SHA-256 could
not be measured on the user's device; the exact object detected is unknown.
The Actions portable ZIP SHA-256 is
`53458b2cd5fefc0be1c0224cf4ce772ec47798bc691d33bcac2aa518117da6fb`;
the EXE SHA-256 is
`ab22cc84c4f2eb6c090f1574b01af703d5d224d8852796f2f4b643cceb2cca6a`.

The package gate now checks native PE identity and complete Git blob
identity, and explicitly records antivirus validation as NOT_RUN.
No anti-malware evasion, external scanning API, or application behavior
change is intended. The original candidate remains on hold; do not run
or distribute a blocked file, disable protection or add exclusions.
Any new CI artifact is a controlled QA evidence candidate only until
the exact file's antivirus finding is resolved. A clean CI build is
not malware clearance. No publisher signing or production release.

## Manual acceptance (pending)

- Verify ZIP SHA-256, extract to a fresh user-controlled path, and launch as
  a normal user on Windows 10/11 x64. Do not bypass Windows security warnings.
- Observe the startup loading message, cancellation and transition into the search workspace. Cancellation should restore the workspace immediately, while refresh remains disabled until the cancelled worker returns; then type a filename without selecting a folder and check partial coverage and results across accessible local fixed drives. Select a synthetic local folder using the native picker; verify exact names, Turkish case, filters,
  open/navigation actions where available, live create/rename/delete, and
  refresh. Check native menu commands, settings panel and picker cancellation. Check network opt-in and removable drive behavior separately.
- Check light/dark/Turkuaz at 100/125/150% DPI, app canvas, menus and popups, combobox choices, labels, buttons (disabled/focus/selected), row glyphs and selection. Note OS-managed chrome, scrollbars and picker separately. Check closing and reopening; verify optional cache removal.
- Select a synthetic file and folder; use Klasorunde goster and double-click. Explorer should select the item without executing or opening it. Delete/rename a selected item before invoking the action and verify refusal. Actual Explorer launch is not part of automated hidden-window CI.
  Appearance and explicit cache may use per-user application data.
- Record device/OS, exact commit, measured latency and observed failures.
  General mode is bounded and memory-only; raw whole-volume NTFS search is not a GUI capability of this candidate.
- Portable extraction is not installation; there is no registry change or
  setup/uninstall step in this packager. Deleting the extracted folder does
  not automatically remove optional per-user data.

## Installer boundary

TurkuazInstaller is the first-choice installer. Its published source describes
a native unsigned local setup and a distinct verified signed workflow; a
project-selected, exact compatible and verified setup builder/payload contract
and isolated install/upgrade/uninstall acceptance are still required. No
installer executable, alternate installer engine, signing keys or production
release is authorized by this change. The installer gate remains pending.
