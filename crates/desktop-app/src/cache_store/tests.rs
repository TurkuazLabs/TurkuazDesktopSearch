// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/cache_store/tests.rs
// Amac: Gercek Windows DPAPI ve sentetik cache dosyasi yasam dongusunu sinar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: Gercek kullanici cache dizinine yazmaz; gecici fixture kullanir.
// Bagimli Oldugu Katman: Windows Cache Store

use super::*;

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "tds-cache-fixture-{}-{}",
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

#[test]
fn native_root_identity_rejects_replaced_folder() {
    let fixture = Fixture::new();
    let root = fixture.0.join("selected");
    fs::create_dir(&root).unwrap();
    let initial = root_binding(&root).unwrap();
    assert_eq!(root_binding(&root).unwrap(), initial);
    fs::rename(&root, fixture.0.join("old")).unwrap();
    fs::create_dir(&root).unwrap();
    assert_ne!(root_binding(&root).unwrap(), initial);
}

#[test]
fn user_dpapi_roundtrip_and_invalid_ciphertext() {
    let input = b"synthetic folder snapshot fixture".to_vec();
    let encrypted = protect(input.clone()).unwrap();
    assert_ne!(encrypted.0, input);
    assert_eq!(unprotect(encrypted).unwrap(), input);
    assert!(unprotect(Encrypted(vec![0; 128])).is_err());
    assert!(protect(Vec::new()).is_err());
}

#[test]
fn encrypted_disk_roundtrip_replacement_cancellation_and_removal() {
    let fixture = Fixture::new();
    let storage = Fixture::new();
    let store = Store::at(storage.0.clone()).unwrap();
    let cancel = AtomicBool::new(false);
    let first = fixture.0.join("Çözüm.txt");
    fs::write(&first, b"fixture").unwrap();
    let binding = root_binding(&fixture.0).unwrap();
    assert!(store.read(&cancel).unwrap().is_none());
    let scanned = FolderIndex::scan(&fixture.0, &cancel).unwrap();
    let plain = scanned.encode_snapshot(binding, &cancel).unwrap();
    let encrypted = protect(plain.clone()).unwrap();
    store.write(&encrypted, &cancel).unwrap();
    let raw = fs::read(storage.0.join(CACHE_FILE)).unwrap();
    assert_ne!(raw, plain);
    let restored = FolderIndex::restore_snapshot(
        &fixture.0,
        binding,
        &unprotect(store.read(&cancel).unwrap().unwrap()).unwrap(),
        &cancel,
    )
    .unwrap();
    assert!(restored.is_cached());
    assert_eq!(restored.search("çözüm", &cancel), vec![first]);
    fs::write(fixture.0.join("new.txt"), b"fixture").unwrap();
    let updated = FolderIndex::scan(&fixture.0, &cancel).unwrap();
    let new_cipher = protect(updated.encode_snapshot(binding, &cancel).unwrap()).unwrap();
    cancel.store(true, Ordering::Relaxed);
    assert_eq!(
        store.write(&new_cipher, &cancel),
        Err(CacheError::Cancelled)
    );
    assert_eq!(fs::read(storage.0.join(CACHE_FILE)).unwrap(), raw);
    cancel.store(false, Ordering::Relaxed);
    store.write(&new_cipher, &cancel).unwrap();
    let new_plain = unprotect(store.read(&cancel).unwrap().unwrap()).unwrap();
    let restored = FolderIndex::restore_snapshot(&fixture.0, binding, &new_plain, &cancel).unwrap();
    assert_eq!(
        restored.search("new", &cancel),
        vec![fixture.0.join("new.txt")]
    );
    let request = SearchRequest::new(
        "new ext:txt",
        turkuaz_desktop_search::EntryFilter::Files,
        turkuaz_desktop_search::CaseMode::Unicode,
    );
    let batch = search(&restored, Some(binding), &request, &cancel).unwrap();
    assert_eq!(
        batch.display_for_request(&fixture.0, &request),
        Some(vec![fixture.0.join("new.txt")])
    );
    assert!(matches!(
        search(&restored, None, &request, &cancel),
        Err(SearchError::Unavailable)
    ));
    let incorrect = SnapshotBinding {
        volume_serial: binding.volume_serial,
        file_id: [0; 16],
    };
    assert!(matches!(
        search(&restored, Some(incorrect), &request, &cancel),
        Err(SearchError::Unavailable)
    ));
    assert_eq!(fs::read_dir(&storage.0).unwrap().count(), 1);
    store.remove(&cancel).unwrap();
    store.remove(&cancel).unwrap();
    assert!(store.read(&cancel).unwrap().is_none());
}

#[test]
fn refuses_nonregular_cache_target_and_does_not_delete_it() {
    let fixture = Fixture::new();
    let store = Store::at(fixture.0.clone()).unwrap();
    let target = fixture.0.join(CACHE_FILE);
    fs::create_dir(&target).unwrap();
    let cancel = AtomicBool::new(false);
    assert!(store.read(&cancel).is_err());
    assert!(store
        .write(&protect(b"fixture".to_vec()).unwrap(), &cancel)
        .is_err());
    assert!(store.remove(&cancel).is_err());
    assert!(target.is_dir());
}

#[test]
fn known_folder_probe_and_opt_in_modes() {
    // Only resolve the real known folder; do not create application data there.
    let path = local_app_data().unwrap();
    assert!(path.is_absolute());
    for selection in [None, Some(0), Some(99)] {
        assert_eq!(CacheMode::from_selection(selection), CacheMode::Transient);
    }
    assert_eq!(CacheMode::from_selection(Some(1)), CacheMode::LoadOrBuild);
    assert_eq!(CacheMode::from_selection(Some(2)), CacheMode::Refresh);
}

#[test]
fn cache_store_refuses_directory_replacement_before_io() {
    let fixture = Fixture::new();
    let selected = fixture.0.join("cache");
    fs::create_dir(&selected).unwrap();
    let store = Store::at(selected.clone()).unwrap();
    let cancel = AtomicBool::new(false);
    let ciphertext = protect(b"fixture".to_vec()).unwrap();
    store.write(&ciphertext, &cancel).unwrap();
    fs::rename(&selected, fixture.0.join("old")).unwrap();
    fs::create_dir(&selected).unwrap();
    let sentinel = selected.join(CACHE_FILE);
    fs::write(&sentinel, b"replacement").unwrap();
    assert!(store.read(&cancel).is_err());
    assert!(store.write(&ciphertext, &cancel).is_err());
    assert!(store.remove(&cancel).is_err());
    assert_eq!(fs::read(&sentinel).unwrap(), b"replacement");
    assert_eq!(fs::read_dir(&selected).unwrap().count(), 1);
}
