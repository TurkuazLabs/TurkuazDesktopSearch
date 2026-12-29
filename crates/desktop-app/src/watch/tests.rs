// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/watch/tests.rs
// Amac: Gercek Windows bildirim mekanizmasini sentetik klasorde sinar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Uygulama cache dizinine veya kullanici dosyalarina yazmaz.
// Bagimli Oldugu Katman: Windows Watcher

use super::*;
use std::fs;

#[test]
fn windows_watcher_delivers_creation_and_rename_to_existing_catalogue() {
    let root = std::env::temp_dir().join(format!("tds-watch-fixture-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let cancel = AtomicBool::new(false);
    // Hosted runners can be elevated. Direct synthetic fixture tests do not
    // exercise production token admission, which remains a separate gate.
    let watch = Watcher::start(&root, &cancel).unwrap();
    let original = FolderIndex::scan(&root, &cancel).unwrap();
    fs::write(root.join("created.txt"), b"fixture").unwrap();
    fs::rename(root.join("created.txt"), root.join("renamed.txt")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut index = original;
    loop {
        let mut dirty = DirtyBatch::default();
        watch.drain(&mut dirty).unwrap();
        if !dirty.is_empty() {
            index = reconcile(&index, watch.binding(), &dirty, &cancel).unwrap();
            if index.search("renamed", &cancel) == vec![root.join("renamed.txt")] {
                assert!(index.search("created", &cancel).is_empty());
                break;
            }
        }
        assert!(
            Instant::now() < deadline,
            "synthetic notification not delivered"
        );
        std::thread::sleep(POLL);
    }
    fs::remove_file(root.join("renamed.txt")).unwrap();
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let mut dirty = DirtyBatch::default();
        watch.drain(&mut dirty).unwrap();
        if !dirty.is_empty() {
            index = reconcile(&index, watch.binding(), &dirty, &cancel).unwrap();
            if index.stats().indexed == 0 {
                break;
            }
        }
        assert!(Instant::now() < deadline, "synthetic removal not delivered");
        std::thread::sleep(POLL);
    }
    drop(watch);
    fs::remove_dir_all(root).unwrap();
}
