<!--
Dosya Yolu: REPO_ROOT/README.md
Amac: Proje kimligi ve gelistirme baslangici.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.02 aday bilgisi.
Bagimli Oldugu Katman: Documentation
-->

# Turkuaz Desktop Search

A privacy-first, offline desktop search project targeting Windows 10 and 11.

## Development status

P0.02 adds a separate, read-only NTFS metadata enumeration adapter to the existing portable Rust search prototype. It uses documented Windows APIs to read MFT-derived records in bounded pages from an explicitly selected NTFS drive. The search core remains unchanged; path reconstruction, access filtering, the compact index, incremental USN Journal tracking and a desktop executable are not implemented yet. No automatic disk scans, privilege elevation, service, or telemetry.

See [project context](PROJECT_CONTEXT.md), [architecture](docs/architecture.md) and [roadmap](docs/roadmap.md).

## Developer checks

Install Rust 1.85.1 with rustfmt and Clippy, then run from the source root:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --locked
cargo test --workspace --locked
```

No dependencies beyond the Rust standard library. Windows and Linux CI exercise the portable core and synthetic NTFS record decoder; Windows CI also compiles the native adapter and checks its ABI. Live volume enumeration is opt-in and not part of the default CI. See the [NTFS fixture test protocol](docs/ntfs-enumeration.md).

## License

Project-authored source code and build configurations are licensed under the [Mozilla Public License 2.0 (MPL-2.0)](LICENSE). Modifications to MPL-covered source files distributed to recipients remain under MPL-2.0. Independent modules and third-party material retain their respective terms. Trademark rights are not granted by this license. No production release is available.
