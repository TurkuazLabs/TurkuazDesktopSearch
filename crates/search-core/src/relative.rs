// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/search-core/src/relative.rs
// Amac: Windows goreli sonuc yollarinin ortak tasima kontratini saglar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05f salt bicim ve kaynak siniri; yetki veya dosya erisimi yok.
// Bagimli Oldugu Katman: Standard Library

pub const MAX_COMPONENT_UNITS: usize = 255;
pub const MAX_RELATIVE_DEPTH: usize = 256;
pub const MAX_RELATIVE_UNITS: usize = 32760;
pub const MAX_RESULT_ROWS: usize = 1000;
pub const MAX_RESULT_UNITS: usize = 1024 * 1024;
pub const PATH_SEPARATOR: u16 = b'\\' as u16;

fn ascii_eq(units: &[u16], ascii: &[u8]) -> bool {
    units.len() == ascii.len()
        && units.iter().zip(ascii).all(|(&unit, &byte)| {
            u8::try_from(unit).is_ok_and(|unit| unit.eq_ignore_ascii_case(&byte))
        })
}

fn reserved_device(name: &[u16]) -> bool {
    // Device aliases remain special when followed by an extension. Conservatively
    // reject whitespace before the extension and legacy console/clock aliases.
    let mut stem = name
        .split(|unit| *unit == u16::from(b'.'))
        .next()
        .unwrap_or_default();
    while stem.last() == Some(&u16::from(b' ')) {
        stem = &stem[..stem.len() - 1];
    }
    let fixed: &[&[u8]] = &[
        b"CON", b"PRN", b"AUX", b"NUL", b"CONIN$", b"CONOUT$", b"CLOCK$",
    ];
    fixed.iter().any(|alias| ascii_eq(stem, alias))
        || (stem.len() == 4
            && (ascii_eq(&stem[..3], b"COM") || ascii_eq(&stem[..3], b"LPT"))
            && matches!(stem[3], 0x30..=0x39 | 0x00b9 | 0x00b2 | 0x00b3))
}

/// Conservative Windows component syntax used by both result producers.
pub fn valid_windows_component(name: &[u16]) -> bool {
    if name.is_empty()
        || name.len() > MAX_COMPONENT_UNITS
        || matches!(name.last().copied(), Some(0x20 | 0x2e))
        || name.iter().any(|&unit| {
            matches!(
                unit,
                0..=31 | 0x7f..=0x9f | 0x22 | 0x2a | 0x2f | 0x3a | 0x3c | 0x3e | 0x3f | 0x5c | 0x7c
            )
        })
        || std::char::decode_utf16(name.iter().copied()).any(|unit| unit.is_err())
    {
        return false;
    }
    !reserved_device(name)
}

/// A structurally valid Windows relative path, not authorization.
/// No drive, namespace, root separator, stream, alias or traversal is accepted.
pub fn valid_relative_path(path: &[u16]) -> bool {
    !path.is_empty()
        && path.len() <= MAX_RELATIVE_UNITS
        && path.split(|unit| *unit == PATH_SEPARATOR).count() <= MAX_RELATIVE_DEPTH
        && path
            .split(|unit| *unit == PATH_SEPARATOR)
            .all(valid_windows_component)
}

/// Name-free structural or resource failure, with no rejected path attached.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RelativePathError {
    InvalidPath,
    Limit,
    Allocation,
}

/// Shared bounded result shape. A producer MUST independently authorize every
/// row before collecting or disclosing it. This type only validates structure;
/// it does not convey volume identity, proof of access or a durable permission.
/// Keep it inside an authenticated, request-bound context. No raw metadata,
/// denial counts, query, completion flag or root identifier are embedded.
#[derive(Default)]
pub struct RelativePaths {
    paths: Vec<Vec<u16>>,
    units: usize,
}

impl RelativePaths {
    pub fn paths(&self) -> &[Vec<u16>] {
        &self.paths
    }

    pub fn total_units(&self) -> usize {
        self.units
    }

    // @dev-id TDS-RESULT-001
    // @purpose Retain only complete, structurally valid, bounded relative rows.
    // @reason Both result producers and future consumers use one path contract.
    // @contract No I/O or authorization; rejection leaves the batch unchanged.
    pub fn try_push(&mut self, path: Vec<u16>) -> Result<(), RelativePathError> {
        if !valid_relative_path(&path) {
            return Err(RelativePathError::InvalidPath);
        }
        let units = self
            .units
            .checked_add(path.len())
            .filter(|units| *units <= MAX_RESULT_UNITS)
            .ok_or(RelativePathError::Limit)?;
        if self.paths.len() >= MAX_RESULT_ROWS {
            return Err(RelativePathError::Limit);
        }
        self.paths
            .try_reserve(1)
            .map_err(|_| RelativePathError::Allocation)?;
        self.paths.push(path);
        self.units = units;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(path: &str) -> Vec<u16> {
        path.encode_utf16().collect()
    }

    #[test]
    fn relative_paths_reject_absolute_alias_stream_and_traversal() {
        for path in [
            "",
            ".",
            "..",
            "C:sample",
            "C:\\sample",
            "\\server\\share",
            "\\sample",
            "dir\\..\\sample",
            "dir\\\\sample",
            "dir\\",
            "a/b",
            "a:stream",
            "CON.txt",
            "dir\\COM¹.txt",
            "NUL",
            "folder.\\sample",
            "file ",
            "a\0b",
            "a\nb",
        ] {
            assert!(!valid_relative_path(&wide(path)));
        }
        assert!(!valid_relative_path(&[0xd800]));
        assert!(!valid_relative_path(&vec![65; MAX_COMPONENT_UNITS + 1]));
        assert!(!valid_relative_path(&wide(
            &["a"; MAX_RELATIVE_DEPTH + 1].join("\\")
        )));
        assert!(valid_relative_path(&wide("örnek\\ÇÖZÜM 📁.txt")));
    }

    #[test]
    fn invalid_row_does_not_mutate_and_unicode_is_exact() {
        let mut results = RelativePaths::default();
        let first = wide("örnek\\ÇÖZÜM 📁.txt");
        results.try_push(first.clone()).unwrap();
        assert_eq!(
            results.try_push(wide("a\\..\\b")),
            Err(RelativePathError::InvalidPath)
        );
        assert_eq!(results.paths(), std::slice::from_ref(&first));
        assert_eq!(results.total_units(), first.len());
    }

    #[test]
    fn global_row_and_total_unit_bounds_are_independent() {
        let mut rows = RelativePaths::default();
        for _ in 0..MAX_RESULT_ROWS {
            rows.try_push(wide("a")).unwrap();
        }
        assert_eq!(rows.try_push(wide("b")), Err(RelativePathError::Limit));
        assert_eq!(rows.paths().len(), MAX_RESULT_ROWS);
        let mut bytes = RelativePaths::default();
        let long = wide(&vec!["a".repeat(255); 100].join("\\"));
        while bytes.total_units() + long.len() <= MAX_RESULT_UNITS {
            bytes.try_push(long.clone()).unwrap();
        }
        let total = bytes.total_units();
        assert_eq!(bytes.try_push(long), Err(RelativePathError::Limit));
        assert_eq!(bytes.total_units(), total);
        assert!(bytes.paths().len() < MAX_RESULT_ROWS);
    }
}
