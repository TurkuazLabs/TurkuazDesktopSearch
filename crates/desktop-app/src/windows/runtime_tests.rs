// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/windows/runtime_tests.rs
// Amac: Gercek dosya I/O, worker ve native sonuc yayinini dogrular.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.09 sentetik fixture; normal kullanici UAT yerine gecmez.
// Bagimli Oldugu Katman: Windows Presentation | Folder Worker

use super::*;
use std::fs;
use std::sync::atomic::AtomicUsize;

static NEXT: AtomicUsize = AtomicUsize::new(0);
const WAIT_LIMIT: Duration = Duration::from_secs(30);
const POLL: Duration = Duration::from_millis(5);
const LB_GETCOUNT: u32 = 0x018b;

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!(
            "tds-runtime-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        // The asynchronous watcher may still be releasing its directory handle.
        let deadline = Instant::now() + Duration::from_secs(2);
        while self.0.exists() && fs::remove_dir_all(&self.0).is_err() {
            if Instant::now() >= deadline {
                break;
            }
            std::thread::sleep(POLL);
        }
    }
}

struct Hidden(Hwnd);

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: Owned fixture window on the creating thread.
        unsafe { DestroyWindow(self.0) };
    }
}

fn hidden_window(class_name: &str) -> (Hidden, View) {
    // SAFETY: Native test window and controls live on this thread. No visible
    // interactive desktop or real app preferences/cache are needed.
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = wide(class_name);
        assert!(register(instance, &class, window_proc));
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide(text::TITLE).as_ptr(),
            WS_OVERLAPPEDWINDOW,
            0,
            0,
            800,
            600,
            null_mut(),
            null_mut(),
            instance,
            null_mut(),
        );
        assert!(!hwnd.is_null());
        let window = Hidden(hwnd);
        let view = View::new(hwnd, instance, Preferences::default()).unwrap();
        view.layout(780, 600);
        (window, view)
    }
}

fn wait_until(view: &mut View, condition: impl Fn(&View) -> bool) {
    let deadline = Instant::now() + WAIT_LIMIT;
    loop {
        view.tick();
        if condition(view) {
            return;
        }
        assert!(Instant::now() < deadline, "native worker fixture timed out");
        std::thread::sleep(POLL);
    }
}

fn rows(view: &View) -> usize {
    // SAFETY: Live list-box on the test message thread.
    let count = unsafe { SendMessageW(view.results, LB_GETCOUNT, 0, 0) };
    usize::try_from(count).unwrap()
}

fn query(view: &mut View, label: &str, input: &str, expected: usize) {
    let start = Instant::now();
    set_text(view.query, input);
    view.query_changed();
    wait_until(view, |view| view.task.is_none() && view.pending.is_none());
    assert!(view.index.is_some());
    assert_eq!(rows(view), expected, "{label}");
    println!(
        "TDS_RUNTIME_QUERY case={} rows={} elapsed_ms={:.3}",
        label,
        expected,
        start.elapsed().as_secs_f64() * 1000.0
    );
}

fn exercise(class_name: &str, files: usize) {
    let fixture = Fixture::new();
    let root = fixture.0.join("chosen folder");
    fs::create_dir(&root).unwrap();
    let batches = 8;
    for i in 0..batches {
        fs::create_dir(root.join(format!("batch-{i}"))).unwrap();
    }
    for i in 0..files {
        let folder = root.join(format!("batch-{}", i % batches));
        fs::write(folder.join(format!("fixture-{i:05}.txt")), b"fixture").unwrap();
    }
    fs::write(root.join("Çözüm.pdf"), b"fixture").unwrap();

    let (_window, mut view) = hidden_window(class_name);
    assert_eq!(view.cache_mode.selected(), Some(0));
    set_text(view.root, &root.to_string_lossy());

    let start = Instant::now();
    view.start();
    assert!(view.task.is_some());
    wait_until(&mut view, |view| view.task.is_none());
    let indexed = view.index.as_ref().unwrap().stats().indexed;
    assert_eq!(indexed, files + batches + 1);
    assert_eq!(view.cache_status, CacheStatus::Disabled);
    println!(
        "TDS_RUNTIME_SCAN entries={} elapsed_ms={:.3} normal_token={}",
        indexed,
        start.elapsed().as_secs_f64() * 1000.0,
        normal_token()
    );

    query(&mut view, "exact", "fixture-00007.txt", 1);
    query(&mut view, "bounded", "fixture ext:txt", files.min(200));
    view.case_filter.select(1);
    query(&mut view, "turkish", "ÇÖZÜM ext:pdf", 1);
    view.case_filter.select(0);
    query(&mut view, "absent", "absent-not-present", 0);

    // Cancel an in-flight request, then let the subsequent real worker
    // publish only the latest result. No direct synthetic Reply injection.
    set_text(view.query, "fixture");
    view.query_changed();
    view.pending = Some(Instant::now() - DEBOUNCE);
    view.tick();
    assert!(view.task.is_some());
    query(&mut view, "superseding", "Çözüm ext:pdf", 1);

    // Exercise idle identity fallback independent of the live watcher.
    view.watcher = None;
    view.cache_binding = None;
    let old = fixture.0.join("old");
    fs::rename(&root, old).unwrap();
    fs::create_dir(&root).unwrap();
    view.last_source_check = Instant::now() - SOURCE_POLL;
    wait_until(&mut view, |view| {
        view.task.is_none() && view.index.is_none()
    });
    assert!(view.live_gap);
    assert_eq!(rows(&view), 0);
    println!("TDS_RUNTIME_REPLACEMENT=PASS");
}

#[test]
fn native_worker_pipeline_smoke() {
    exercise("TdsRuntimeSmokeFixture", 48);
}

#[test]
#[ignore = "explicit filesystem and native control performance fixture"]
fn benchmark_native_worker_pipeline() {
    exercise("TdsRuntimeBenchmarkFixture", 2048);
}
