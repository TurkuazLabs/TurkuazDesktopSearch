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

#[test]
fn private_event_rearms_after_each_directory_change() {
    let root = std::env::temp_dir().join(format!("tds-rearm-{}", std::process::id()));
    let other = root.with_extension("other");
    fs::create_dir(&root).unwrap();
    fs::create_dir(&other).unwrap();
    let (mut io, _) = Operation::open(&root).unwrap();
    let (mut quiet, _) = Operation::open(&other).unwrap();
    let event = io.completion.as_raw_handle();
    assert_ne!(event, quiet.completion.as_raw_handle());
    assert!(io.wait_batch().is_err());
    quiet.arm().unwrap();
    for name in ["first", "second", "third"] {
        io.arm().unwrap();
        assert!(io.arm().is_err());
        assert!(io.wait_batch().unwrap().is_none());
        fs::create_dir(root.join(name)).unwrap();
        let deadline = Instant::now() + START_TIMEOUT;
        loop {
            if let Some(batch) = io.wait_batch().unwrap() {
                assert!(!batch.is_empty());
                break;
            }
            assert!(Instant::now() < deadline, "missing directory notification");
        }
        assert!(quiet.wait_batch().unwrap().is_none());
    }
    drop(io);
    drop(quiet);
    fs::remove_dir_all(root).unwrap();
    fs::remove_dir(other).unwrap();
}

#[test]
fn idle_monitor_cancels_and_drains_pending_request() {
    let root = std::env::temp_dir().join(format!("tds-cancel-{}", std::process::id()));
    fs::create_dir(&root).unwrap();
    let cancel = Arc::new(AtomicBool::new(false));
    let stop = Arc::clone(&cancel);
    let path = root.clone();
    let (ready, started) = mpsc::sync_channel(1);
    let (sender, receiver) = mpsc::sync_channel(1);
    let (finished, done) = mpsc::sync_channel(1);
    let worker = std::thread::spawn(move || {
        let result = monitor(path, &stop, ready, sender);
        finished.send(result).unwrap();
    });
    started.recv_timeout(START_TIMEOUT).unwrap();
    cancel.store(true, Ordering::Release);
    done.recv_timeout(START_TIMEOUT).unwrap().unwrap();
    worker.join().unwrap();
    let state = receiver.try_recv();
    assert!(matches!(state, Err(TryRecvError::Disconnected)));
    fs::remove_dir(root).unwrap();
}
