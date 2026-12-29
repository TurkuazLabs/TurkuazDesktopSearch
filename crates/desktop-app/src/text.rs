// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/text.rs
// Amac: Arayuz metinlerini tek kaynaktan saglar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05 masaustu adayi.
// Bagimli Oldugu Katman: Presentation

pub const TITLE: &str = concat!("Turkuaz Desktop Search ", env!("CARGO_PKG_VERSION"));
pub const ROOT: &str = "Konum (boş: tüm yerel sabit diskler)";
pub const SEARCH: &str = "&Dosya adı ara (ör. rapor 2026 ext:pdf veya *.xlsx)";
pub const START: &str = "&Yenile / Tara";
pub const BROWSE: &str = "Klasör seç…";
pub const GENERAL: &str = "Genel arama";
pub const STOP: &str = "İ&ptal";
pub const INITIAL: &str =
    "Dosya adı yazın veya genel indeksi yeniden hazırlamak için Yenile kullanın.";
pub const LOADING_FRAMES: [&str; 3] = [
    "Arama hazırlanıyor.",
    "Arama hazırlanıyor..",
    "Arama hazırlanıyor…",
];
pub const FOLDER_INITIAL: &str = "Seçili klasörü taramak için Tara düğmesine basın.";
pub const SCANNING: &str = "Klasör taranıyor…";
pub const CANCELLING: &str = "İptal ediliyor…";
pub const CANCELLED: &str = "İptal edildi. Aramayı veya taramayı yeniden başlatabilirsiniz.";
pub const INVALID: &str = "TDS-01: Geçerli ve desteklenen bir klasör yolu girin.";
pub const UNREADABLE: &str = "TDS-02: Klasör okunamadı. Yol ve erişim izinlerini kontrol edin.";
pub const LIMIT: &str = "TDS-03: Tarama sınırı aşıldı. Daha küçük bir klasör seçin.";
pub const WORKER_ERROR: &str = "TDS-04: İşlem tamamlanamadı. Yeniden deneyin.";
pub const ELEVATED: &str =
    "TDS-05: Uygulamayı yönetici olarak değil, normal kullanıcı olarak açın.";
pub const WINDOW_ERROR: &str = "TDS-06: Pencere oluşturulamadı.";
pub const SEARCHING: &str = "Aranıyor…";
pub const EMPTY_QUERY: &str = "Dosya adı yazarak arayın.";
pub const NO_RESULT: &str = "Bu aramada gösterilebilir eşleşme bulunamadı.";
pub const QUERY_INVALID: &str = "TDS-09: Arama metni veya filtre geçersiz. Örnek: rapor ext:pdf";
pub const SEARCH_UNAVAILABLE: &str = "TDS-10: Klasör artık doğrulanamıyor. Yeniden tarayın.";
pub const RESULTS: &str = "Gösterilen sonuç";
pub const INDEXED: &str = "Dizinlenen";
pub const SKIPPED: &str = "Atlanan";

pub const THEME: &str = "&Tema";
pub const THEME_OPTIONS: [&str; 4] = ["Otomatik (Varsayılan)", "Açık", "Koyu", "Turkuaz"];
pub const AUTO_METHOD: &str = "&Otomatik";
pub const METHOD_OPTIONS: [&str; 2] = ["Yerel saat", "Windows tercihi"];
pub const LIGHT_START: &str = "Açık saat";
pub const DARK_START: &str = "Koyu saat";
pub const APPLY_TIME: &str = "&Saati uygula";
pub const RESET_THEME: &str = "Temayı sı&fırla";
pub const ACTIVE_THEME: &str = "Etkin görünüm";
pub const SYSTEM_COLORS: &str = "Windows sistem renkleri";
pub const THEME_FALLBACK: &str = " | Windows tercihi okunamadı; yerel saat kullanılıyor.";
pub const THEME_SAVE_ERROR: &str = "TDS-07: Tema kaydedilemedi; seçim bu oturumda geçerli.";
pub const THEME_TIME_ERROR: &str = "TDS-08: Saatleri farklı ve SS:DD biçiminde girin.";

pub const CACHE_OPTIONS: [&str; 3] = [
    "Geçici (varsayılan)",
    "Şifreli önbelleği yükle / oluştur",
    "Tara ve şifreli önbelleği yenile",
];
pub const CACHE_DELETE: &str = "Kayıtlı klasör önbelleğini &sil";
pub const CACHE_SAVED: &str = "Önbellek kaydedildi";
pub const CACHE_NOT_SAVED: &str = "Önbellek kaydedilemedi; geçici tarama";
pub const CACHE_RESTORED: &str = "Önbellekten (eski olabilir)";
pub const CACHE_REMOVING: &str = "Kayıtlı önbellek siliniyor…";
pub const CACHE_REMOVED: &str = "Kayıtlı önbellek kaldırıldı.";
pub const CACHE_REMOVE_FAILED: &str = "TDS-11: Kayıtlı önbellek kaldırılamadı.";

pub const LIVE_ACTIVE: &str = "Canlı takip açık";
pub const LIVE_UNAVAILABLE: &str = "Canlı takip kullanılamıyor";
pub const LIVE_UPDATING: &str = "İndeks değişiklikleri işleniyor…";
pub const LIVE_GAP: &str = "TDS-12: İndeks doğrulanamadı. Yeniden tarayın.";

pub const NETWORK_OPTION: &str = "Seçili &ağ klasörüne izin ver";
pub const NETWORK_DISABLED: &str = "TDS-13: Ağ konumu için ağ erişimine izin verin.";
pub const NETWORK_MEMORY: &str = "Ağ: yalnız bellek, elle yenile";
pub const EXTERNAL_MEMORY: &str = "Harici: yalnız bellek, elle yenile";

pub const KIND_LABEL: &str = "&Tür";
pub const KIND_OPTIONS: [&str; 3] = ["Tümü", "Dosyalar", "Klasörler"];
pub const CASE_LABEL: &str = "&Harfler";
pub const CASE_OPTIONS: [&str; 3] = [
    "Unicode (varsayılan)",
    "Türkçe (I/ı, İ/i)",
    "Büyük/küçük harf duyarlı",
];
pub const SEARCH_LIMIT: &str = "Arama sınırı; filtreyi daraltın.";

pub const GENERAL_SCANNING: &str = "Genel indeks hazırlanıyor; incelenen aday";
pub const GENERAL_MEMORY: &str = "Yerel diskler · bellek · yeni dosyalar için Yenile";
pub const GENERAL_PARTIAL: &str = "Kapsam sınırlı: atlanan veya taranamayan konumlar var";
pub const GENERAL_UNAVAILABLE: &str =
    "TDS-14: Yerel diskler doğrulanamadı. Yenile ile tekrar deneyin.";
pub const MENU_FILE: &str = "&Dosya";
pub const MENU_EDIT: &str = "Dü&zenle";
pub const MENU_VIEW: &str = "&Görünüm";
pub const MENU_TOOLS: &str = "&Araçlar";
pub const MENU_HELP: &str = "&Yardım";
pub const MENU_THEME: &str = "&Tema";
pub const MENU_AUTO: &str = "Otomatik tema &yöntemi";
pub const MENU_THEME_SETTINGS: &str = "Tema &ayarları…";
pub const MENU_CACHE: &str = "Klasör &indeksi";
pub const MENU_EXIT: &str = "&Çıkış";
pub const MENU_FOCUS: &str = "&Aramaya git";
pub const MENU_COPY: &str = "Arama metnini &kopyala";
pub const MENU_PASTE: &str = "Arama metnine &yapıştır";
pub const MENU_CLEAR: &str = "Aramayı &temizle";
pub const MENU_HELP_USAGE: &str = "&Kullanım";
pub const MENU_ABOUT: &str = "&Hakkında";
pub const HELP_USAGE: &str = "Açılışta erişilebilir yerel sabit diskler dizinlenir; büyük veya erişilemeyen konumlar atlanabilir. Yeni dosyalar için Yenile kullanın. Bir sonucu seçip Klasöründe göster düğmesini kullanın veya çift tıklayın. Klasör seç ile kapsamı daraltabilir, Araçlar menüsünden seçili klasör önbelleğini ve ağ iznini yönetebilirsiniz. Yönetici olarak çalıştırmayın.";
pub const ABOUT: &str = concat!(
    "Turkuaz Desktop Search ",
    env!("CARGO_PKG_VERSION"),
    "\nMPL-2.0 · Windows x64 QA test adayı\nTurkuazLabs"
);
pub const PICK_FOLDER: &str = "Aramayı daraltmak için bir klasör seçin.";

pub const NAME_HEADER: &str = "Ad";
pub const LOCATION_HEADER: &str = "Konum";
pub const REVEAL: &str = "Klasöründe &göster";
pub const REVEAL_CHECKING: &str = "Seçili sonuç doğrulanıyor…";
pub const REVEAL_OK: &str = "Sonuç Dosya Gezgini’nde gösterildi.";
pub const REVEAL_FAILED: &str =
    "TDS-15: Sonuç artık doğrulanamıyor veya klasör açılamadı. Yeniden arayın.";
