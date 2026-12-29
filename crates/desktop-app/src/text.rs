// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/text.rs
// Amac: Arayuz metinlerini tek kaynaktan saglar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05 masaustu adayi.
// Bagimli Oldugu Katman: Presentation

pub const TITLE: &str = concat!("Turkuaz Desktop Search ", env!("CARGO_PKG_VERSION"));
pub const ROOT: &str = "&Klasör yolu";
pub const SEARCH: &str = "&Dosya adı ara (ör. rapor 2026 ext:pdf veya *.xlsx)";
pub const START: &str = "&Tara";
pub const STOP: &str = "İ&ptal";
pub const INITIAL: &str = "Klasör yolunu yazıp Tara düğmesine basın.";
pub const SCANNING: &str = "Klasör taranıyor…";
pub const CANCELLING: &str = "İptal ediliyor…";
pub const CANCELLED: &str = "İptal edildi. Klasörü yeniden tarayabilirsiniz.";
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

pub const CACHE_LABEL: &str = "&İndeks";
pub const CACHE_OPTIONS: [&str; 3] = [
    "Geçici (varsayılan)",
    "Şifreli önbelleği yükle / oluştur",
    "Tara ve şifreli önbelleği yenile",
];
pub const CACHE_DELETE: &str = "Önbelleği &sil";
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

pub const SOURCE_OPTIONS: [&str; 2] = ["Yerel / harici (varsayılan)", "Ağ erişimine izin ver"];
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
