// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/ntfs-indexer/src/windows/access/tests.rs
// Amac: Gecici Windows fixture'lariyla native erisim ve kimligi sinar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05d gercek Win32/NT I/O, kullanici dosyasi veya ham disk taramasi yok.
// Bagimli Oldugu Katman: NTFS Native Access

use super::*;
use crate::live::LiveEntryRef;
use crate::path::{resolve, PathLimits};
use std::fs::{self, File, OpenOptions};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Command;
use std::sync::atomic::AtomicUsize;

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
    root: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let root = std::env::temp_dir().join(format!(
            "tds-native-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&root).unwrap();
        fs::create_dir(root.join("nested")).unwrap();
        fs::write(root.join("nested").join("fixture.txt"), b"synthetic").unwrap();
        Self { root }
    }

    fn directory(&self) -> PathBuf {
        self.root.join("nested")
    }

    fn leaf(&self) -> PathBuf {
        self.directory().join("fixture.txt")
    }

    fn root_handle(&self) -> OwnedHandle {
        fixture_directory(&self.root)
    }

    fn rows(&self) -> [Identity; 3] {
        [
            identity(&self.root_handle()).unwrap(),
            identity(&fixture_directory(&self.directory())).unwrap(),
            identity(&OwnedHandle::from(File::open(self.leaf()).unwrap())).unwrap(),
        ]
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn fixture_directory(path: &Path) -> OwnedHandle {
    // ONLY synthetic fixture acquisition; production access never uses
    // Win32 backup semantics to establish read/list authorization.
    let file = OpenOptions::new()
        .access_mode(READ_ATTRIBUTES | READ_DATA_OR_LIST | TRAVERSE | SYNCHRONIZE)
        .share_mode(SHARE_ALL)
        .custom_flags(BACKUP_SEMANTICS | OPEN_REPARSE_POINT)
        .open(path)
        .unwrap();
    file.into()
}

struct SyntheticCandidate {
    rows: [Identity; 3],
    names: [Vec<u16>; 3],
}

impl SyntheticCandidate {
    fn new(rows: [Identity; 3]) -> Self {
        Self {
            rows,
            names: [
                vec![46],
                "nested".encode_utf16().collect(),
                "fixture.txt".encode_utf16().collect(),
            ],
        }
    }

    fn candidate(&self) -> CandidatePath<'_> {
        resolve(
            self.rows[0].file,
            self.rows[2].file,
            PathLimits::default(),
            |file| {
                let index = self.rows.iter().position(|row| row.file == file)?;
                let row = self.rows[index];
                Some(LiveEntryRef {
                    file: row.file.0,
                    parent: self.rows[index.saturating_sub(1)].file.0,
                    attributes: row.attributes,
                    name: &self.names[index],
                })
            },
        )
        .unwrap()
    }
}

#[test]
fn native_access_abi_and_guid_grammar() {
    assert_eq!(size_of::<ByHandleInfo>(), 52);
    assert_eq!(size_of::<FileIdInfo>(), 24);
    assert_eq!(size_of::<FileIdDescriptor>(), 24);
    assert_eq!(
        size_of::<UnicodeString>(),
        if cfg!(target_pointer_width = "64") {
            16
        } else {
            8
        }
    );
    assert_eq!(
        size_of::<ObjectAttributes>(),
        if cfg!(target_pointer_width = "64") {
            48
        } else {
            24
        }
    );
    assert_eq!(size_of::<IoStatusBlock>(), 2 * size_of::<usize>());
    let guid = r"\\?\Volume{01234567-89AB-CDEF-0123-456789ABCDEF}\";
    let units = guid.encode_utf16().collect::<Vec<_>>();
    assert_eq!(
        normalize_guid_root(&units).unwrap(),
        guid.to_ascii_lowercase().encode_utf16().collect::<Vec<_>>()
    );
    assert_eq!(
        normalize_guid_root(&units[..48]).unwrap(),
        normalize_guid_root(&units).unwrap()
    );
    for invalid in [
        "C:\\",
        r"\\?\GLOBALROOT",
        r"\\server\share",
        r"\\?\Volume{01234567-89AB-CDEF-0123-456789ABCDEG}\",
        r"\\?\Volume{01234567-89AB-CDEF-0123-456789ABCDEF}\sub",
    ] {
        assert_eq!(
            normalize_guid_root(&invalid.encode_utf16().collect::<Vec<_>>()),
            Err(VerificationError::InvalidVolumeRoot)
        );
    }
}

#[test]
fn native_same_volume_root_probe_with_ordinary_file_hint() {
    let fixture = Fixture::new();
    let canonical = fs::canonicalize(&fixture.root).unwrap();
    let Some(Component::Prefix(prefix)) = canonical.components().next() else {
        panic!("fixture drive prefix")
    };
    let letter = match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => letter,
        _ => panic!("fixture is not a local drive"),
    };
    let hint: OwnedHandle = File::open(fixture.leaf()).unwrap().into();
    let binding = bind_root(DriveLetter::new(char::from(letter)).unwrap(), &hint).unwrap();
    assert_ne!(binding.reference().0, 0);
    assert_eq!(
        binding.identity.volume_serial,
        identity(&hint).unwrap().volume_serial
    );
    // An ordinary file handle tests the documented volume-hint operation.
    // No raw system-volume handle or USN enumeration is opened by this test.
}

#[test]
fn native_walk_accepts_current_handles_and_rejects_stale_reference_and_cancel() {
    let fixture = Fixture::new();
    let rows = fixture.rows();
    let synthetic = SyntheticCandidate::new(rows);
    let candidate = synthetic.candidate();
    assert_eq!(
        walk(
            fixture.root_handle(),
            rows[0],
            &candidate,
            &AtomicBool::new(false)
        ),
        Ok(())
    );
    assert_eq!(
        walk(
            fixture.root_handle(),
            rows[0],
            &candidate,
            &AtomicBool::new(true)
        ),
        Err(VerificationError::Cancelled)
    );
    let mut stale = rows;
    stale[2].file.0 ^= 1 << 48;
    let synthetic = SyntheticCandidate::new(stale);
    assert_eq!(
        walk(
            fixture.root_handle(),
            rows[0],
            &synthetic.candidate(),
            &AtomicBool::new(false)
        ),
        Err(VerificationError::IdentityMismatch)
    );
}

#[test]
fn native_walk_rejects_hard_links_and_replaced_directory() {
    let fixture = Fixture::new();
    let rows = fixture.rows();
    let synthetic = SyntheticCandidate::new(rows);
    let candidate = synthetic.candidate();
    let alias = fixture.root.join("alias.txt");
    fs::hard_link(fixture.leaf(), &alias).unwrap();
    assert_eq!(
        walk(
            fixture.root_handle(),
            rows[0],
            &candidate,
            &AtomicBool::new(false)
        ),
        Err(VerificationError::AmbiguousHardLink)
    );
    fs::remove_file(alias).unwrap();
    let moved = fixture.root.join("moved");
    fs::rename(fixture.directory(), &moved).unwrap();
    fs::create_dir(fixture.directory()).unwrap();
    fs::write(fixture.leaf(), b"replacement").unwrap();
    assert_eq!(
        walk(
            fixture.root_handle(),
            rows[0],
            &candidate,
            &AtomicBool::new(false)
        ),
        Err(VerificationError::IdentityMismatch)
    );
}

fn fixture_acl(path: &Path, operation: &str, value: &str) -> bool {
    let Some(root) = std::env::var_os("SystemRoot") else {
        return false;
    };
    Command::new(PathBuf::from(root).join("System32").join("icacls.exe"))
        .arg(path)
        .args([operation, value, "/Q"])
        .output()
        .is_ok_and(|output| output.status.success())
}

#[test]
fn native_walk_denies_actual_file_read_dacl() {
    let fixture = Fixture::new();
    let rows = fixture.rows();
    let synthetic = SyntheticCandidate::new(rows);
    let path = fixture.leaf();
    // Everyone deny READ_DATA on the synthetic fixture file only; restore
    // before asserting. No user file or system ACL is modified.
    assert!(fixture_acl(&path, "/deny", "*S-1-1-0:(RD)"));
    let result = walk(
        fixture.root_handle(),
        rows[0],
        &synthetic.candidate(),
        &AtomicBool::new(false),
    );
    let restored = fixture_acl(&path, "/remove:d", "*S-1-1-0");
    assert!(restored);
    assert_eq!(result, Err(VerificationError::AccessDenied));
    assert!(File::open(path).is_ok());
}

#[test]
fn native_walk_does_not_follow_directory_symlink() {
    let fixture = Fixture::new();
    let rows = fixture.rows();
    let synthetic = SyntheticCandidate::new(rows);
    let moved = fixture.root.join("moved");
    fs::rename(fixture.directory(), &moved).unwrap();
    match std::os::windows::fs::symlink_dir(&moved, fixture.directory()) {
        Ok(()) => {
            let result = walk(
                fixture.root_handle(),
                rows[0],
                &synthetic.candidate(),
                &AtomicBool::new(false),
            );
            fs::remove_dir(fixture.directory()).unwrap();
            assert!(result.is_err());
            println!("NATIVE_REPARSE_RESULT=PASS");
        }
        Err(error) if error.raw_os_error() == Some(1314) => {
            println!("NATIVE_REPARSE_RESULT=NOT_RUN_PRIVILEGE_UNAVAILABLE");
        }
        Err(_) => panic!("synthetic symlink creation failed"),
    }
}

#[link(name = "advapi32")]
extern "system" {
    fn ImpersonateSelf(level: u32) -> i32;
    fn RevertToSelf() -> i32;
}

#[test]
fn native_token_gate_rejects_thread_impersonation() {
    // SAFETY: Impersonation of this thread's own process identity only;
    // no other user, elevation or privileges are acquired. Revert first.
    let before = normal_user();
    println!("NATIVE_NORMAL_TOKEN={before}");
    assert_ne!(unsafe { ImpersonateSelf(2) }, 0);
    let refused = !normal_user();
    let reverted = unsafe { RevertToSelf() } != 0;
    assert!(reverted);
    assert!(refused);
}
