//! Antarmuka kasir berbasis terminal: menu, input, dan penyimpanan berkas.
//! Seluruh logika bisnis ada di modul `inti`; berkas ini hanya menangani IO.

use std::env;
use std::fs;
use std::io::{self, BufRead, Write};
use std::path::{Path, PathBuf};
use std::process;
use std::time::{SystemTime, UNIX_EPOCH};

mod inti;

use inti::{
    format_item_csv, format_produk_csv, format_rekap_csv, laporan_harian, nomor_transaksi,
    parse_item_csv, parse_produk_csv, parse_rekap_csv, parse_uang, proses_bayar, rp, saran_tunai, struk,
    tanggal_iso, urut_rekap_terbaru, urut_transaksi_berikutnya, BarisItem, BarisRekap, Diskon,
    KasirError, Keranjang, Katalog, Metode, Pembayaran, Ringkasan, Toko, Transaksi, HEADER_ITEM,
    HEADER_REKAP, TARIF_PPN_BPS,
};

const LEBAR_STRUK: usize = 40;

// ---------------------------------------------------------------------------
// Konfigurasi
// ---------------------------------------------------------------------------

struct Konfig {
    dir_data: PathBuf,
    toko: Toko,
    nama_kasir: String,
    tarif_ppn_bps: u32,
    bulat_ke: u64,
    offset_menit: i32,
}

fn env_atau(kunci: &str, bawaan: &str) -> String {
    env::var(kunci).unwrap_or_else(|_| bawaan.to_string())
}

fn env_angka<T: std::str::FromStr>(kunci: &str, bawaan: T) -> T {
    env::var(kunci).ok().and_then(|v| v.trim().parse().ok()).unwrap_or(bawaan)
}

impl Konfig {
    fn muat() -> Konfig {
        Konfig {
            dir_data: PathBuf::from(env_atau("KASIR_DATA", "data")),
            toko: Toko {
                nama: env_atau("KASIR_TOKO", &Toko::default_toko().nama),
                alamat: env_atau("KASIR_ALAMAT", &Toko::default_toko().alamat),
                telepon: env_atau("KASIR_TELEPON", &Toko::default_toko().telepon),
            },
            nama_kasir: env_atau("KASIR_NAMA", "Kasir 1"),
            tarif_ppn_bps: env_angka("KASIR_PPN_BPS", TARIF_PPN_BPS),
            bulat_ke: env_angka("KASIR_BULAT_KE", 100u64),
            offset_menit: env_angka("KASIR_TZ_OFFSET", 420i32),
        }
    }

    fn sekarang(&self) -> i64 {
        if let Ok(nilai) = env::var("KASIR_NOW") {
            if let Ok(detik) = nilai.trim().parse::<i64>() {
                return detik;
            }
        }
        match SystemTime::now().duration_since(UNIX_EPOCH) {
            Ok(d) => d.as_secs() as i64,
            Err(_) => 0,
        }
    }
}

// ---------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------

struct Input {
    lines: io::Lines<io::StdinLock<'static>>,
}

impl Input {
    fn new() -> Input {
        Input { lines: io::stdin().lock().lines() }
    }

    fn baris(&mut self) -> Option<String> {
        match self.lines.next() {
            Some(Ok(l)) => Some(l.trim().to_string()),
            _ => None,
        }
    }

    fn tanya(&mut self, prompt: &str) -> Option<String> {
        print!("{}", prompt);
        let _ = io::stdout().flush();
        self.baris()
    }
}

// ---------------------------------------------------------------------------
// Penyimpanan
// ---------------------------------------------------------------------------

fn baca_teks(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn baca_produk(dir: &Path) -> Result<Katalog, KasirError> {
    let path = dir.join("produk.csv");
    match baca_teks(&path) {
        Some(teks) => Ok(Katalog::baru(parse_produk_csv(&teks)?)),
        None => Err(KasirError::FormatData(format!("berkas {} tidak ditemukan", path.display()))),
    }
}

fn simpan_produk(dir: &Path, katalog: &Katalog) -> io::Result<()> {
    fs::write(dir.join("produk.csv"), format_produk_csv(&katalog.produk))
}

fn baca_rekap(dir: &Path) -> Vec<BarisRekap> {
    let mut hasil = Vec::new();
    if let Some(teks) = baca_teks(&dir.join("penjualan.csv")) {
        for baris in teks.lines().skip(1) {
            if baris.trim().is_empty() {
                continue;
            }
            if let Ok(b) = parse_rekap_csv(baris) {
                hasil.push(b);
            }
        }
    }
    hasil
}

fn baca_item(dir: &Path) -> Vec<BarisItem> {
    let mut hasil = Vec::new();
    if let Some(teks) = baca_teks(&dir.join("penjualan_item.csv")) {
        for baris in teks.lines().skip(1) {
            if baris.trim().is_empty() {
                continue;
            }
            if let Ok(b) = parse_item_csv(baris) {
                hasil.push(b);
            }
        }
    }
    hasil
}

fn tambah_ke_berkas(path: &Path, isi: &str) -> io::Result<()> {
    let mut f = fs::OpenOptions::new().create(true).append(true).open(path)?;
    writeln!(f, "{}", isi)
}

/// Berkas CSV dibuat lebih dulu beserta baris judulnya, lalu ditambahi per transaksi.
fn pastikan_header(path: &Path, header: &str) -> io::Result<()> {
    if !path.exists() {
        fs::write(path, format!("{}\n", header))?;
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Sesi kasir
// ---------------------------------------------------------------------------

struct Sesi {
    konfig: Konfig,
    katalog: Katalog,
    keranjang: Keranjang,
    rekap: Vec<BarisRekap>,
    item: Vec<BarisItem>,
}

impl Sesi {
    fn muat(konfig: Konfig) -> Result<Sesi, String> {
        fs::create_dir_all(&konfig.dir_data)
            .map_err(|e| format!("gagal membuat folder data: {}", e))?;
        let katalog = match baca_produk(&konfig.dir_data) {
            Ok(k) if !k.produk.is_empty() => k,
            _ => {
                let katalog = Katalog::katalog_awal();
                simpan_produk(&konfig.dir_data, &katalog)
                    .map_err(|e| format!("gagal menulis katalog awal: {}", e))?;
                katalog
            }
        };
        let rekap = baca_rekap(&konfig.dir_data);
        let item = baca_item(&konfig.dir_data);
        Ok(Sesi { konfig, katalog, keranjang: Keranjang::baru(), rekap, item })
    }

    fn ringkasan(&self) -> Ringkasan {
        self.keranjang.ringkasan(self.konfig.tarif_ppn_bps, self.konfig.bulat_ke)
    }

    fn tampilkan_menu(&self) {
        println!();
        println!("=== {} · KASIR ===", self.konfig.toko.nama);
        for (kiri, kanan) in [
            ("1. Lihat katalog", "6. Atur diskon"),
            ("2. Tambah item ke keranjang", "7. Bayar & cetak struk"),
            ("3. Ubah jumlah item", "8. Laporan hari ini"),
            ("4. Hapus item", "9. Riwayat transaksi"),
            ("5. Lihat keranjang", "0. Keluar"),
            ("s. Tambah stok produk", ""),
        ] {
            println!("{:<29}{}", kiri, kanan);
        }
        if !self.keranjang.kosong() {
            let r = self.ringkasan();
            println!(
                "-- keranjang: {} item, total sementara {} --",
                self.keranjang.jumlah_item(),
                rp(r.total)
            );
        }
    }

    fn katalog_tampil(&self) {
        println!();
        println!("{:<6}{:<26}{:>12}{:>6}", "KODE", "NAMA", "HARGA", "STOK");
        println!("{}", "-".repeat(50));
        for p in &self.katalog.produk {
            println!("{:<6}{:<26}{:>12}{:>6}", p.kode, p.nama, rp(p.harga), p.stok);
        }
    }

    fn tambah_item(&mut self, input: &mut Input) -> bool {
        let Some(kode) = input.tanya("Kode produk: ") else { return false };
        let produk = match self.katalog.cari(&kode) {
            Some(p) => p.clone(),
            None => {
                println!("Produk '{}' tidak ada. Lihat menu 1 untuk daftar kode.", kode);
                return true;
            }
        };
        let qty = match input.tanya(&format!("Jumlah {} [{}, stok {}] (Enter=1): ", produk.nama, rp(produk.harga), produk.stok)) {
            Some(teks) if teks.is_empty() => 1,
            Some(teks) => match teks.parse::<u32>() {
                Ok(n) => n,
                Err(_) => {
                    println!("Jumlah tidak valid.");
                    return true;
                }
            },
            None => return false,
        };
        match self.keranjang.tambah(&produk, qty) {
            Ok(()) => println!("+ {} x {} = {}", qty, produk.nama, rp(produk.harga * qty as u64)),
            Err(e) => println!("Gagal: {}", e),
        }
        true
    }

    fn tambah_stok(&mut self, input: &mut Input) -> bool {
        let Some(kode) = input.tanya("Kode produk: ") else { return false };
        let Some(teks) = input.tanya("Jumlah stok masuk: ") else { return false };
        let qty = match teks.parse::<u32>() {
            Ok(n) if n > 0 => n,
            _ => {
                println!("Jumlah tidak valid.");
                return true;
            }
        };
        match self.katalog.tambah_stok(&kode, qty) {
            Ok(()) => {
                let stok = self.katalog.cari(&kode).map(|p| p.stok).unwrap_or(0);
                match simpan_produk(&self.konfig.dir_data, &self.katalog) {
                    Ok(()) => println!("Stok {} kini {}.", kode.to_uppercase(), stok),
                    Err(e) => println!("Stok diperbarui di memori, gagal menulis berkas: {}", e),
                }
            }
            Err(e) => println!("Gagal: {}", e),
        }
        true
    }

    fn ubah_qty(&mut self, input: &mut Input) -> bool {
        if self.keranjang.kosong() {
            println!("Keranjang masih kosong.");
            return true;
        }
        let Some(kode) = input.tanya("Kode produk yang diubah: ") else { return false };
        let Some(qty_teks) = input.tanya("Jumlah baru (0 = hapus): ") else { return false };
        let qty = match qty_teks.parse::<u32>() {
            Ok(n) => n,
            Err(_) => {
                println!("Jumlah tidak valid.");
                return true;
            }
        };
        match self.keranjang.ubah_qty(&self.katalog, &kode, qty) {
            Ok(()) => println!("Keranjang diperbarui."),
            Err(e) => println!("Gagal: {}", e),
        }
        true
    }

    fn hapus_item(&mut self, input: &mut Input) -> bool {
        let Some(kode) = input.tanya("Kode produk yang dihapus: ") else { return false };
        if self.keranjang.hapus(&kode) {
            println!("Item dihapus dari keranjang.");
        } else {
            println!("Item tidak ada di keranjang.");
        }
        true
    }

    fn lihat_keranjang(&self) {
        if self.keranjang.kosong() {
            println!("Keranjang masih kosong.");
            return;
        }
        println!();
        for b in &self.keranjang.baris {
            println!("{:<30}{:>12}", format!("{}  ({}x)", b.nama, b.qty), rp(b.subtotal()));
        }
        let r = self.ringkasan();
        println!("{}", "-".repeat(42));
        println!("{:<30}{:>12}", "Subtotal", rp(r.subtotal));
        if r.diskon > 0 {
            println!("{:<30}{:>12}", format!("Diskon {}", self.keranjang.diskon.label()), format!("-{}", rp(r.diskon)));
        }
        println!("{:<30}{:>12}", "DPP", rp(r.dpp));
        println!("{:<30}{:>12}", "PPN", rp(r.ppn));
        if r.pembulatan > 0 {
            println!("{:<30}{:>12}", "Pembulatan", rp(r.pembulatan));
        }
        println!("{:<30}{:>12}", "TOTAL", rp(r.total));
    }

    fn atur_diskon(&mut self, input: &mut Input) -> bool {
        println!("Jenis diskon: 1) persen  2) nominal  3) hapus diskon");
        let Some(jenis) = input.tanya("Pilih (Enter=3): ") else { return false };
        let diskon = match jenis.as_str() {
            "1" => {
                let Some(teks) = input.tanya("Diskon persen (1-100): ") else { return false };
                match teks.parse::<u32>() {
                    Ok(p) if p <= 100 => Diskon::Persen(p),
                    _ => {
                        println!("Persen tidak valid.");
                        return true;
                    }
                }
            }
            "2" => {
                let Some(teks) = input.tanya("Diskon nominal (Rp): ") else { return false };
                match parse_uang(&teks) {
                    Some(n) => Diskon::Nominal(n),
                    None => {
                        println!("Nominal tidak valid.");
                        return true;
                    }
                }
            }
            _ => Diskon::Tidak,
        };
        self.keranjang.diskon = diskon;
        println!("Diskon diset: {}", diskon.label());
        true
    }

    fn bayar(&mut self, input: &mut Input) -> bool {
        if let Err(e) = self.keranjang.pastikan_terisi() {
            println!("Tidak ada yang bisa dibayar: {}.", e);
            return true;
        }
        let ringkasan = self.ringkasan();
        println!();
        println!("{:<30}{:>12}", "Total tagihan", rp(ringkasan.total));
        println!("Saran tunai: {}", saran_tunai(ringkasan.total).iter().map(|n| rp(*n)).collect::<Vec<_>>().join(" | "));

        let Some(metode_teks) = input.tanya("Metode bayar (tunai/kartu/qris, Enter=tunai): ") else { return false };
        let metode = if metode_teks.is_empty() {
            Metode::Tunai
        } else {
            match Metode::dari_str(&metode_teks) {
                Some(m) => m,
                None => {
                    println!("Metode tidak dikenal.");
                    return true;
                }
            }
        };

        let dibayar = if metode == Metode::Tunai {
            let Some(teks) = input.tanya("Uang diterima: ") else { return false };
            match parse_uang(&teks) {
                Some(n) => n,
                None => {
                    println!("Nominal tidak valid.");
                    return true;
                }
            }
        } else {
            ringkasan.total
        };

        let pembayaran: Pembayaran = match proses_bayar(ringkasan.total, metode, dibayar) {
            Ok(p) => p,
            Err(e) => {
                println!("Pembayaran gagal: {}", e);
                return true;
            }
        };

        let epoch = self.konfig.sekarang();
        let tanggal = tanggal_iso(epoch, self.konfig.offset_menit);
        let urut = urut_transaksi_berikutnya(&self.rekap, &tanggal);
        let transaksi = Transaksi {
            nomor: nomor_transaksi(&tanggal, urut),
            epoch_detik: epoch,
            kasir: self.konfig.nama_kasir.clone(),
            baris: self.keranjang.baris.clone(),
            diskon_label: self.keranjang.diskon.label(),
            ringkasan,
            pembayaran,
        };

        println!();
        let teks_struk = struk(&self.konfig.toko, &transaksi, self.konfig.offset_menit, LEBAR_STRUK);
        print!("{}", teks_struk);

        self.selesaikan(transaksi, teks_struk);
        true
    }

    /// Menyimpan transaksi: berkas struk, rekap, item, dan pengurangan stok.
    fn selesaikan(&mut self, transaksi: Transaksi, teks_struk: String) {
        let dir = self.konfig.dir_data.clone();
        let _ = fs::create_dir_all(dir.join("struk"));
        if let Err(e) = fs::write(dir.join("struk").join(format!("{}.txt", transaksi.nomor)), teks_struk) {
            println!("Peringatan: gagal menulis berkas struk ({})", e);
        }

        let rekap = BarisRekap {
            nomor: transaksi.nomor.clone(),
            tanggal: tanggal_iso(transaksi.epoch_detik, self.konfig.offset_menit),
            metode: transaksi.pembayaran.metode,
            total: transaksi.ringkasan.total,
            diskon: transaksi.ringkasan.diskon,
            ppn: transaksi.ringkasan.ppn,
        };
        let _ = pastikan_header(&dir.join("penjualan.csv"), HEADER_REKAP);
        if let Err(e) = tambah_ke_berkas(&dir.join("penjualan.csv"), &format_rekap_csv(&rekap)) {
            println!("Peringatan: gagal menyimpan rekap ({})", e);
        }

        let _ = pastikan_header(&dir.join("penjualan_item.csv"), HEADER_ITEM);
        for baris in &transaksi.baris {
            let item = BarisItem {
                nomor: transaksi.nomor.clone(),
                kode: baris.kode.clone(),
                nama: baris.nama.clone(),
                qty: baris.qty,
                subtotal: baris.subtotal(),
            };
            let _ = tambah_ke_berkas(&dir.join("penjualan_item.csv"), &format_item_csv(&item));
            self.item.push(item);
        }
        self.rekap.push(rekap);

        for baris in &transaksi.baris {
            if let Err(e) = self.katalog.kurangi_stok(&baris.kode, baris.qty) {
                println!("Peringatan stok: {}", e);
            }
        }
        if let Err(e) = simpan_produk(&dir, &self.katalog) {
            println!("Peringatan: gagal memperbarui stok ({})", e);
        }

        println!("Transaksi {} tersimpan. Stok diperbarui.", transaksi.nomor);
        self.keranjang.kosongkan();
    }

    fn laporan(&self) {
        let epoch = self.konfig.sekarang();
        let hari_ini = tanggal_iso(epoch, self.konfig.offset_menit);
        let lap = laporan_harian(&hari_ini, &self.rekap, &self.item);
        println!();
        println!("=== LAPORAN {} ===", lap.tanggal);
        println!("{:<26}{:>14}", "Jumlah transaksi", lap.jumlah_transaksi);
        println!("{:<26}{:>14}", "Omzet", rp(lap.omzet));
        println!("{:<26}{:>14}", "Total diskon", rp(lap.total_diskon));
        println!("{:<26}{:>14}", "Total PPN", rp(lap.total_ppn));
        println!("{:<26}{:>14}", "Item terjual", lap.item_terjual);
        println!(
            "{:<26}{:>14}",
            "Metode (tunai/kartu/qris)",
            format!("{}/{}/{}", lap.tunai, lap.kartu, lap.qris)
        );
        if lap.terlaris.is_empty() {
            println!("Belum ada penjualan hari ini.");
        } else {
            println!();
            println!("Produk terlaris:");
            for (i, (kode, qty, nilai)) in lap.terlaris.iter().enumerate() {
                println!("  {}. {:<10} {:>4} pcs{:>14}", i + 1, kode, qty, rp(*nilai));
            }
        }
        println!();
        println!("Tanggal laporan mengikuti jam sistem; KASIR_NOW bisa dipakai untuk simulasi.");
    }

    fn riwayat(&self) {
        if self.rekap.is_empty() {
            println!("Belum ada transaksi tersimpan.");
            return;
        }
        let mut salinan = self.rekap.clone();
        urut_rekap_terbaru(&mut salinan);
        println!();
        println!("{:<22}{:<12}{:<8}{:>12}", "NOMOR", "TANGGAL", "METODE", "TOTAL");
        println!("{}", "-".repeat(54));
        for b in salinan.iter().take(15) {
            println!("{:<22}{:<12}{:<8}{:>12}", b.nomor, b.tanggal, b.metode.label(), rp(b.total));
        }
        let total: u64 = salinan.iter().map(|b| b.total).sum();
        println!("{}", "-".repeat(54));
        println!("{:<42}{:>12}", format!("{} transaksi", salinan.len()), rp(total));
    }
}

// ---------------------------------------------------------------------------
// Alur utama
// ---------------------------------------------------------------------------

fn jalankan() -> i32 {
    let konfig = Konfig::muat();
    let mut sesi = match Sesi::muat(konfig) {
        Ok(s) => s,
        Err(pesan) => {
            eprintln!("Gagal memulai kasir: {}", pesan);
            return 1;
        }
    };
    let mut input = Input::new();

    loop {
        sesi.tampilkan_menu();
        let Some(pilihan) = input.tanya("Pilih menu: ") else {
            println!();
            break;
        };
        let lanjut = match pilihan.as_str() {
            "1" => {
                sesi.katalog_tampil();
                true
            }
            "2" => sesi.tambah_item(&mut input),
            "3" => sesi.ubah_qty(&mut input),
            "4" => sesi.hapus_item(&mut input),
            "5" => {
                sesi.lihat_keranjang();
                true
            }
            "s" | "stok" => sesi.tambah_stok(&mut input),
            "6" => sesi.atur_diskon(&mut input),
            "7" => sesi.bayar(&mut input),
            "8" => {
                sesi.laporan();
                true
            }
            "9" => {
                sesi.riwayat();
                true
            }
            "0" | "q" | "keluar" => false,
            "" => true,
            lain => {
                println!("Menu '{}' tidak dikenal.", lain);
                true
            }
        };
        if !lanjut {
            println!("Terima kasih. Sampai jumpa!");
            break;
        }
    }
    0
}

fn main() {
    process::exit(jalankan());
}
