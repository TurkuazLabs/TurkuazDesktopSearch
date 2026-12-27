<!--
Dosya Yolu: REPO_ROOT/README.md
Amac: Proje kimligi ve gelistirme baslangici.
Modul - Markdown
Version: 0.1.0
Aciklama: P0.01 aday bilgisi.
Bagimli Oldugu Katman: Documentation
-->

# Turkuaz Desktop Search

A privacy-first, offline desktop search project targeting Windows 10 and 11.

## Development status

P0.01 is an early Rust library prototype. It searches file names in an in-memory index populated by the caller. It does not scan disks, use NTFS MFT or USN Journal, start a service, send telemetry, or provide a desktop executable yet.

See [project context](PROJECT_CONTEXT.md), [architecture](docs/architecture.md) and [roadmap](docs/roadmap.md).

## Developer checks

Install Rust 1.85.1 with rustfmt and Clippy, then run from the source root:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo build --workspace --locked
cargo test --workspace --locked
```

No dependencies beyond the Rust standard library. Windows and Linux CI are configured for the portable core; Windows disk indexing requires separate native testing.

## License

Project-authored source code and build configurations are licensed under the [Mozilla Public License 2.0 (MPL-2.0)](LICENSE). Modifications to MPL-covered source files distributed to recipients remain under MPL-2.0. Independent modules and third-party material retain their respective terms. Trademark rights are not granted by this license. No production release is available.
