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
inventory, hashes and extraction into a path with spaces. It does not launch
the extracted executable. Trust the package only after the same run's
Windows and Linux jobs pass; download requires GitHub authentication.
The receipt records the build and static package checks, not a publisher
signature, exhaustive OS/toolchain SBOM, or clean-device runtime acceptance.

## Manual acceptance (pending)

- Verify ZIP SHA-256, extract to a fresh user-controlled path, and launch as
  a normal user on Windows 10/11 x64. Do not bypass Windows security warnings.
- Type a filename without selecting a folder; observe general scan progress, partial coverage and results across accessible local fixed drives. Select a synthetic local folder using the native picker; verify exact names, Turkish case, filters,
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
