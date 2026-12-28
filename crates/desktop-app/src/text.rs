// SPDX-License-Identifier: MPL-2.0
// Dosya Yolu: REPO_ROOT/crates/desktop-app/src/text.rs
// Amac: Arayuz metinlerini tek kaynaktan saglar.
// Modul - Rust
// Version: 0.1.0
// Aciklama: P0.05 masaustu adayi.
// Bagimli Oldugu Katman: Presentation

pub const TITLE: &str = concat!("Turkuaz Desktop Search ", env!("CARGO_PKG_VERSION"));
pub const ROOT: &str = "&Klasör yolu (yerel disk)";
pub const SEARCH: &str = "&Dosya adı ara";
pub const START: &str = "&Tara";
pub const STOP: &str = "İ&ptal";
pub const INITIAL: &str = "Klasör yolunu yazıp Tara düğmesine basın.";
pub const SCANNING: &str = "Klasör taranıyor…";
pub const CANCELLING: &str = "İptal ediliyor…";
pub const CANCELLED: &str = "İptal edildi. Klasörü yeniden tarayabilirsiniz.";
pub const INVALID: &str = "TDS-01: Sabit yerel disk üzerinde geçerli bir klasör yolu girin.";
pub const UNREADABLE: &str = "TDS-02: Klasör okunamadı. Yol ve erişim izinlerini kontrol edin.";
pub const LIMIT: &str = "TDS-03: Tarama sınırı aşıldı. Daha küçük bir klasör seçin.";
pub const WORKER_ERROR: &str = "TDS-04: İşlem tamamlanamadı. Yeniden deneyin.";
pub const ELEVATED: &str =
    "TDS-05: Uygulamayı yönetici olarak değil, normal kullanıcı olarak açın.";
pub const WINDOW_ERROR: &str = "TDS-06: Pencere oluşturulamadı.";
pub const SEARCHING: &str = "Aranıyor…";
pub const EMPTY_QUERY: &str = "Dosya adı yazarak arayın.";
pub const NO_RESULT: &str = "Erişilebilir eşleşme bulunamadı.";
pub const RESULTS: &str = "Gösterilen sonuç";
pub const INDEXED: &str = "Dizinlenen";
pub const SKIPPED: &str = "Atlanan";
