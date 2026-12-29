// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/changes/tests.rs
// Amac: Sentetik bildirim ve klasor uzlastirma regresyonlari.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Gercek kullanici verisi kullanmaz.
// Bagimli Oldugu Katman: Folder Catalogue

use super::*;
use std::sync::atomic::{AtomicUsize, Ordering};

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);
impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "tds-change-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn dirty(names: &[&str]) -> DirtyBatch {
    let mut batch = DirtyBatch::default();
    for name in names {
        batch.insert(name.encode_utf16().collect()).unwrap();
    }
    batch
}

fn record(action: u32, name: &str, more: bool) -> Vec<u8> {
    let bytes: Vec<_> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let len = 12 + bytes.len();
    let stride = (len + 3) & !3;
    let mut output = Vec::new();
    output.extend_from_slice(&(if more { stride as u32 } else { 0 }).to_le_bytes());
    output.extend_from_slice(&action.to_le_bytes());
    output.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    output.extend(bytes);
    if more {
        output.resize(stride, 0);
    }
    output
}

#[test]
fn notification_parser_accepts_rename_and_deduplicates() {
    let mut page = record(4, "old\\Çözüm.txt", true);
    page.extend(record(5, "new\\Çözüm.txt", true));
    page.extend(record(3, "new\\Çözüm.txt", false));
    let batch = decode_notifications(&page).unwrap();
    assert_eq!(batch.paths.len(), 2);
    assert!(batch
        .paths
        .contains(&"old\\Çözüm.txt".encode_utf16().collect::<Vec<_>>()));
}

#[test]
fn malformed_or_lost_notification_requires_refresh() {
    assert!(decode_notifications(&[]).is_err());
    assert!(decode_notifications(&[0; NOTIFY_BYTES + 1]).is_err());
    for bad in ["..\\outside", "C:\\outside", "a:stream", "NUL.txt"] {
        assert!(decode_notifications(&record(1, bad, false)).is_err());
    }
    assert!(decode_notifications(&record(9, "file", false)).is_err());
    let mut truncated = record(1, "name", false);
    truncated.pop();
    assert!(decode_notifications(&truncated).is_err());
    let mut wrong_offset = record(1, "file", false);
    wrong_offset[0] = 4;
    assert!(decode_notifications(&wrong_offset).is_err());
    let mut trailing = record(1, "file", false);
    trailing.extend([0; 4]);
    assert!(decode_notifications(&trailing).is_err());
}

#[test]
fn bounded_queue_merge() {
    let mut batch = DirtyBatch::default();
    for i in 0..MAX_CHANGES {
        batch
            .insert(format!("file-{i}").encode_utf16().collect())
            .unwrap();
    }
    assert!(batch.merge(dirty(&["file-0"])).is_ok());
    assert_eq!(
        batch.merge(dirty(&["one-extra"])),
        Err(ChangeError::RefreshRequired)
    );
}

#[test]
fn reconcile_create_delete_rename_and_move_without_walking_unaffected_tree() {
    let fixture = Fixture::new();
    let root = &fixture.0;
    fs::create_dir(root.join("old")).unwrap();
    fs::create_dir(root.join("untouched")).unwrap();
    fs::write(root.join("old").join("before.txt"), b"fixture").unwrap();
    fs::write(root.join("delete.txt"), b"fixture").unwrap();
    fs::write(root.join("untouched").join("existing.txt"), b"fixture").unwrap();
    let cancel = AtomicBool::new(false);
    let original = FolderIndex::scan(root, &cancel).unwrap();
    fs::rename(root.join("old"), root.join("moved")).unwrap();
    fs::remove_file(root.join("delete.txt")).unwrap();
    fs::write(root.join("created.txt"), b"fixture").unwrap();
    // A change whose notice is not in this batch must not cause a full subtree walk.
    fs::write(root.join("untouched").join("not-notified.txt"), b"fixture").unwrap();
    let updated = original
        .reconcile(
            &dirty(&["old", "moved", "delete.txt", "created.txt"]),
            &cancel,
        )
        .unwrap();
    assert_eq!(
        updated.search("before", &cancel),
        vec![root.join("moved").join("before.txt")]
    );
    assert_eq!(
        updated.search("created", &cancel),
        vec![root.join("created.txt")]
    );
    assert!(updated.search("delete", &cancel).is_empty());
    assert!(updated.search("not-notified", &cancel).is_empty());
    assert_eq!(
        updated.search("existing", &cancel),
        vec![root.join("untouched").join("existing.txt")]
    );
    let updated = updated
        .reconcile(&dirty(&["untouched\\not-notified.txt"]), &cancel)
        .unwrap();
    assert_eq!(
        updated.search("not-notified", &cancel),
        vec![root.join("untouched").join("not-notified.txt")]
    );
}

#[test]
fn removed_parent_and_new_subtree_are_reconciled() {
    let fixture = Fixture::new();
    let root = &fixture.0;
    fs::create_dir_all(root.join("parent").join("child")).unwrap();
    fs::write(
        root.join("parent").join("child").join("gone.txt"),
        b"fixture",
    )
    .unwrap();
    let cancel = AtomicBool::new(false);
    let index = FolderIndex::scan(root, &cancel).unwrap();
    fs::remove_dir_all(root.join("parent")).unwrap();
    fs::create_dir_all(root.join("new").join("child")).unwrap();
    fs::write(
        root.join("new").join("child").join("present.txt"),
        b"fixture",
    )
    .unwrap();
    let update = index
        .reconcile(&dirty(&["parent\\child\\gone.txt", "new"]), &cancel)
        .unwrap();
    assert!(update.search("gone", &cancel).is_empty());
    assert_eq!(
        update.search("present", &cancel),
        vec![root.join("new").join("child").join("present.txt")]
    );
    assert_eq!(update.stats().indexed, 3);
}

#[test]
fn cancelled_or_invalid_root_does_not_publish_partial_index() {
    let fixture = Fixture::new();
    let root = fixture.0.join("selected");
    fs::create_dir(&root).unwrap();
    fs::write(root.join("kept.txt"), b"fixture").unwrap();
    let cancel = AtomicBool::new(false);
    let index = FolderIndex::scan(&root, &cancel).unwrap();
    assert!(matches!(
        index.reconcile(&dirty(&["kept.txt"]), &AtomicBool::new(true)),
        Err(ChangeError::Cancelled)
    ));
    assert_eq!(index.search("kept", &cancel), vec![root.join("kept.txt")]);
    fs::remove_dir_all(&root).unwrap();
    assert!(matches!(
        index.reconcile(&dirty(&["kept.txt"]), &cancel),
        Err(ChangeError::RefreshRequired)
    ));
}

#[cfg(unix)]
#[test]
fn reparse_change_does_not_index_external_tree() {
    let fixture = Fixture::new();
    let outside = Fixture::new();
    fs::write(outside.0.join("external.txt"), b"fixture").unwrap();
    let cancel = AtomicBool::new(false);
    let index = FolderIndex::scan(&fixture.0, &cancel).unwrap();
    std::os::unix::fs::symlink(&outside.0, fixture.0.join("linked")).unwrap();
    let updated = index
        .reconcile(
            &dirty(&["linked", "linked\\missing\\external.txt"]),
            &cancel,
        )
        .unwrap();
    assert!(updated.search("external", &cancel).is_empty());
}

#[test]
fn work_budget_discards_incomplete_update() {
    let fixture = Fixture::new();
    let root = &fixture.0;
    let cancel = AtomicBool::new(false);
    let index = FolderIndex::scan(root, &cancel).unwrap();
    fs::write(root.join("one.txt"), b"fixture").unwrap();
    fs::write(root.join("two.txt"), b"fixture").unwrap();
    assert!(matches!(
        index.reconcile_with_limit(&dirty(&["one.txt", "two.txt"]), &cancel, 1),
        Err(ChangeError::RefreshRequired)
    ));
    assert_eq!(index.stats().indexed, 0);
}
