// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/snapshot.rs
// Amac: Native kayit bloklarini kompakt indeks olusturucusuna aktarir.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Hata veya iptal halinde kismi indeks yayinlanmaz.
// Bagimli Oldugu Katman: Search Core

use crate::Batch;
use std::io;
use turkuaz_search_core::{IndexLimits, VolumeIndex, VolumeIndexBuilder};

// @dev-id TDS-NTFS-004
// @purpose Consume metadata pages into a single volume-session index.
// @reason Do not publish incomplete results on I/O, capacity or cancellation errors.
// @contract The source must begin at cursor zero and return None only at EOF.
pub(crate) fn build_index(
    mut next_batch: impl FnMut() -> io::Result<Option<Batch>>,
    limits: IndexLimits,
    mut cancelled: impl FnMut() -> bool,
) -> io::Result<VolumeIndex> {
    let mut builder = VolumeIndexBuilder::new(limits);
    loop {
        if cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "index cancelled",
            ));
        }
        let page = next_batch()?;
        if cancelled() {
            return Err(io::Error::new(
                io::ErrorKind::Interrupted,
                "index cancelled",
            ));
        }
        let Some(page) = page else {
            return Ok(builder.finish());
        };
        for record in page.records {
            builder
                .push(
                    record.file.0,
                    record.parent.0,
                    record.attributes,
                    &record.name,
                )
                .map_err(io::Error::other)?;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{FileReference, Record};

    fn limits(max_records: u32) -> IndexLimits {
        IndexLimits {
            max_records,
            max_name_units: 100,
            max_folded_bytes: 100,
        }
    }

    fn page() -> Batch {
        Batch {
            next_cursor: 20,
            records: vec![Record {
                file: FileReference(0x007f_0000_0000_0020),
                parent: FileReference(0x001c_0000_0000_0005),
                usn: 123,
                attributes: 0x10,
                name: vec![0x00c7, 0xd800],
            }],
        }
    }

    #[test]
    fn publishes_complete_index_at_eof() {
        let mut pages = [Some(page()), None].into_iter();
        let index = build_index(|| Ok(pages.next().unwrap()), limits(1), || false).unwrap();
        assert_eq!(index.len(), 1);
        let entry = index.get(0).unwrap();
        assert_eq!(entry.name, [0x00c7, 0xd800]);
        assert_eq!(entry.file, 0x007f_0000_0000_0020);
        assert_eq!(entry.parent, 0x001c_0000_0000_0005);
        assert_eq!(entry.attributes, 0x10);
        assert_eq!(index.search("ç�", 1).len(), 1);
    }

    #[test]
    fn discards_partial_index_on_source_error() {
        let mut calls = 0;
        let result = build_index(
            || {
                calls += 1;
                if calls == 1 {
                    Ok(Some(page()))
                } else {
                    Err(io::Error::new(
                        io::ErrorKind::InvalidData,
                        "synthetic error",
                    ))
                }
            },
            limits(10),
            || false,
        );
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::InvalidData));
    }

    #[test]
    fn rejects_over_limit_without_publishing_partial_index() {
        let mut pages = [Some(page()), Some(page()), None].into_iter();
        let result = build_index(|| Ok(pages.next().unwrap()), limits(1), || false);
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::Other));
    }

    #[test]
    fn cancellation_prevents_publication_even_after_eof() {
        let mut pages = [Some(page()), None].into_iter();
        let mut checks = 0;
        let result = build_index(
            || Ok(pages.next().unwrap()),
            limits(1),
            || {
                checks += 1;
                checks == 4
            },
        );
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::Interrupted));
    }

    #[test]
    fn cancellation_before_read_never_calls_source() {
        let result = build_index(|| panic!("must not read"), limits(1), || true);
        assert!(matches!(result, Err(error) if error.kind() == io::ErrorKind::Interrupted));
    }
}
