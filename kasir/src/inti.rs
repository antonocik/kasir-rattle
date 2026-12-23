//! Inti aplikasi kasir (point of sale).
//!
//! Semua isi modul ini murni: tanpa IO, tanpa jam sistem, tanpa global state.
//! Itu membuatnya siap diberi kontrak `requires`/`ensures` dan dipindah ke
//! modul `.rt` bila nanti ingin dibuktikan dengan AnTT.

use std::cmp::Ordering;
use std::fmt;

pub type Rupiah = u64;

/// Tarif PPN dalam basis poin (1 bps = 0,01%). 1100 bps = 11%.
pub const TARIF_PPN_BPS: u32 = 1_100;

pub type Hasil<T> = Result<T, KasirError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum KasirError {
    ProdukTidakAda(String),
    StokKurang { kode: String, tersedia: u32, diminta: u32 },
    QtyTidakValid,
    KeranjangKosong,
    UangKurang { total: Rupiah, dibayar: Rupiah },
    FormatData(String),
}

impl fmt::Display for KasirError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            KasirError::ProdukTidakAda(k) => write!(f, "produk '{}' tidak ada di katalog", k),
            KasirError::StokKurang { kode, tersedia, diminta } => {
                write!(f, "stok {} tidak cukup: tersedia {}, diminta {}", kode, tersedia, diminta)
            }
            KasirError::QtyTidakValid => write!(f, "jumlah harus lebih dari 0"),
            KasirError::KeranjangKosong => write!(f, "keranjang masih kosong"),
            KasirError::UangKurang { total, dibayar } => {
                write!(f, "uang kurang: total {}, dibayar {}", rp(*total), rp(*dibayar))
            }
            KasirError::FormatData(pesan) => write!(f, "data tidak valid: {}", pesan),
        }
    }
}

// ---------------------------------------------------------------------------
// Format angka & waktu
// ---------------------------------------------------------------------------

/// Menerima `50000`, `50.000`, `Rp 50.000`, `50rb`, atau `50k`.
pub fn parse_uang(teks: &str) -> Option<Rupiah> {
    let mut bersih: String = teks
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '.' | ' ' | ',' | '_'))
        .collect();
    if let Some(sisa) = bersih.strip_prefix("rp") {
        bersih = sisa.to_string();
    }
    let (angka, pengali) = if let Some(sisa) = bersih.strip_suffix("ribu") {
        (sisa.to_string(), 1_000u64)
    } else if let Some(sisa) = bersih.strip_suffix("rb") {
        (sisa.to_string(), 1_000)
    } else if let Some(sisa) = bersih.strip_suffix('k') {
        (sisa.to_string(), 1_000)
    } else {
        (bersih, 1)
    };
    if angka.is_empty() || !angka.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    angka.parse::<u64>().ok().map(|n| n * pengali)
}

/// `1234567` -> `1.234.567`
pub fn format_angka(n: Rupiah) -> String {
    let digit = n.to_string();
    let mut keluar = String::new();
    for (i, c) in digit.chars().enumerate() {
        if i > 0 && (digit.len() - i) % 3 == 0 {
            keluar.push('.');
        }
        keluar.push(c);
    }
    keluar
}

pub fn rp(n: Rupiah) -> String {
    format_angka(n)
}

/// Jumlah karakter (bukan byte) supaya alignment benar untuk teks UTF-8.
pub fn lebar_teks(teks: &str) -> usize {
    teks.chars().count()
}

pub fn potong(teks: &str, lebar: usize) -> String {
    if lebar_teks(teks) <= lebar {
        return teks.to_string();
    }
    teks.chars().take(lebar).collect()
}

pub fn tengah(teks: &str, lebar: usize) -> String {
    let isi = potong(teks, lebar);
    let sisa = lebar - lebar_teks(&isi);
    let kiri = sisa / 2;
    format!("{}{}{}", " ".repeat(kiri), isi, " ".repeat(sisa - kiri))
}

pub fn kiri_kanan(kiri: &str, kanan: &str, lebar: usize) -> String {
    let kanan = potong(kanan, lebar);
    let rk = lebar_teks(&kanan);
    let kiri = potong(kiri, lebar.saturating_sub(rk).saturating_sub(1));
    let lk = lebar_teks(&kiri);
    format!("{}{}{}", kiri, " ".repeat(lebar.saturating_sub(lk + rk)), kanan)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Waktu {
    pub tahun: i64,
    pub bulan: u32,
    pub hari: u32,
    pub jam: u32,
    pub menit: u32,
    pub detik: u32,
}

/// Algoritma days-from-civil (Howard Hinnant): detik epoch -> tanggal kalender
/// tanpa dependensi apa pun.
pub fn pecah_waktu(epoch_detik: i64, offset_menit: i32) -> Waktu {
    let total = epoch_detik + (offset_menit as i64) * 60;
    let hari = total.div_euclid(86_400);
    let sisa = total.rem_euclid(86_400);

    let z = hari + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };

    Waktu {
        tahun: if m <= 2 { y + 1 } else { y },
        bulan: m as u32,
        hari: d as u32,
        jam: (sisa / 3_600) as u32,
        menit: ((sisa % 3_600) / 60) as u32,
        detik: (sisa % 60) as u32,
    }
}

/// `2026-12-23`
pub fn tanggal_iso(epoch_detik: i64, offset_menit: i32) -> String {
    let w = pecah_waktu(epoch_detik, offset_menit);
    format!("{:04}-{:02}-{:02}", w.tahun, w.bulan, w.hari)
}

/// `23/12/2026 08:31`
pub fn tanggal_jam(epoch_detik: i64, offset_menit: i32) -> String {
    let w = pecah_waktu(epoch_detik, offset_menit);
    format!("{:02}/{:02}/{:04} {:02}:{:02}", w.hari, w.bulan, w.tahun, w.jam, w.menit)
}

// ---------------------------------------------------------------------------
// Katalog
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Produk {
    pub kode: String,
    pub nama: String,
    pub harga: Rupiah,
    pub stok: u32,
}

#[derive(Debug, Clone, Default)]
pub struct Katalog {
    pub produk: Vec<Produk>,
}

impl Katalog {
    pub fn baru(produk: Vec<Produk>) -> Katalog {
        Katalog { produk }
    }

    pub fn katalog_awal() -> Katalog {
        Katalog::baru(vec![
            Produk { kode: "K01".into(), nama: "Kopi Susu".into(), harga: 18_000, stok: 50 },
            Produk { kode: "K02".into(), nama: "Americano".into(), harga: 15_000, stok: 40 },
            Produk { kode: "K03".into(), nama: "Matcha Latte".into(), harga: 22_000, stok: 30 },
            Produk { kode: "M01".into(), nama: "Roti Bakar Cokelat".into(), harga: 15_000, stok: 25 },
            Produk { kode: "M02".into(), nama: "Croissant Butter".into(), harga: 20_000, stok: 20 },
            Produk { kode: "M03".into(), nama: "Kentang Goreng".into(), harga: 17_500, stok: 35 },
            Produk { kode: "A01".into(), nama: "Air Mineral 600ml".into(), harga: 5_000, stok: 100 },
            Produk { kode: "A02".into(), nama: "Es Teh Manis".into(), harga: 8_000, stok: 60 },
        ])
    }

    pub fn cari(&self, kode: &str) -> Option<&Produk> {
        let kode = kode.trim();
        self.produk.iter().find(|p| p.kode.eq_ignore_ascii_case(kode))
    }

    pub fn cari_mut(&mut self, kode: &str) -> Option<&mut Produk> {
        let kode = kode.trim();
        self.produk.iter_mut().find(|p| p.kode.eq_ignore_ascii_case(kode))
    }

    pub fn kurangi_stok(&mut self, kode: &str, qty: u32) -> Hasil<()> {
        let produk = self
            .cari_mut(kode)
            .ok_or_else(|| KasirError::ProdukTidakAda(kode.to_string()))?;
        if produk.stok < qty {
            return Err(KasirError::StokKurang {
                kode: produk.kode.clone(),
                tersedia: produk.stok,
                diminta: qty,
            });
        }
        produk.stok -= qty;
        Ok(())
    }

    pub fn tambah_stok(&mut self, kode: &str, qty: u32) -> Hasil<()> {
        let produk = self
            .cari_mut(kode)
            .ok_or_else(|| KasirError::ProdukTidakAda(kode.to_string()))?;
        produk.stok += qty;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Diskon & keranjang
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Diskon {
    #[default]
    Tidak,
    Persen(u32),
    Nominal(Rupiah),
}

impl Diskon {
    /// Nilai diskon dalam rupiah, tidak pernah melebihi subtotal.
    pub fn nilai(&self, subtotal: Rupiah) -> Rupiah {
        let nilai = match *self {
            Diskon::Tidak => 0,
            Diskon::Persen(p) => ((subtotal as u128 * p.min(100) as u128 + 50) / 100) as Rupiah,
            Diskon::Nominal(n) => n,
        };
        nilai.min(subtotal)
    }

    pub fn label(&self) -> String {
        match *self {
            Diskon::Tidak => "-".to_string(),
            Diskon::Persen(p) => format!("{}%", p.min(100)),
            Diskon::Nominal(n) => format!("Rp {}", rp(n)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemKeranjang {
    pub kode: String,
    pub nama: String,
    pub harga: Rupiah,
    pub qty: u32,
}

impl ItemKeranjang {
    pub fn subtotal(&self) -> Rupiah {
        self.harga * self.qty as Rupiah
    }
}

#[derive(Debug, Clone, Default)]
pub struct Keranjang {
    pub baris: Vec<ItemKeranjang>,
    pub diskon: Diskon,
}

impl Keranjang {
    pub fn baru() -> Keranjang {
        Keranjang::default()
    }

    pub fn kosong(&self) -> bool {
        self.baris.is_empty()
    }

    pub fn jumlah_item(&self) -> u32 {
        self.baris.iter().map(|b| b.qty).sum()
    }

    pub fn subtotal(&self) -> Rupiah {
        self.baris.iter().map(|b| b.subtotal()).sum()
    }

    pub fn qty_kode(&self, kode: &str) -> u32 {
        self.baris
            .iter()
            .filter(|b| b.kode.eq_ignore_ascii_case(kode.trim()))
            .map(|b| b.qty)
            .sum()
    }

    pub fn tambah(&mut self, produk: &Produk, qty: u32) -> Hasil<()> {
        if qty == 0 {
            return Err(KasirError::QtyTidakValid);
        }
        let diminta = self.qty_kode(&produk.kode) + qty;
        if produk.stok < diminta {
            return Err(KasirError::StokKurang {
                kode: produk.kode.clone(),
                tersedia: produk.stok,
                diminta,
            });
        }
        match self.baris.iter_mut().find(|b| b.kode == produk.kode) {
            Some(baris) => baris.qty += qty,
            None => self.baris.push(ItemKeranjang {
                kode: produk.kode.clone(),
                nama: produk.nama.clone(),
                harga: produk.harga,
                qty,
            }),
        }
        Ok(())
    }

    pub fn ubah_qty(&mut self, katalog: &Katalog, kode: &str, qty: u32) -> Hasil<()> {
        if qty == 0 {
            return if self.hapus(kode) {
                Ok(())
            } else {
                Err(KasirError::ProdukTidakAda(kode.to_string()))
            };
        }
        let stok = katalog
            .cari(kode)
            .ok_or_else(|| KasirError::ProdukTidakAda(kode.to_string()))?
            .stok;
        if stok < qty {
            return Err(KasirError::StokKurang { kode: kode.to_string(), tersedia: stok, diminta: qty });
        }
        let baris = self
            .baris
            .iter_mut()
            .find(|b| b.kode.eq_ignore_ascii_case(kode.trim()))
            .ok_or_else(|| KasirError::ProdukTidakAda(kode.to_string()))?;
        baris.qty = qty;
        Ok(())
    }

    pub fn hapus(&mut self, kode: &str) -> bool {
        let sebelum = self.baris.len();
        self.baris.retain(|b| !b.kode.eq_ignore_ascii_case(kode.trim()));
        self.baris.len() != sebelum
    }

    pub fn kosongkan(&mut self) {
        self.baris.clear();
        self.diskon = Diskon::Tidak;
    }

    pub fn pastikan_terisi(&self) -> Hasil<()> {
        if self.kosong() {
            return Err(KasirError::KeranjangKosong);
        }
        Ok(())
    }

    pub fn ringkasan(&self, tarif_ppn_bps: u32, bulat_ke: Rupiah) -> Ringkasan {
        hitung_ringkasan(self.subtotal(), self.diskon, tarif_ppn_bps, bulat_ke)
    }
}

// ---------------------------------------------------------------------------
// Perhitungan total
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Ringkasan {
    pub subtotal: Rupiah,
    pub diskon: Rupiah,
    pub dpp: Rupiah,
    pub ppn: Rupiah,
    pub pembulatan: Rupiah,
    pub total: Rupiah,
}

pub fn ppn_dari(dpp: Rupiah, tarif_ppn_bps: u32) -> Rupiah {
    ((dpp as u128 * tarif_ppn_bps as u128 + 5_000) / 10_000) as Rupiah
}

/// `bulat_ke` = 0 berarti tanpa pembulatan; 100 berarti dibulatkan ke atas ke
/// kelipatan 100 terdekat.
pub fn hitung_ringkasan(
    subtotal: Rupiah,
    diskon: Diskon,
    tarif_ppn_bps: u32,
    bulat_ke: Rupiah,
) -> Ringkasan {
    let nilai_diskon = diskon.nilai(subtotal);
    let dpp = subtotal - nilai_diskon;
    let ppn = ppn_dari(dpp, tarif_ppn_bps);
    let kotor = dpp + ppn;
    let pembulatan = if bulat_ke > 1 && kotor % bulat_ke != 0 {
        bulat_ke - (kotor % bulat_ke)
    } else {
        0
    };
    Ringkasan { subtotal, diskon: nilai_diskon, dpp, ppn, pembulatan, total: kotor + pembulatan }
}

// ---------------------------------------------------------------------------
// Pembayaran
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Metode {
    Tunai,
    Kartu,
    Qris,
}

impl Metode {
    pub fn label(&self) -> &'static str {
        match self {
            Metode::Tunai => "TUNAI",
            Metode::Kartu => "KARTU",
            Metode::Qris => "QRIS",
        }
    }

    pub fn dari_str(teks: &str) -> Option<Metode> {
        match teks.trim().to_lowercase().as_str() {
            "tunai" | "cash" | "t" => Some(Metode::Tunai),
            "kartu" | "debit" | "k" => Some(Metode::Kartu),
            "qris" | "qr" | "q" => Some(Metode::Qris),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pembayaran {
    pub metode: Metode,
    pub dibayar: Rupiah,
    pub kembali: Rupiah,
}

pub fn proses_bayar(total: Rupiah, metode: Metode, dibayar: Rupiah) -> Hasil<Pembayaran> {
    match metode {
        Metode::Tunai => {
            if dibayar < total {
                return Err(KasirError::UangKurang { total, dibayar });
            }
            Ok(Pembayaran { metode, dibayar, kembali: dibayar - total })
        }
        Metode::Kartu | Metode::Qris => Ok(Pembayaran { metode, dibayar: total, kembali: 0 }),
    }
}

/// Nominal tunai yang lazim diberikan pelanggan, termasuk uang pas.
pub fn saran_tunai(total: Rupiah) -> Vec<Rupiah> {
    let mut saran = vec![total];
    for pecahan in [5_000u64, 10_000, 20_000, 50_000, 100_000] {
        if total % pecahan != 0 {
            let naik = total + (pecahan - total % pecahan);
            if !saran.contains(&naik) {
                saran.push(naik);
            }
        }
    }
    saran.sort_unstable();
    saran
}

// ---------------------------------------------------------------------------
// Transaksi & struk
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Toko {
    pub nama: String,
    pub alamat: String,
    pub telepon: String,
}

impl Toko {
    pub fn default_toko() -> Toko {
        Toko {
            nama: "Kopi Senja".into(),
            alamat: "Jl. Merdeka No. 12, Bandung".into(),
            telepon: "0812-3456-7890".into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Transaksi {
    pub nomor: String,
    pub epoch_detik: i64,
    pub kasir: String,
    pub baris: Vec<ItemKeranjang>,
    pub diskon_label: String,
    pub ringkasan: Ringkasan,
    pub pembayaran: Pembayaran,
}

pub fn nomor_transaksi(tanggal_iso: &str, urut: u32) -> String {
    format!("TRX-{}-{:04}", tanggal_iso.replace('-', ""), urut)
}

pub fn struk(toko: &Toko, t: &Transaksi, offset_menit: i32, lebar: usize) -> String {
    let mut s = String::new();
    let tebal = "=".repeat(lebar);
    let tipis = "-".repeat(lebar);

    s.push_str(&tengah(&toko.nama.to_uppercase(), lebar));
    s.push('\n');
    s.push_str(&tengah(&toko.alamat, lebar));
    s.push('\n');
    s.push_str(&tengah(&format!("Telp {}", toko.telepon), lebar));
    s.push('\n');
    s.push_str(&tebal);
    s.push('\n');
    s.push_str(&format!("No    : {}\n", t.nomor));
    s.push_str(&format!("Kasir : {}\n", t.kasir));
    s.push_str(&format!("Waktu : {}\n", tanggal_jam(t.epoch_detik, offset_menit)));
    s.push_str(&tebal);
    s.push('\n');

    for baris in &t.baris {
        s.push_str(&kiri_kanan(&baris.nama, &rp(baris.subtotal()), lebar));
        s.push('\n');
        s.push_str(&format!("  {} x {}\n", baris.qty, rp(baris.harga)));
    }

    s.push_str(&tipis);
    s.push('\n');
    let r = t.ringkasan;
    s.push_str(&kiri_kanan("Subtotal", &rp(r.subtotal), lebar));
    s.push('\n');
    if r.diskon > 0 {
        s.push_str(&kiri_kanan(
            &format!("Diskon {}", t.diskon_label),
            &format!("-{}", rp(r.diskon)),
            lebar,
        ));
        s.push('\n');
    }
    s.push_str(&kiri_kanan("DPP", &rp(r.dpp), lebar));
    s.push('\n');
    s.push_str(&kiri_kanan("PPN", &rp(r.ppn), lebar));
    s.push('\n');
    if r.pembulatan > 0 {
        s.push_str(&kiri_kanan("Pembulatan", &rp(r.pembulatan), lebar));
        s.push('\n');
    }
    s.push_str(&tipis);
    s.push('\n');
    s.push_str(&kiri_kanan("TOTAL", &rp(r.total), lebar));
    s.push('\n');
    s.push_str(&tebal);
    s.push('\n');
    s.push_str(&kiri_kanan(
        &format!("Bayar ({})", t.pembayaran.metode.label()),
        &rp(t.pembayaran.dibayar),
        lebar,
    ));
    s.push('\n');
    s.push_str(&kiri_kanan("Kembali", &rp(t.pembayaran.kembali), lebar));
    s.push('\n');
    s.push_str(&tebal);
    s.push('\n');
    s.push_str(&tengah("Terima kasih atas kunjungan Anda", lebar));
    s.push('\n');
    s.push_str(&tengah("Barang yang dibeli tidak dapat ditukar", lebar));
    s.push('\n');
    s
}

// ---------------------------------------------------------------------------
// Laporan
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarisRekap {
    pub nomor: String,
    pub tanggal: String,
    pub metode: Metode,
    pub total: Rupiah,
    pub diskon: Rupiah,
    pub ppn: Rupiah,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BarisItem {
    pub nomor: String,
    pub kode: String,
    pub nama: String,
    pub qty: u32,
    pub subtotal: Rupiah,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Laporan {
    pub tanggal: String,
    pub jumlah_transaksi: usize,
    pub omzet: Rupiah,
    pub total_diskon: Rupiah,
    pub total_ppn: Rupiah,
    pub tunai: usize,
    pub kartu: usize,
    pub qris: usize,
    pub item_terjual: u32,
    pub terlaris: Vec<(String, u32, Rupiah)>,
}

pub fn laporan_harian(tanggal: &str, rekap: &[BarisRekap], item: &[BarisItem]) -> Laporan {
    let mut lap = Laporan { tanggal: tanggal.to_string(), ..Laporan::default() };
    let mut nomor_hari: Vec<String> = Vec::new();

    for b in rekap.iter().filter(|b| b.tanggal == tanggal) {
        lap.jumlah_transaksi += 1;
        lap.omzet += b.total;
        lap.total_diskon += b.diskon;
        lap.total_ppn += b.ppn;
        match b.metode {
            Metode::Tunai => lap.tunai += 1,
            Metode::Kartu => lap.kartu += 1,
            Metode::Qris => lap.qris += 1,
        }
        nomor_hari.push(b.nomor.clone());
    }

    let mut agregat: Vec<(String, u32, Rupiah)> = Vec::new();
    for b in item.iter().filter(|b| nomor_hari.iter().any(|n| *n == b.nomor)) {
        lap.item_terjual += b.qty;
        match agregat.iter_mut().find(|(kode, _, _)| *kode == b.kode) {
            Some(baris) => {
                baris.1 += b.qty;
                baris.2 += b.subtotal;
            }
            None => agregat.push((b.kode.clone(), b.qty, b.subtotal)),
        }
    }

    agregat.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    agregat.truncate(5);
    lap.terlaris = agregat;
    lap
}

pub fn urut_transaksi_berikutnya(rekap: &[BarisRekap], tanggal: &str) -> u32 {
    rekap.iter().filter(|b| b.tanggal == tanggal).count() as u32 + 1
}

/// Urutan tampilan riwayat: nomor terbaru dulu.
pub fn urut_rekap_terbaru(rekap: &mut [BarisRekap]) {
    rekap.sort_by(|a, b| b.nomor.cmp(&a.nomor).then(Ordering::Equal));
}

// ---------------------------------------------------------------------------
// Codec CSV (dipakai lapisan IO)
// ---------------------------------------------------------------------------

pub const HEADER_PRODUK: &str = "kode;nama;harga;stok";
pub const HEADER_REKAP: &str = "nomor;tanggal;metode;total;diskon;ppn";
pub const HEADER_ITEM: &str = "nomor;kode;nama;qty;subtotal";

pub fn format_produk_csv(produk: &[Produk]) -> String {
    let mut s = String::from(HEADER_PRODUK);
    s.push('\n');
    for p in produk {
        s.push_str(&format!("{};{};{};{}\n", p.kode, p.nama, p.harga, p.stok));
    }
    s
}

pub fn parse_produk_csv(teks: &str) -> Hasil<Vec<Produk>> {
    let mut hasil = Vec::new();
    for (i, baris) in teks.lines().enumerate() {
        let baris = baris.trim();
        if baris.is_empty() || baris.starts_with('#') || baris == HEADER_PRODUK {
            continue;
        }
        let kolom: Vec<&str> = baris.split(';').collect();
        if kolom.len() != 4 {
            return Err(KasirError::FormatData(format!("baris {} produk: butuh 4 kolom", i + 1)));
        }
        let harga = kolom[2]
            .trim()
            .parse::<Rupiah>()
            .map_err(|_| KasirError::FormatData(format!("harga '{}' bukan angka", kolom[2])))?;
        let stok = kolom[3]
            .trim()
            .parse::<u32>()
            .map_err(|_| KasirError::FormatData(format!("stok '{}' bukan angka", kolom[3])))?;
        hasil.push(Produk {
            kode: kolom[0].trim().to_string(),
            nama: kolom[1].trim().to_string(),
            harga,
            stok,
        });
    }
    Ok(hasil)
}

pub fn format_rekap_csv(b: &BarisRekap) -> String {
    format!("{};{};{};{};{};{}", b.nomor, b.tanggal, b.metode.label(), b.total, b.diskon, b.ppn)
}

pub fn parse_rekap_csv(teks: &str) -> Hasil<BarisRekap> {
    let kolom: Vec<&str> = teks.trim().split(';').collect();
    if kolom.len() != 6 {
        return Err(KasirError::FormatData("baris rekap: butuh 6 kolom".into()));
    }
    let angka = |i: usize| -> Hasil<Rupiah> {
        kolom[i]
            .trim()
            .parse::<Rupiah>()
            .map_err(|_| KasirError::FormatData(format!("kolom '{}' bukan angka", kolom[i])))
    };
    let metode = Metode::dari_str(kolom[2])
        .ok_or_else(|| KasirError::FormatData(format!("metode '{}' tidak dikenal", kolom[2])))?;
    Ok(BarisRekap {
        nomor: kolom[0].trim().to_string(),
        tanggal: kolom[1].trim().to_string(),
        metode,
        total: angka(3)?,
        diskon: angka(4)?,
        ppn: angka(5)?,
    })
}

pub fn format_item_csv(b: &BarisItem) -> String {
    format!("{};{};{};{};{}", b.nomor, b.kode, b.nama, b.qty, b.subtotal)
}

pub fn parse_item_csv(teks: &str) -> Hasil<BarisItem> {
    let kolom: Vec<&str> = teks.trim().split(';').collect();
    if kolom.len() != 5 {
        return Err(KasirError::FormatData("baris item: butuh 5 kolom".into()));
    }
    let qty = kolom[3]
        .trim()
        .parse::<u32>()
        .map_err(|_| KasirError::FormatData(format!("qty '{}' bukan angka", kolom[3])))?;
    let subtotal = kolom[4]
        .trim()
        .parse::<Rupiah>()
        .map_err(|_| KasirError::FormatData(format!("subtotal '{}' bukan angka", kolom[4])))?;
    Ok(BarisItem {
        nomor: kolom[0].trim().to_string(),
        kode: kolom[1].trim().to_string(),
        nama: kolom[2].trim().to_string(),
        qty,
        subtotal,
    })
}


#[cfg(test)]
mod tes {
    use super::*;

    fn katalog_contoh() -> Katalog {
        Katalog::baru(vec![
            Produk { kode: "K01".into(), nama: "Kopi Susu".into(), harga: 18_000, stok: 10 },
            Produk { kode: "M01".into(), nama: "Roti Bakar".into(), harga: 15_000, stok: 5 },
        ])
    }

    fn transaksi_contoh(ringkasan: Ringkasan, pembayaran: Pembayaran) -> Transaksi {
        Transaksi {
            nomor: "TRX-20261223-0001".into(),
            epoch_detik: 1_797_989_460,
            kasir: "Andi".into(),
            baris: vec![
                ItemKeranjang { kode: "K01".into(), nama: "Kopi Susu".into(), harga: 18_000, qty: 2 },
                ItemKeranjang { kode: "M01".into(), nama: "Roti Bakar".into(), harga: 15_000, qty: 1 },
            ],
            diskon_label: "10%".into(),
            ringkasan,
            pembayaran,
        }
    }

    // --- katalog & keranjang ---------------------------------------------------

    #[test]
    fn cari_produk_tidak_peka_huruf_besar() {
        let katalog = katalog_contoh();
        assert_eq!(katalog.cari(" k01 ").map(|p| p.nama.clone()), Some("Kopi Susu".to_string()));
        assert!(katalog.cari("zzz").is_none());
    }

    #[test]
    fn item_sama_digabung_dalam_satu_baris() {
        let katalog = katalog_contoh();
        let kopi = katalog.cari("K01").unwrap();
        let mut keranjang = Keranjang::baru();

        keranjang.tambah(kopi, 2).unwrap();
        keranjang.tambah(kopi, 3).unwrap();

        assert_eq!(keranjang.baris.len(), 1);
        assert_eq!(keranjang.baris[0].qty, 5);
        assert_eq!(keranjang.jumlah_item(), 5);
        assert_eq!(keranjang.subtotal(), 90_000);
    }

    #[test]
    fn stok_tidak_boleh_dilewati() {
        let katalog = katalog_contoh();
        let roti = katalog.cari("M01").unwrap();
        let mut keranjang = Keranjang::baru();

        keranjang.tambah(roti, 4).unwrap();
        let salah = keranjang.tambah(roti, 2).unwrap_err();

        assert_eq!(salah, KasirError::StokKurang { kode: "M01".into(), tersedia: 5, diminta: 6 });
        assert_eq!(keranjang.baris[0].qty, 4);
    }

    #[test]
    fn jumlah_nol_ditolak() {
        let katalog = katalog_contoh();
        let mut keranjang = Keranjang::baru();
        assert_eq!(keranjang.tambah(katalog.cari("K01").unwrap(), 0).unwrap_err(), KasirError::QtyTidakValid);
    }

    #[test]
    fn ubah_jumlah_dan_hapus_item() {
        let katalog = katalog_contoh();
        let mut keranjang = Keranjang::baru();
        keranjang.tambah(katalog.cari("K01").unwrap(), 2).unwrap();

        keranjang.ubah_qty(&katalog, "K01", 7).unwrap();
        assert_eq!(keranjang.subtotal(), 126_000);

        assert!(keranjang.ubah_qty(&katalog, "K01", 11).is_err());
        assert!(keranjang.ubah_qty(&katalog, "K01", 0).is_ok());
        assert!(keranjang.kosong());
    }

    #[test]
    fn keranjang_kosong_tidak_bisa_dibayar() {
        let katalog = katalog_contoh();
        let mut keranjang = Keranjang::baru();
        assert_eq!(keranjang.pastikan_terisi().unwrap_err(), KasirError::KeranjangKosong);
        keranjang.tambah(katalog.cari("K01").unwrap(), 1).unwrap();
        assert!(keranjang.pastikan_terisi().is_ok());
    }

    #[test]
    fn keranjang_kosong_kembali_ke_nol() {
        let katalog = katalog_contoh();
        let mut keranjang = Keranjang::baru();
        keranjang.tambah(katalog.cari("K01").unwrap(), 1).unwrap();
        keranjang.diskon = Diskon::Persen(10);
        keranjang.kosongkan();
        assert_eq!(keranjang.subtotal(), 0);
        assert_eq!(keranjang.diskon, Diskon::Tidak);
    }

    // --- diskon, PPN, pembulatan ----------------------------------------------

    #[test]
    fn diskon_persen_dan_nominal() {
        assert_eq!(Diskon::Persen(10).nilai(51_000), 5_100);
        assert_eq!(Diskon::Persen(0).nilai(51_000), 0);
        assert_eq!(Diskon::Nominal(7_500).nilai(51_000), 7_500);
        assert_eq!(Diskon::Nominal(99_000).nilai(51_000), 51_000, "diskon dibatasi subtotal");
        assert_eq!(Diskon::Persen(150).nilai(51_000), 51_000, "persen di atas 100 dibatasi");
        assert_eq!(Diskon::Tidak.nilai(51_000), 0);
    }

    #[test]
    fn ppn_sebelas_persen_dibulatkan_ke_rupiah() {
        assert_eq!(ppn_dari(45_900, TARIF_PPN_BPS), 5_049);
        assert_eq!(ppn_dari(10_000, TARIF_PPN_BPS), 1_100);
        assert_eq!(ppn_dari(0, TARIF_PPN_BPS), 0);
        // 12.345 * 11% = 1.357,95 -> dibulatkan ke atas
        assert_eq!(ppn_dari(12_345, TARIF_PPN_BPS), 1_358);
    }

    #[test]
    fn total_keranjang_dengan_diskon_dan_pembulatan() {
        let ringkasan = hitung_ringkasan(51_000, Diskon::Persen(10), TARIF_PPN_BPS, 100);
        assert_eq!(ringkasan.subtotal, 51_000);
        assert_eq!(ringkasan.diskon, 5_100);
        assert_eq!(ringkasan.dpp, 45_900);
        assert_eq!(ringkasan.ppn, 5_049);
        assert_eq!(ringkasan.pembulatan, 51);
        assert_eq!(ringkasan.total, 51_000);
        assert_eq!(ringkasan.total % 100, 0);
    }

    #[test]
    fn tanpa_pembulatan_total_persis() {
        let ringkasan = hitung_ringkasan(51_000, Diskon::Persen(10), TARIF_PPN_BPS, 0);
        assert_eq!(ringkasan.pembulatan, 0);
        assert_eq!(ringkasan.total, 50_949);
    }

    // --- pembayaran ------------------------------------------------------------

    #[test]
    fn tunai_kurang_ditolak() {
        let salah = proses_bayar(51_000, Metode::Tunai, 50_000).unwrap_err();
        assert_eq!(salah, KasirError::UangKurang { total: 51_000, dibayar: 50_000 });
    }

    #[test]
    fn tunai_menghitung_kembalian() {
        let bayar = proses_bayar(51_000, Metode::Tunai, 100_000).unwrap();
        assert_eq!(bayar.kembali, 49_000);
        assert_eq!(bayar.dibayar, 100_000);
    }

    #[test]
    fn non_tunai_selalu_pas() {
        for metode in [Metode::Kartu, Metode::Qris] {
            let bayar = proses_bayar(51_000, metode, 0).unwrap();
            assert_eq!(bayar.dibayar, 51_000);
            assert_eq!(bayar.kembali, 0);
        }
    }

    #[test]
    fn saran_tunai_selalu_cukup() {
        let saran = saran_tunai(50_949);
        assert_eq!(saran[0], 50_949);
        assert!(saran.iter().all(|n| *n >= 50_949));
        assert!(saran.contains(&55_000));
        assert!(saran.contains(&100_000));
    }


    #[test]
    fn parse_uang_berbagai_format() {
        for teks in ["50000", "50.000", "Rp 50.000", "rp50000", "50rb", "50Rb", "50k", " 50.000 "] {
            assert_eq!(parse_uang(teks), Some(50_000), "format {:?}", teks);
        }
        assert_eq!(parse_uang("100.000"), Some(100_000));
        assert_eq!(parse_uang("0"), Some(0));
        for teks in ["", "abc", "rb", "12a", "-5000"] {
            assert_eq!(parse_uang(teks), None, "format {:?}", teks);
        }
    }

    // --- format & waktu --------------------------------------------------------

    #[test]
    fn format_rupiah_memakai_titik() {
        assert_eq!(format_angka(0), "0");
        assert_eq!(format_angka(500), "500");
        assert_eq!(format_angka(5_000), "5.000");
        assert_eq!(format_angka(1_234_567), "1.234.567");
        assert_eq!(rp(51_000), "51.000");
    }

    #[test]
    fn waktu_epoch_nol_dan_zona_wib() {
        let w = pecah_waktu(0, 0);
        assert_eq!((w.tahun, w.bulan, w.hari, w.jam), (1970, 1, 1, 0));
        assert_eq!(tanggal_jam(0, 0), "01/01/1970 00:00");

        // 2026-12-23 01:31 UTC = 08:31 WIB
        assert_eq!(tanggal_iso(1_797_989_460, 420), "2026-12-23");
        assert_eq!(tanggal_jam(1_797_989_460, 420), "23/12/2026 08:31");
        // offset negatif tetap benar
        assert_eq!(tanggal_jam(1_797_989_460, -300), "22/12/2026 20:31");
    }

    #[test]
    fn nomor_transaksi_berurutan_per_hari() {
        assert_eq!(nomor_transaksi("2026-12-23", 1), "TRX-20261223-0001");
        let rekap = vec![
            BarisRekap { nomor: "TRX-20261223-0001".into(), tanggal: "2026-12-23".into(), metode: Metode::Tunai, total: 1, diskon: 0, ppn: 0 },
            BarisRekap { nomor: "TRX-20261222-0009".into(), tanggal: "2026-12-22".into(), metode: Metode::Qris, total: 1, diskon: 0, ppn: 0 },
        ];
        assert_eq!(urut_transaksi_berikutnya(&rekap, "2026-12-23"), 2);
        assert_eq!(urut_transaksi_berikutnya(&rekap, "2026-12-24"), 1);
    }

    // --- struk -----------------------------------------------------------------

    #[test]
    fn struk_selebar_empat_puluh_karakter() {
        let ringkasan = hitung_ringkasan(51_000, Diskon::Persen(10), TARIF_PPN_BPS, 100);
        let pembayaran = proses_bayar(ringkasan.total, Metode::Tunai, 100_000).unwrap();
        let teks = struk(&Toko::default_toko(), &transaksi_contoh(ringkasan, pembayaran), 420, 40);

        for baris in teks.lines() {
            assert!(lebar_teks(baris) <= 40, "baris terlalu lebar: {:?}", baris);
        }
        assert!(teks.contains("KOPI SENJA"));
        assert!(teks.contains("TRX-20261223-0001"));
        assert!(teks.contains("23/12/2026 08:31"));
        assert!(teks.contains("Kopi Susu"));
        assert!(teks.contains("2 x 18.000"));
        assert!(teks.contains("Diskon 10%"));
        assert!(teks.contains("-5.100"));
        assert!(teks.contains("5.049"));
        assert!(teks.contains("51.000"));
        assert!(teks.contains("Kembali"));
        assert!(teks.contains("49.000"));
        assert!(teks.trim_end().ends_with("tidak dapat ditukar"));
    }

    #[test]
    fn kiri_kanan_menjaga_lebar() {
        assert_eq!(kiri_kanan("Total", "51.000", 20), "Total         51.000");
        assert_eq!(lebar_teks(&kiri_kanan("Total", "51.000", 20)), 20);
        let panjang = kiri_kanan("Nama produk yang sangat panjang sekali", "999.999", 40);
        assert_eq!(lebar_teks(&panjang), 40);
        assert!(panjang.ends_with("999.999"));
    }

    // --- CSV -------------------------------------------------------------------

    #[test]
    fn csv_produk_bolak_balik() {
        let katalog = katalog_contoh();
        let teks = format_produk_csv(&katalog.produk);
        let hasil = parse_produk_csv(&teks).unwrap();
        assert_eq!(hasil, katalog.produk);
    }

    #[test]
    fn csv_rekap_dan_item_bolak_balik() {
        let rekap = BarisRekap {
            nomor: "TRX-20261223-0001".into(),
            tanggal: "2026-12-23".into(),
            metode: Metode::Qris,
            total: 51_000,
            diskon: 5_100,
            ppn: 5_049,
        };
        assert_eq!(parse_rekap_csv(&format_rekap_csv(&rekap)).unwrap(), rekap);

        let item = BarisItem {
            nomor: "TRX-20261223-0001".into(),
            kode: "K01".into(),
            nama: "Kopi Susu".into(),
            qty: 2,
            subtotal: 36_000,
        };
        assert_eq!(parse_item_csv(&format_item_csv(&item)).unwrap(), item);
    }

    #[test]
    fn csv_rusak_memberi_pesan_jelas() {
        assert!(parse_produk_csv("kode;nama;harga;stok\nK01;Kopi;mahal;5\n").is_err());
        assert!(parse_rekap_csv("nomor;tanggal;metode;total;diskon;ppn").is_err());
        assert!(parse_item_csv("ringkas;saja").is_err());
    }

    // --- laporan ---------------------------------------------------------------

    #[test]
    fn laporan_harian_menjumlahkan_omzet_dan_terlaris() {
        let rekap = vec![
            BarisRekap { nomor: "TRX-20261223-0001".into(), tanggal: "2026-12-23".into(), metode: Metode::Tunai, total: 51_000, diskon: 5_100, ppn: 5_049 },
            BarisRekap { nomor: "TRX-20261223-0002".into(), tanggal: "2026-12-23".into(), metode: Metode::Qris, total: 23_000, diskon: 0, ppn: 2_280 },
            BarisRekap { nomor: "TRX-20261222-0001".into(), tanggal: "2026-12-22".into(), metode: Metode::Kartu, total: 99_000, diskon: 0, ppn: 0 },
        ];
        let item = vec![
            BarisItem { nomor: "TRX-20261223-0001".into(), kode: "K01".into(), nama: "Kopi Susu".into(), qty: 2, subtotal: 36_000 },
            BarisItem { nomor: "TRX-20261223-0001".into(), kode: "M01".into(), nama: "Roti Bakar".into(), qty: 1, subtotal: 15_000 },
            BarisItem { nomor: "TRX-20261223-0002".into(), kode: "K01".into(), nama: "Kopi Susu".into(), qty: 3, subtotal: 54_000 },
            BarisItem { nomor: "TRX-20261222-0001".into(), kode: "X99".into(), nama: "Lain".into(), qty: 9, subtotal: 99_000 },
        ];

        let lap = laporan_harian("2026-12-23", &rekap, &item);
        assert_eq!(lap.jumlah_transaksi, 2);
        assert_eq!(lap.omzet, 74_000);
        assert_eq!(lap.total_diskon, 5_100);
        assert_eq!(lap.total_ppn, 7_329);
        assert_eq!(lap.item_terjual, 6);
        assert_eq!((lap.tunai, lap.kartu, lap.qris), (1, 0, 1));
        assert_eq!(lap.terlaris[0], ("K01".to_string(), 5, 90_000));
        assert_eq!(lap.terlaris[1], ("M01".to_string(), 1, 15_000));
        assert_eq!(lap.terlaris.len(), 2, "transaksi hari lain tidak boleh ikut");
    }

    #[test]
    fn laporan_hari_tanpa_transaksi() {
        let lap = laporan_harian("2026-01-01", &[], &[]);
        assert_eq!(lap.jumlah_transaksi, 0);
        assert_eq!(lap.omzet, 0);
        assert!(lap.terlaris.is_empty());
    }

    // --- stok ------------------------------------------------------------------

    #[test]
    fn stok_berkurang_setelah_transaksi() {
        let mut katalog = katalog_contoh();
        katalog.kurangi_stok("K01", 4).unwrap();
        assert_eq!(katalog.cari("K01").unwrap().stok, 6);
        assert!(katalog.kurangi_stok("K01", 7).is_err());
        assert_eq!(katalog.cari("K01").unwrap().stok, 6, "stok tidak berubah saat gagal");
        katalog.tambah_stok("K01", 5).unwrap();
        assert_eq!(katalog.cari("K01").unwrap().stok, 11);
    }
}
