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
    assert_eq!(view.cache_mode, 0);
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

#[test]
fn general_default_query_uses_multiple_roots_and_scope_menu() {
    let fixture = Fixture::new();
    let one = fixture.0.join("first root");
    let two = fixture.0.join("second root");
    fs::create_dir(&one).unwrap();
    fs::create_dir(&two).unwrap();
    fs::write(one.join("rapor.txt"), b"fixture").unwrap();
    fs::write(two.join("rapor.pdf"), b"fixture").unwrap();

    let (_window, mut view) = hidden_window("TdsGeneralSmokeFixture");
    view.general_fixture_roots = Some(vec![one.clone(), two.clone()]);
    assert!(view.general_mode());
    assert!(view.general.is_none());
    assert!(view.task.is_none());
    set_text(view.query, "rapor");
    view.query_changed();
    wait_until(&mut view, |v| {
        v.general.is_some() && v.task.is_none() && v.pending.is_none()
    });
    assert_eq!(rows(&view), 2);
    assert_eq!(view.general.as_ref().unwrap().indexed(), 2);

    set_text(view.query, "rapor ext:pdf");
    view.query_changed();
    wait_until(&mut view, |v| v.task.is_none() && v.pending.is_none());
    assert_eq!(rows(&view), 1);

    // Settings are reachable through the native menu without modifying the
    // process-wide test preferences or discarding the current query/results.
    view.command(menu::THEME_BASE + 2);
    assert!(view.menu.theme_checked(menu::THEME_BASE + 2));
    assert_eq!(get_text(view.query), "rapor ext:pdf");
    assert_eq!(rows(&view), 1);

    // Switch to a selected folder through the same root-change/start path
    // used by the native folder chooser. Old general results disappear.
    set_text(view.root, &one.to_string_lossy());
    view.root_changed();
    assert!(view.general.is_none());
    assert_eq!(rows(&view), 0);
    view.start();
    wait_until(&mut view, |v| {
        v.index.is_some() && v.task.is_none() && v.pending.is_none()
    });
    assert_eq!(rows(&view), 0);
    view.command(menu::GENERAL);
    wait_until(&mut view, |v| {
        v.general.is_some() && v.task.is_none() && v.pending.is_none()
    });
    assert!(view.general_mode());
    assert_eq!(rows(&view), 1);

    // Deleted files are rechecked before display; no raw index disclosure.
    fs::remove_file(two.join("rapor.pdf")).unwrap();
    view.query_changed();
    wait_until(&mut view, |v| v.task.is_none() && v.pending.is_none());
    assert_eq!(rows(&view), 0);

    // A mounted-scope identity change invalidates the whole general session.
    let old = fixture.0.join("old");
    fs::rename(&two, old).unwrap();
    fs::create_dir(&two).unwrap();
    view.last_source_check = Instant::now() - SOURCE_POLL;
    wait_until(&mut view, |v| v.general.is_none() && v.task.is_none());
    assert!(view.live_gap);
    assert_eq!(rows(&view), 0);
    println!("TDS_GENERAL_MENU=PASS injected_fixed_roots=2");
}

#[test]
fn dark_canvas_reentrant_paint_and_result_reveal() {
    let fixture = Fixture::new();
    let path = fixture.0.join("seçili.txt");
    fs::write(&path, b"fixture").unwrap();
    let (window, mut view) = hidden_window("TdsDarkRenderFixture");
    VIEW.with(|slot| {
        slot.replace(Some(view));
        let mut borrowed = slot.borrow_mut();
        let current = borrowed.as_mut().unwrap();
        assert_eq!(
            nt::apply_theme(
                current.hwnd,
                Some(turkuaz_desktop_search::theme::Theme::Dark)
            ),
            Some(turkuaz_desktop_search::theme::Theme::Dark)
        );
        nt::assert_dark_pixel(|dc| {
            // SAFETY: Real hidden window and valid memory bitmap DC.
            unsafe { window_proc(window.0, nt::WM_ERASEBKGND, dc as usize, 0) }
        });
    });
    view = VIEW.with(|slot| slot.replace(None).unwrap());

    set_text(view.root, &fixture.0.to_string_lossy());
    view.start();
    wait_until(&mut view, |v| v.task.is_none());
    query(&mut view, "reveal", "seçili", 1);
    assert_eq!(view.published[0].path, path);
    assert_eq!(view.published[0].kind, EntryKind::File);
    assert_eq!(unsafe { IsWindowEnabled(view.reveal_button) }, 0);
    // SAFETY: Select the real published row. Programmatic selection does
    // not emit LBN_SELCHANGE; explicitly exercise the native command route.
    unsafe { SendMessageW(view.results, 0x0186, 0, 0) };
    view.command(RESULTS | (LBN_SELCHANGE << 16));
    assert_eq!(unsafe { IsWindowEnabled(view.reveal_button) }, 1);
    view.command(REVEAL);
    wait_until(&mut view, |v| v.task.is_none());
    assert_eq!(get_text(view.status), text::REVEAL_OK);
    // A deleted result cannot be passed to Explorer even if its old row
    // is still on screen. Disable watcher to exercise the action recheck.
    view.watcher = None;
    fs::remove_file(path).unwrap();
    view.command(REVEAL);
    wait_until(&mut view, |v| v.task.is_none());
    assert_eq!(get_text(view.status), text::REVEAL_FAILED);
    println!("TDS_RENDER_REVEAL=PASS shell_launch=NOT_RUN");
}

#[test]
fn startup_index_prepares_before_workspace_and_reuses_catalogue() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("startup-fixture.txt"), b"fixture").unwrap();
    let (_window, mut view) = hidden_window("TdsStartupReadyFixture");
    view.general_fixture_roots = Some(vec![fixture.0.clone()]);
    view.begin_startup();
    assert!(view.startup.active());
    assert!(view
        .task
        .as_ref()
        .is_some_and(|t| t.kind == TaskKind::GeneralScan));
    assert_eq!(unsafe { IsWindowEnabled(view.query) }, 0);
    // A posted command cannot switch scope during startup.
    view.command(menu::NETWORK);
    view.command(menu::BROWSE);
    assert!(!view.allow_network);
    assert!(view.general_mode());
    wait_until(&mut view, |v| !v.startup.active());
    assert_eq!(view.general.as_ref().unwrap().indexed(), 1);
    assert_eq!(rows(&view), 0);
    assert_eq!(unsafe { IsWindowEnabled(view.query) }, 1);
    view.menu.assert_layout();
    let prepared = view.general.clone().unwrap();
    set_text(view.query, "startup-fixture");
    view.query_changed();
    wait_until(&mut view, |v| v.task.is_none() && v.pending.is_none());
    assert_eq!(rows(&view), 1);
    assert!(Arc::ptr_eq(&prepared, view.general.as_ref().unwrap()));
    println!("TDS_STARTUP_READY=PASS");
}

#[test]
fn startup_cancel_and_unavailable_restore_workspace_without_results() {
    let fixture = Fixture::new();
    fs::write(fixture.0.join("cancel-fixture.txt"), b"fixture").unwrap();
    let (_window, mut view) = hidden_window("TdsStartupCancelFixture");
    view.general_fixture_roots = Some(vec![fixture.0.clone()]);
    view.begin_startup();
    assert!(view.startup.active());
    let cancelled_task = view.task.as_ref().unwrap().cancel.clone();
    view.command(STOP);
    // No worker completion is consumed by the command itself. Cancellation
    // restores the workspace even if a filesystem call has not returned.
    assert!(!view.startup.active());
    assert!(cancelled_task.load(Ordering::Relaxed));
    assert_eq!(get_text(view.status), text::CANCELLING);
    assert_eq!(unsafe { IsWindowEnabled(view.start) }, 0);
    assert_eq!(unsafe { IsWindowEnabled(view.query) }, 1);
    view.menu.assert_layout();
    view.command(START);
    view.begin_startup();
    assert!(Arc::ptr_eq(
        &cancelled_task,
        &view.task.as_ref().unwrap().cancel
    ));
    wait_until(&mut view, |v| v.task.is_none());
    assert!(view.general.is_none());
    assert_eq!(rows(&view), 0);
    assert_eq!(get_text(view.status), text::CANCELLED);
    assert_eq!(unsafe { IsWindowEnabled(view.query) }, 1);
    view.menu.assert_layout();

    view.general_fixture_roots = Some(Vec::new());
    view.begin_startup();
    wait_until(&mut view, |v| !v.startup.active());
    assert!(view.general.is_none());
    assert_eq!(rows(&view), 0);
    assert_eq!(get_text(view.status), text::GENERAL_UNAVAILABLE);
    assert_eq!(unsafe { IsWindowEnabled(view.query) }, 1);
    view.menu.assert_layout();
    println!("TDS_STARTUP_FAILURE=PASS");
}

#[test]
fn general_query_shares_row_limit_across_roots() {
    let fixture = Fixture::new();
    let roots = ["first", "second", "third"].map(|name| fixture.0.join(name));
    for root in &roots {
        fs::create_dir(root).unwrap();
        fs::write(root.join("report.txt"), b"fixture").unwrap();
    }
    let cancel = AtomicBool::new(false);
    let progress = AtomicUsize::new(0);
    let index = GeneralIndex::scan_roots(roots.to_vec(), false, &cancel, &progress).unwrap();
    let full = SearchRequest::new("report", EntryFilter::Files, CaseMode::Unicode);
    let capacity = turkuaz_desktop_search::RESULT_LIMIT;
    let request = full.remaining_rows(capacity - 2).unwrap();
    let batch = index.search(&request, &cancel).unwrap();
    let (rows, limited) = batch.display_for(&request).unwrap();
    assert!(limited);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].path, roots[0].join("report.txt"));
    assert_eq!(rows[1].path, roots[1].join("report.txt"));
    let all = index.search(&full, &cancel).unwrap();
    assert_eq!(all.display_for(&full).unwrap().0.len(), 3);
}
