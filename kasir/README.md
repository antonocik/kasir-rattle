# Aplikasi Kasir (Point of Sale)

Aplikasi kasir berbasis terminal yang ditulis dalam **Rattle dialect Rust**
(bahasa Rattle dari Anthropic, `github.com/anthropics/rattle`, Apache-2.0).

## Fitur

- Katalog produk dengan kode, harga, dan stok
- Keranjang: tambah, ubah jumlah, hapus, gabung item yang sama
- Diskon persen atau nominal (dibatasi subtotal)
- PPN 11% (basis poin, bisa diubah) dan pembulatan ke kelipatan 100
- Pembayaran tunai (dengan kembalian), kartu, atau QRIS
- Struk 40 kolom dengan nomor transaksi berurutan per hari
- Penyimpanan transaksi ke CSV + arsip struk per transaksi
- Laporan harian: omzet, diskon, PPN, jumlah item, sebaran metode bayar, produk terlaris
- Tambah stok (restock) dan pengurangan stok otomatis setelah pembayaran

## Menjalankan

```bash
cd kasir
cargo run --release
```

Lalu ikuti menu. Contoh alur: `1` lihat katalog, `2` tambah item (`K01`, jumlah `2`),
`6` diskon 10%, `7` bayar tunai `100rb`, `8` laporan.

Berkas yang dipakai (folder `data/`):

| Berkas | Isi |
|---|---|
| `produk.csv` | katalog: `kode;nama;harga;stok` |
| `penjualan.csv` | rekap transaksi: `nomor;tanggal;metode;total;diskon;ppn` |
| `penjualan_item.csv` | rincian item per transaksi |
| `struk/TRX-*.txt` | salinan struk tiap transaksi |

Konfigurasi lewat variabel lingkungan:

| Variabel | Bawaan | Keterangan |
|---|---|---|
| `KASIR_DATA` | `data` | folder data |
| `KASIR_TOKO`, `KASIR_ALAMAT`, `KASIR_TELEPON` | Kopi Senja, Jl. Merdeka No. 12 Bandung | identitas di struk |
| `KASIR_NAMA` | `Kasir 1` | nama kasir di struk |
| `KASIR_PPN_BPS` | `1100` | tarif PPN dalam basis poin (1100 = 11%) |
| `KASIR_BULAT_KE` | `100` | pembulatan total; `0` = tanpa pembulatan |
| `KASIR_TZ_OFFSET` | `420` | offset zona waktu dalam menit (420 = WIB) |
| `KASIR_NOW` | jam sistem | epoch detik tetap, untuk simulasi/demo |

## Tes

```bash
cargo test
```

27 tes mencakup penggabungan item, batas stok, diskon, pembulatan PPN, kembalian,
format struk, konversi waktu, codec CSV, dan agregasi laporan.

## Struktur

```
kasir/
  BUILD.bazel     target rattle_binary
  Cargo.toml      untuk menjalankan/menguji dengan rustc
  src/main.rs     crate root: menu, input, penyimpanan berkas
  src/inti.rs     domain murni: katalog, keranjang, total, struk, laporan (+ tes)
  data/produk.csv katalog awal
```

`src/inti.rs` tidak melakukan IO sama sekali. Itu disengaja: fungsi murni bisa
diberi kontrak dan dibuktikan, sedangkan `main.rs` yang ber-IO tidak.

## Status terhadap compiler Rattle

Berkas `.rs` adalah **dialect Rust** milik Rattle: kode aman tanpa kontrak,
perilaku runtime mengikuti Rust (overflow dan indeks salah panic). Kode di sini
sengaja dibatasi pada fitur yang dipakai contoh resmi repo (`Vec`, `String`,
`format!`, `println!`, iterasi, closure sederhana) dan tidak memakai yang tidak
ada di Rattle: `static mut`, `union`, prosedur makro, build script, atau crate
eksternal.

Yang **belum** dilakukan: build dengan compiler Rattle itu sendiri. Bootstrap
compiler-nya menuntut machine x86-64 Linux dengan AVX2, RAM 32 GiB, dan waktu
4–6 jam; mesin pengembangan ini hanya punya 15 GiB. Karena itu verifikasi yang
sudah dijalankan adalah `cargo build` dan `cargo test` (Rust 1.85), bukan
verdict Rattle.

Untuk membangunnya dengan Rattle:

```bash
# 1. Bootstrap compiler Rattle sesuai rattle/docs (butuh 32 GiB RAM)
# 2. Dari root repo rattle:
bazel build //kasir:kasir
```

Untuk naik dari "safe" ke "terbukti benar", langkah berikutnya: pindahkan isi
`src/inti.rs` ke `src/inti.rt` dengan `#![dialect(Rust)]` atau ke Rattle biasa,
lalu ubah fungsi uang menjadi `#[total]` dengan klausa `requires`/`ensures`
(misalnya `ensures { result ≡ ... }` untuk `hitung_ringkasan`), menaruh definisi
bantu di `specs/` dan pembuktiannya di `proofs/`.
