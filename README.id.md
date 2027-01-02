<p align="center"><img src="assets/logo.svg" alt="WinRust" width="120"></p>

<h1 align="center">WinRust</h1>

<p align="center"><b>Windows Anda, tanpa pembengkakan.</b><br>Taskbar, File Explorer, pencarian file dan Task Manager dibangun ulang dalam Rust: asli, kecil dan cepat.</p>

<p align="center">
  <a href="https://github.com/HuhDept/WinRust/releases/latest"><img src="https://img.shields.io/github/v/release/HuhDept/WinRust?style=for-the-badge&logo=github&label=release&color=B7410E" alt="Latest release"></a>
  <a href="https://github.com/HuhDept/WinRust/releases"><img src="https://img.shields.io/github/downloads/HuhDept/WinRust/total?style=for-the-badge&label=downloads&color=0078D4" alt="Downloads"></a>
  <a href="https://trendshift.io/repositories/364300?utm_source=trendshift-badge&amp;utm_medium=badge&amp;utm_campaign=badge-trendshift-364300"><picture><source media="(prefers-color-scheme: dark)" srcset="https://trendshift.io/api/badge/trendshift/repositories/364300/daily?language=Rust&amp;theme=dark"><img src="https://trendshift.io/api/badge/trendshift/repositories/364300/daily?language=Rust" alt="WinRust | Trendshift" width="127" height="28"></picture></a>
  <a href="https://github.com/HuhDept/WinRust/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/HuhDept/WinRust/build.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=build" alt="Build"></a>
  <a href="https://discord.gg/5H4r7kBsxP"><img src="https://img.shields.io/badge/Discord-join-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Discord"></a>
</p>
<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D4?style=flat-square" alt="Windows 10 | 11 x64">
  <img src="https://img.shields.io/badge/made%20with-Rust-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/no-.NET%20%C2%B7%20Electron-6E5494?style=flat-square" alt="No .NET, no Electron">
  <img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-555?style=flat-square" alt="License">
  <a href="https://github.com/HuhDept/WinRust/stargazers"><img src="https://img.shields.io/github/stars/HuhDept/WinRust?style=flat-square&logo=github&color=E3B341" alt="Stars"></a>
</p>

<p align="center">
  <a href="https://github.com/HuhDept/WinRust/releases/latest"><b>Unduh WinRust.exe</b></a> ·
  <a href="#instal">Instal</a> ·
  <a href="#yang-diinstal">Isi apa</a> ·
  <a href="#benchmark">Benchmark</a> ·
  <a href="#komunitas">Komunitas</a> ·
  <a href="https://discord.gg/5H4r7kBsxP">Discord</a> ·
  <a href="CODE_SIGNING.md">Kebijakan penandatanganan kode</a>
</p>

<p align="center">English · <b>Bahasa Indonesia</b> · <a href="README.ru.md">Русский</a> · <a href="README.uk.md">Українська</a> · <a href="README.ja.md">日本語</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文（台灣）</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.de.md">Deutsch</a></p>

<p align="center"><img src="docs/screenshots/taskbar.webp" alt="Desktop WinRust gaya Normal: Rust Explorer dan Settings atas wallpaper biru dan orange, dengan taskbar di bawah berisi ikon aplikasi, CPU dan memori" width="100%"></p>

> [!WARNING]
> **Baca dulu.** WinRust mematikan Windows Search, menyembunyikan taskbar, dan bisa memakai Explorer sebagai shell. Executable-nya belum ditandatangani, jadi SmartScreen akan memperingatkan. Instalator mencoba membuat restore point dulu (Windows hanya membuatnya bila System Protection aktif, paling sekali dalam 24 jam), jadi coba di mesin cadangan atau VM dulu.
>
> Unduh hanya dari [GitHub Releases](https://github.com/HuhDept/WinRust/releases); `winrust.com` bukan milik kami.

> [!IMPORTANT]
> **Pemberitahuan pelatihan AI.** Kami tidak mengizinkan Anthropic melakukan pelatihan AI pada WinRust atau apa pun yang kami hasilkan. Ini mencakup kode, docs, issues, pull request dan komentar. Baca pernyataan lengkapnya di [ANTHROPIC-AI-TRAINING-REFUSAL.md](ANTHROPIC-AI-TRAINING-REFUSAL.md).

<details>
<summary><b>Daftar isi</b></summary>

- [Kenapa WinRust](#kenapa-winrust)
- [Lihatnya](#lihatnya)
- [Instal](#instal)
- [Peringatan antivirus](#peringatan-antivirus)
- [Hapus](#hapus)
- [Yang diinstal](#yang-diinstal)
- [Gaya](#gaya)
- [Benchmark](#benchmark)
- [Komunitas](#komunitas)
- [Sejarah bintang](#sejarah-bintang)
- [Kontributor](#kontributor)
- [Untuk developer](#untuk-developer)
- [WinRust Store](#winrust-store)
- [Lisensi](#lisensi)

</details>

## Kenapa WinRust

<p align="center"><b>185×</b> lebih cepat mencari · <b>46 MB</b> memori shell · <b>13</b> gaya · <b>15</b> bahasa</p>

<table>
<tr>
<td width="33%" valign="top"><b>Cepat</b><br>Jendela folder terbuka dalam 60 ms alih-alih 420 ms; pencarian seluruh drive C: memakai 45 ms (<a href="#benchmark">pengukuran</a>).</td>
<td width="33%" valign="top"><b>Ringan</b><br>Seluruh shell memakai 46 MB memori; explorer.exe butuh 366 MB.</td>
<td width="33%" valign="top"><b>Asli</b><br>Aplikasi Win32 kecil: tanpa .NET, tanpa Electron.</td>
</tr>
<tr>
<td width="33%" valign="top"><b>Bisa dibalik</b><br>Setiap nilai disimpan sebelum berubah dan dikembalikan saat uninstall. Satu tombol menghapus semuanya.</td>
<td width="33%" valign="top"><b>Milik Anda</b><br>Tiga belas gaya plus tampilan tersimpan, termasuk dock Liquid Glass Oxid (BETA), warna apa pun, taskbar di tipe mana pun, 15 bahasa.</td>
<td width="33%" valign="top"><b>Bersama</b><br>Bantuan, ide dan setup dalam English dan Russian di <a href="https://discord.gg/5H4r7kBsxP">Discord</a>.</td>
</tr>
</table>

## Lihatnya

<table>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/explorer.webp" alt="Rust Explorer di tema Normal dengan tab, Quick Access, drive dan folder WinRustDemo"><br><sub><b>Rust Explorer</b> · Tab, Quick Access dan folder project yang rapi</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/task-manager.webp" alt="Halaman Performance WinRust Task Manager dengan grafik CPU, memori, disk, Ethernet dan GPU di tema Normal"><br><sub><b>Task Manager</b> · Halaman Performance dengan CPU, memori, disk, Ethernet dan GPU</sub></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/screenshots/settings.webp" alt="Settings WinRust tampilan Overview Display & System dengan navigasi samping dan kartu untuk Display, Sound, Power & storage, Network, Windows Update dan Security"><br><sub><b>Settings</b> · Navigasi samping dan overview Display &amp; System</sub></td>
<td width="50%" valign="top"><img src="docs/screenshots/personalization.webp" alt="Halaman Personalization Settings WinRust dengan pratinjau semua 13 gaya"><br><sub><b>Personalization</b> · Semua 13 gaya, warna pribadi, bahasa</sub></td>
</tr>
</table>

## Instal

1. Unduh `WinRust.exe` dari [rilis terbaru](https://github.com/HuhDept/WinRust/releases/latest) (Windows 10/11, x64).
2. Jalankan sebagai administrator.
3. Jendelanya adalah desktop kecil: di dalamnya, setiap jendela dan taskbar adalah komponen. Klik komponen yang Anda mau dan tekan **Install**. Pada sistem tanpa WinRust, analisis disk, pemutar foto dan Settings sudah dipilih: mereka menggantikan dan menghapus apa pun di Windows. Klik komponen yang sudah terpasang untuk menghapusnya. Sebelum sesuatu di Windows diganti atau dihapus, instalator menjelaskan apa yang akan berubah dan meminta konfirmasi. Komponen dipasang urut yang benar; yang gagal atau dilewati tidak menghentikan yang lain, dan setiap jendela menampilkan hasilnya sendiri di akhir.

**Coba dulu:** dengan belum ada yang terpasang, jendela punya **Coba 15 menit tanpa instalasi**: taskbar, Start dan quick settings berjalan dari folder sementara, lalu tutup dan taskbar Windows kembali. Tidak ada yang dipasang.

<details>
<summary><b>Pembaruan, bahasa, dan catatan instal lain</b></summary>

Windows Search opsional: di Windows yang di-strip (misalnya image LTSC tanpa layanan Windows Search), langkah ini dilewati dengan peringatan alih-alih menggagalkan instalasi.

Jika UAC meminta **kata sandi administrator lain**, pengaturan per pengguna (entri startup, tugas terjadwal, profil PowerShell, izin pencarian) tetap milik pengguna yang masuk, bukan administrator yang Anda ketik. Jika instalator tidak bisa memastikan siapa itu, ia berhenti sebelum mengubah apa pun.

**Pembaruan otomatis:** setelah instalasi pertama, tugas terjadwal `WinRust-update` (berjalan sebagai SYSTEM, tanpa UAC) mengecek rilis terbaru saat boot dan setiap jam saat online (dan memicu pembersihan kuarantina 30 hari `rs-du` di latar). Ia mengunduh `WinRust.exe` baru (dan program apa pun yang dipasang rilis sendiri), memeriksa setiap file terhadap manifest yang ditandatangani dengan kunci proyek (rilis yang dimodifikasi atau tidak ditandatangani ditolak); lalu `WinRust.exe` baru menggantikan program terpasang yang berbeda dari yang dibawanya. Hanya file yang sudah terpasang yang diganti. Program yang berjalan beralih ke versi baru saat berikutnya dijalankan (masuk kembali atau reboot). Pada koneksi meteran (hotspot HP, misalnya), ia bertanya sebelum mengunduh rilis. Log: `%ProgramData%\plugin-launcher\install.log` (baris `autoupdate:`). Untuk mematikannya, nonaktifkan tugas `WinRust-update` di Task Scheduler; **Hapus WinRust** menghapusnya.

**Rilis developer ter-merger:** setiap push ke `main` mengunggah artefak **`WinRust`** (x64) dan **`WinRust-arm64`** di **Actions → `build`** kalau Anda ingin perbaikan sebelum rilis berikutnya. Anda juga bisa mengaktifkan **Receive developer builds** (mati secara default) di **WinRust Settings → WinRust Updates** atau **WinRust Updater**. Pengecekannya anonim. Dengan Developer auto-update aktif dan Notify mati, WinRust memasang build terverifikasi dan bertanda tangan otomatis. Unggahan Actions yang tidak bertanda tangan memakai Git Credential Manager tanpa elevasi dan meminta konfirmasi tiap instalasi. Anda bisa kembali ke Stable atau menunggu rilis berikutnya.

**Pembaruan manual:** unduh `WinRust.exe` baru dari halaman rilis, jalankan sebagai administrator dan tekan **Update…** di halaman pertama (muncul kalau ada komponen terpasang yang berbeda dari instalator): komponen yang berbeda ditandai, lewati yang tetap seperti sebelumnya, tekan **Update**. Setting dan nilai Windows asli yang tersimpan tetap.

Instalator berbahasa English. Di kirinya ada tarik-down bahasa — English, Русский, 日本語, Português (Brasil), 简体中文, Čeština, Español, Deutsch, Français, Türkçe, 繁體中文（台灣）, 한국어, Українська, العربية, Polski (teks tanpa terjemahan tampil dalam English); daftar yang sama ada di belakang gear pada taskbar (**Bar settings → Language**), dan rust-settings memikirkannya di halaman Personalization (**Interface language**). Pilihan disimpan di `%ProgramData%\WinRust\lang.txt` (`en`, `ru`, `ja`, `pt`, `zh`, `cs`, `es`, `de`, `fr`, `tr`, `zh-TW`, `ko`, `uk`, `ar`, `pl`); setiap program WinRust yang berjalan bert bahasa dalam satu detik, tanpa restart (jendela yang membuat teks saat dibuka, seperti menu atau judul kolom, menampilkan bahasa baru pada pembukaan berikutnya).

</details>

## Peringatan antivirus

Beberapa program antivirus (Kaspersky, ESET, beberapa mesin di VirusTotal) menandai `WinRust.exe` atau menghapus salah satu program yang di-extract-nya. Ini tebakan heuristik, bukan tanda malware yang dikenal. WinRust tampak curiga kepada mereka karena:

- exe belum ditandatangani kode;
- programnya dibungkus dalam satu file dan di-extract saat instalasi;
- ia melakukan yang wajib dilakukan pengganti shell: memulai programnya saat masuk lewat tugas terjadwal, mendengarkan pintasan tombol Win, menghentikan Explorer dan Windows Search.

Untuk mengecek apa yang Anda unduh:

- `Get-FileHash WinRust.exe` harus sama dengan hash di `manifest.txt` rilis yang sama (ditandatangani dengan kunci proyek, pembaruan otomatis memeriksa file yang sama);
- seluruh sumber ada di repositori ini, dan CI membangun dan menguji setiap push.

Jika instalator melaporkan file terhapus, antivirus yang mengambilnya: pulihkan dari karantina, dan tolong laporkan ke vendor sebagai false positive (paling ada punya formulir web).

## Hapus

- **Hapus WinRust** di halaman pertama instalator membatalkan semuanya: Windows Search, taskbar, Explorer dan services kembali.
- Tanpa instalator (misalnya antivirus menghapusnya): **Settings → Apps → Installed apps → WinRust → Uninstall** melakukan hal yang sama seperti Hapus WinRust.
- Satu plugin per waktu: `plugin-launcher uninstall <plugin>` (lihat [Baris perintah](#baris-perintah)).
- Saat semuanya dihapus, cache dan log ikut, dan WinRust menanyakan apakah setelan Anda mau dihapus (`--settings` di baris perintah). Mods, teks Notepad yang belum disimpan dan cadangan registry selalu tetap.
- **Kalau layang tanpa taskbar atau desktop:** tekan Ctrl+Alt+Del → Task Manager → Run new task → `explorer.exe`, lalu jalankan instalator dan tekan Hapus WinRust.

Saat uninstall, `rust-explorer` mengembalikan nilai startup service dan ambang pengelompokan svchost yang disimpan sebelum instalasi. Services yang setelan startup-nya berubah juga kembali ke kondisi berjalan atau berhenti yang dicatat sebelum perubahan. Instalasi lama hanya bisa mengembalikan nilai yang ia simpan.

## Yang diinstal

<details>
<summary><b>rust-search</b> · Pencarian file di semua drive NTFS, Alt+Space</summary>
<br>

Dengan topbar, Win+R membuka mode Run-nya: riwayat, completi folder (Tab), Ctrl+Shift+Enter menjalankan sebagai administrator. Win+S membuka pencarian; Win+Q menutup jendela aktif (dapat diatur). Baris instan di atas file: kalkulator (`2+2*2`, Enter menyalin), alat dan pengaturan Windows berdasarkan nama, `kill <name>` menghentikan program, perintah mod Anda. **Toko mod** ditempel di atas Start (atau ketik `mods`): mod komunitas dalam bahasa mod WinRust (hotkey, perintah pencarian, timer, reaksi ke window / baterai / clipboard, widget di taskbar, perluasan teks; terisolasi, dengan izin ditampilkan sebelum dipasang), tandai **✓ Checked by a moderator** setelah ditinjau dan ditandatangani ([buatan sendiri](mods/README.md)). Agar folder tidak masuk hasil, daftarkan di `%APPDATA%\WinRust\search-exclude.txt`, satu per baris: `D:\Builds` (folder itu dan isinya), `W:` (seluruh drive) atau `node_modules` (file atau folder dengan nama itu di mana pun); pencarian berikutnya memakai file itu. Untuk berhenti mengindeks drive, nonaktifkan tugas `rs-search-<huruf>` di Task Scheduler (admin): instalasi dan pembaruan mempertahankan status nonaktifannya. Pencarian dalam file memakai `text:frase *.rs C:\folder` (ekstensi dan folder opsional; default: profil Anda): membaca teks biasa, PDF dan dokumen Office, file yang baru berubah lebih dulu. Tidak ada indeks latar: pencarian pertama membaca file dan bisa memakan menit (antivirus memindai tiap file saat dibuka), yang berikut detik. Yang dipelajari disimpan di `%LOCALAPPDATA%\rs-search\content.bin` (beberapa ratusan MB untuk ratusan ribu file.

**Yang diubah di Windows:** layanan Windows Search dimatikan, SearchHost.exe diblokir, kotak pencarian taskbar disembunyikan

</details>

<details>
<summary><b>rtaskmgr-win32</b> · Task Manager (Ctrl+Shift+Esc membukanya)</summary>
<br>

**Yang diubah di Windows:** `taskmgrunya` diarahkan ke sini (sistemnya tidak disentuh). Juga menginstal pembersih disk **rs-du** (kuarantina 30-harinya dibersihkan di latar oleh tugas pembaruan setiap jam, dan `--restore` / `--purge` tanpa huruf drive mencakup semua drive). Setting juga membolehkan mematikan konfirmasi sebelum menghentikan banyak proses atau pohon proses. Halaman **Speed** punya sakelar opt-in dan bisa dibalik: profil Game / Work (hentikan service latar, tutup launcher atau sinkronkan aplikasi, nyalakan lagi; saat Game aktif, program latar yang tetap memakai inti CPU dapat efisiensi mode), bersihkan cache standby memori (sekarang, atau otomatis saat topbar berjalan), heningkan program yang diminimalkan (efisiensi mode dan prioritas memori lebih rendah saat topbar berjalan, kecepatan penuh setelah jendela dipulihkan), blok menu Start Windows, widget dan proses Phone Link, satu `winget upgrade` mingguan alih-alih pembaru pihak ketiga, pengecualian Defender untuk cache build dan perpustakaan game, NTFS lebih cepat (tanpa waktu akses terakhir, tanpa nama 8.3), file hosts pemblokasi iklan, lebih kerja latar (aplikasi Store di luar latar, tanpa berbagi pembaruan antarbit, tanpa jeda startup, scan terjadwal Defender prioritas rendah), dan mematikan keamanan berbasis virtualisasi / integrasi memori (game lebih cepat, perlindungan kernel lebih lemah; meminta dulu). **Startup** juga mencantumkan tugas logon/boot dan service auto-start pihak ketiga, seberapa jauh masing-masing memperlambat boot terakhir (log boot milik Windows). **What's slow** menampilkan waktu driver (DPC/interrupt), window hang, disk dan boot lambat. Uninstall mengembalikan semuanya

</details>

<details>
<summary><b>topbar</b> · taskbar gaya Windows 11: window, jam, volume, menu</summary>
<br>

Notifikasi pop-up tanpa Explorer; Search, Task View dan gear bisa disembunyikan; kolom pencarian lebar, ukuran teks dan tombol keyboard sentuh. Opsi baru: bar aplikasi di tengah; setiap taskbar hanya menampilkan window monitornya; pratinjau saat klik untuk beberapa window; PrtSc menangkap wilayah; tanpa Alt+Tab hover atau banner toko. Klik pada notifikasi menampilkan teks penuh, dan daftar jaringan punya tombol VPN. Sejak v0.8.7: pratinjau snap saat men-drag, Win+arrows tanpa Explorer, desktop virtual dari tombol Task View, jump list aplikasi, file yang dijatuhkan pada tombol aplikasi terbuka di situ, tile VPN dan mixer volume di quick settings, kalender di bawah tanggal island, konfirmasi sebelum lock, tidur atau matikan, tombol Recycle Bin dan widget GPU opsional, ukuran ikon tray dan jarak ikon. Win+Shift+S membuka toolbar: tangkap wilayah, window atau layar penuh, sebagai tangkapan layar atau video; Win+Shift+R memulai dan menghentikan perekaman (MP4 dengan suara komputer dan, bila Anda mengaktifkannya, mikrofon, di `Videos\Screen Recordings`).

**Yang diubah di Windows:** taskbar bawaan disembunyikan. Juga menginstal **reshell** (hotkey: Win+Ctrl+1/2/3 dan Win+\` pindah desktop (Win+1..9,0 / Win+Shift+1..9,0 membuka tombol aplikasi taskbar), Win+D menampilkan desktop, Win+I membuka Settings, Win+E pengelola file; membatalkannya jika taskbar mati), **rs-du**, dan blok di profil PowerShell Anda (`zoxide`, `grep`=rg, `ll`=eza, `cat`=bat; tidak apa-apa kalau tidak ada). Kalau **rust-settings** juga terpasang, **Bar settings** membuka halaman **Topbar** di dalam Settings WinRust (tata letak 8-kartu, pratinjau hidup, editor menu Bar asli, dan toggle visibilitas jam/ikon suara). Tanpa **rust-settings**, gear (atau **Bar settings** pada menu klik-kanan taskbar) membuka jendela setting mandiri dengan bagian di kiri: Tema dan warna (gaya, warna apa pun taskbar dan jendela WinRust, opacitas taskbar), Tampilan tersimpan (simpan tampilan sendiri dan pindah di antara mereka), Posisi dan ukuran (tepi bawah / atas / kiri / kanan, auto-hide, ukuran taskbar, ikon dan teks), Tombol di taskbar (tengah atau di ujung kiri seperti Windows 10, Start di pojok kiri jauh, tombol apa yang ditampilkan), Windows dan notifikasi (snap, tiling, taskbar di setiap monitor, Alt+Tab), Bahasa dan Reset; perubahan berlaku langsung, keyboard juga bekerja (panah, Enter, Tab, Esc). Tombol aplikasi diurutkan dengan drag. Juga: Start mengelompokkan aplikasi sesuai folder menu Start (aplikasi terkunci tetap di atas, sisanya tetap tercantum); dengan kolom pencarian lebar aktif, Anda mengetik langsung di sana dan hasilnya terbuka di atasnya; widget CPU dan memori bawaan; taskbar setiap monitor tambahan bisa menampilkan ikon tray sendiri; klik tengah saat men-drag window mengirimkannya ke monitor berikutnya. Juga menginstal [View Bar Spotify](plugins/view-bar-spotify/README.md), widget now-playing di taskbar (`viewbar` membukanya, `viewbar off` menutupnya).

</details>

<details>
<summary><b>rust-explorer</b> · Pengelola file dengan tab, dan desktop</summary>
<br>

Recycle Bin, WSL dan OneDrive di panel kiri; Open in Terminal / VS Code; opsional semua folder dalam satu jendela; file menyalin ke dan dari ponsel. F11 layar penuh, Ctrl+Y ulang, menghapus ke Recycle Bin di latar, daftar share `\\server`, menyematkan folder jaringan, menyimpan dan memulihkan tata letak ikon desktop, menu drag tombol kanan (dengan konfirmasi untuk Recycle Bin dan executable), dan permintaan unlock BitLocker untuk drive terkunci. Fence desktop mengelompokkan ikon desktop ke panel dengan tab: klik-kanan ruang kosong di desktop dan pilih **New fence**, jatuhkan ikon ke atasnya (folder menanyakan salin atau pindah) atau keluarkan lagi, dan arahkan tab ke folder untuk menampilkan isinya langsung. Menu fence sendiri mengubah ikon / daftar, ukuran ikon dan pengurutan; **Dissolve fence** mengembalikan ikonnya ke desktop. Tata letaknya disimpan di `%APPDATA%\WinRust\fences.txt` dan mengikuti tema serta opacitas taskbar; `rust-explorer --import-fences <file> --preview` mengimpor tata letak yang sudah Anda punya ([formatnya](docs/fences-import.md)).

**Yang diubah di Windows:** Folder dan drive membukanya; **Explorer berhenti menjadi shell** (kembali sendiri jika topbar gagal). Pada instalasi baru, menyesuaikan setelan startup InventorySvc dan DoSvc, dan ambang pengelompokan svchost, bila nilainya bisa dicadangkan. Copier-nya sendiri (banyak file sekaligus di SSD, unbuffered untuk file besar, progres di baris status) dan **Compress to ZIP** tombol klik-kanan (semua inti) / **Extract here** (ZIP dan 7z), mesin ZIP kami; file `.zip` dibuka seperti folder (jelajahi, keluarkan salinan, buka file darinya). "Show in folder" dari program lain memilih file (untuk folder umum: Downloads, Documents, Desktop, Pictures, Music, Videos dan yang disematkan, juga tanpa jendela terbuka); tombol back / forward mouse berfungsi; klik-kanan desktop untuk menyembunyikan atau mengeskala ikon dan teksnya, atau untuk setelan Display dan Personalize; menu desktop dan folder juga membuka cmd atau PowerShell sebagai administrator di folder itu; ponsel dan kamera muncul di bawah Perangkat portabel (jelajahi, buka file). Butuh topbar

</details>

<details>
<summary><b>rust-explorer-app</b> · Hanya pengelola file rust-explorer, di samping taskbar Windows biasa ("WinRust Explorer" di Start); topbar tidak dibutuhkan</summary>
<br>

**Yang diubah di Windows:** Tidak ada, selain file dan shortcut

</details>

<details>
<summary><b>wiztree</b> · Peta pemakaian disk ("WinRust Disk" di Start)</summary>
<br>

**Yang diubah di Windows:** Tidak ada, selain file dan shortcut

</details>

<details>
<summary><b>photoview</b> · Pemutar foto cepat</summary>
<br>

**Yang diubah di Windows:** Menambahkannya ke "Buka dengan" (tidak menjadi default)

</details>

<details>
<summary><b>wintools</b> · Notepad, Kalkulator, Registry Editor, Event Viewer, Device Manager, Disk Management, pemutar media dan notifikasi pop-up milik sendiri</summary>
<br>

Disk Management memformat, mengubah ukuran, membuat dan menghapus hanya volume non-sistem; notifikasi hanya menampilkan miliknya sendiri

**Yang diubah di Windows:** Ikuti gaya WinRust yang dipilih. Menggantikan Notepad, Kalkulator, regedit, Event Viewer, Device Manager, Disk Management dan Windows Media Player lewat IFEO; uninstall mengembalikannya

</details>

<details>
<summary><b>rust-settings</b> · Settings dalam Rust</summary>
<br>

Settings dalam Rust: tampilan (resolusi, refresh rate), suara (volume), rencana daya dan ruang drive, volume dan pilihan perangkat per aplikasi, night light, setting **Topbar** (saat `topbar` terpasang), susunan tampilan dengan drag, adapter jaringan, Wi-Fi di setiap adapter (password atau 802.1X), VPN dan proxy, hotspot seluler (nama, password), Bluetooth, aplikasi, Windows Update, pembersihan disk, tema, ringkasan pintasan, tentang. Halaman **Klik-kanan** mematikan apa yang ditambah program ke menu itu (bisa dibalik, berlaku setelah pengelola file restart). Unggah file Bluetooth, data diterima dan dikirim per adapter, dan program dengan ukuran serta tanggal pasang. Halaman **Security** menampilkan status antivirus dan firewall, menjalankan scan cepat, penuh atau folder, memperbarui definisi virus, menampilkan deteksi terakhir dan status SmartScreen, integrasi memori, Secure Boot dan TPM; mematikan perlindungan membuka jendela milik Windows. **Wallpaper hidup:** halaman Personalization mencantumkan langganan video Wallpaper Engine Anda dan memutarnya di belakang ikon desktop (per tampilan, dengan volume, kecepatan, fill atau fit, pause di game dan fullscreen); scene dan web wallpaper tidak diputar. Video Anda sendiri juga (**Add a video…**).

**Terminal dengan tampilan WinRust:** sakelar di Personalization memberi cmd dan PowerShell di Windows Terminal warna gaya Anda dan membuat cmd terbuka dengan logo serta ringkasan sistem (melalui nilai AutoRun-nya; mematikan sakelar menghapusnya).

**Yang diubah di Windows:** Tidak ada, selain file dan shortcut. Win+I dan menu taskbar membuka jendela ini alih-alih Settings Windows (hanya beberapa halaman langka yang masih membuka yang sistem)

</details>

<details>
<summary><b>rust-shortcuts</b> · Setting pintasan (<code>WinRust Shortcuts</code> di menu Start)</summary>
<br>

Setting pintasan (`WinRust Shortcuts` di menu Start): lihat dan sesuaikan pintasan global dan per jendela untuk 6 alat WinRust di registry (`rust-search`, `topbar`, `rust-explorer`, `rtaskmgr-win32`, `photoview`, `wiztree`), dengan perekaman kunci, cek konflik, muat-ulang langsung, dan kembali ke default. Sengaja dikeluarkan dari `%APPDATA%\WinRust\shortcuts.txt`: kunci Windows/dialog/shell standar (`Ctrl+C`/`X`/`V`/`A`, `Esc`, `Shift+Delete`, `Alt+Tab`, `Win+1..9,0 / Win+Shift+1..9,0`, dll.), `wintools`, `rust-settings`, dan hotkey mod `rust-search`.

**Yang diubah di Windows:** Tidak ada, selain file, shortcut, dan `%APPDATA%\WinRust\shortcuts.txt`.

</details>

<details>
<summary><b>debloat</b> · Mati: telemetri (tugas terjadwalnya juga), diagnostik, Copilot, Recall, iklan Start, Edge di latar</summary>
<br>

**Yang diubah di Windows:** Services, tugas terjadwal dan kebijakan registry; nilai lama disimpan dan dikembalikan saat uninstall. **Hanya baris perintah:** `install debloat --yes`

</details>

<details>
<summary><b>purge</b> · Menghapus sampah terpakai seperti Tiny11 · <b>TIRAKAN BALIK, tanpa undo</b></summary>
<br>

Menghapus sampah terpakai seperti Tiny11: Clipchamp, News, Weather, overlay Xbox, Cortana, Widgets, Skype dan lain-lain, plus tugas telemetri

**Yang diubah di Windows:** **TIRAKAN BALIK, tanpa undo.** Aplikasi dihapus untuk semua pengguna dan dari image; Store, Settings, Start dan runtime tetap. Jalankan `purge.exe` dulu: ia hanya mencantumkan. **Hanya baris perintah:** `install purge --yes` (OneDrive, Edge dan aplikasi pemakaian sehari-hari seperti Outlook dan Teams: `purge.exe --apply --onedrive --edge --all`)

</details>

Di desktop WinRust, klik-kanan ruang kosong dan nyalakan **Use WinRust theme for icon menus** agar tingkat atas menu konteks ikon mengikuti tampilan aktif. Ini matikan secara default dan berlaku saat menu berikutnya dibuka. Perintah shell dan submenu ekstensi tetap perilaku aslinya; ekstensi yang menggambar itemnya sendiri tetap menggambar.

Setiap perubahan kecuali `purge` bisa dibalik: uninstall mengembalikan nilai yang ada sebelumnya.

## Gaya

Gear di ujung kiri taskbar membuka **Bar settings**; gaya yang dipilih di halaman **Theme**-nya berlaku langsung untuk taskbar, pengelola file (rust-explorer) dan jendela pencarian (Alt+Space):

<table>
<tr>
<td width="33%" valign="top"><img src="docs/screenshots/styles/normal.webp" alt="Normal"><br><b>Normal</b><br><sub>Biru Windows 11, taskbar di bawah</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/terminal.webp" alt="Terminal"><br><b>Terminal</b><br><sub>Hijau di hitam, Consolas, sudut kotak</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/dock.webp" alt="Floating dock"><br><b>Floating dock</b><br><sub>taskbar berbentuk pil di tengah; jendela maksimal dapat layar penuh, dock mengelus di atasnya dan kembali ke tipe bawah</sub></td>
</tr>
<tr>
<td width="33%" valign="top"><img src="docs/screenshots/styles/tiling.webp" alt="Tiling"><br><b>Tiling</b><br><sub>taskbar tipis di atas, aksen amber, rounded seperti Normal; "Tile the windows" meletakkan jendela terbuka berdampingan</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/road.webp" alt="White road"><br><b>White road</b><br><sub>Ivory terang dengan emas: segitiga low-poly samar, sebagian ditarik emas, di belakang taskbar, panelnya dan rust-settings</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/ruby.webp" alt="Ruby"><br><b>Ruby</b><br><sub>Garnet dalam dengan aksen ruby terang: gradien halus atas-bawah dengan gloss lembut, di belakang taskbar dan panelnya</sub></td>
</tr>
<tr>
<td width="33%" valign="top"><img src="docs/screenshots/styles/win98.webp" alt="Windows 98"><br><b>Windows 98</b> (BETA)<br><sub>Abu klasik dengan aksen navy, sudut kotak, Tahoma. Bevel 3D di taskbar dan Explorer</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/win7.webp" alt="Windows 7"><br><b>Windows 7</b><br><sub>Kaca biru gaya Aero dengan teks putih</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/win11-light.webp" alt="Windows 11 Light"><br><b>Windows 11 Light</b><br><sub>Abu-abu terang Windows 11 dengan aksen biru</sub></td>
</tr>
<tr>
<td width="33%" valign="top"><img src="docs/screenshots/styles/win11-dark.webp" alt="Windows 11 Dark"><br><b>Windows 11 Dark</b><br><sub>Abu-abu gelap Windows 11 dengan aksen biru terang</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/oxid.webp" alt="Oxid"><br><b>Oxid</b> (BETA; oleh <a href="https://github.com/bloodyhill">@bloodyhill</a>)<br><sub>Dock dan panel Liquid Glass dirender di GPU; kaca bisa dimatikan</sub></td>
<td width="33%" valign="top"><img src="docs/screenshots/styles/sakura.webp" alt="Sakura"><br><b>Sakura</b><br><sub>Pink pucat dengan gradien lembut dari pink ke lilac</sub></td>
</tr>
<tr>
<td width="33%" valign="top"><img src="docs/screenshots/styles/lagoon.webp" alt="Lagoon"><br><b>Lagoon</b><br><sub>Teal dalam dengan gradien dari hijau ke biru</sub></td>
</tr>
</table>

**Caelestia** memindahkan taskbar ke kiri dalam bingkai layar bulat, warna berasal dari wallpaper. Selama dipilih, **Settings → Personalization** menawarkan **Dynamic Color Scheme** (Auto, Light atau Dark). Setiap program WinRust yang menampilkan gaya mengambil warna ini, dengan atau tanpa taskbar; taskbar juga mengubah Windows agar sepadan. Untuk mengganti ikon aplikasi di taskbar ini, letakkan SVG di `%LOCALAPPDATA%\caelestia-icons\` dengan nama sesuai executable aplikasi (`code.exe` memakai `code.svg`); hanya elemen `<path>` yang dibaca, dan ditarik dalam warna aksen. File PNG juga berfungsi.

<details>
<summary><b>Tampilan tersimpan, file tema, dan pratinjau transparansi</b></summary>

Jendela setting juga menetapkan posisi taskbar (bawah, atas, kiri atau kanan: baterai sisi menampilkan hanya ikon dan panel membuka di sampingnya), ukuran ikon, dan auto-hide. Win+Alt+T menjalankan tiling jendela yang terbuka.

Untuk mengubah tampilan bersama Windows, buka **Saved looks → Follow Windows** dan pilih tampilan tersimpan untuk **Light** dan **Dark**. WinRust memakai mode **aplikasi** Windows, termasuk saat Windows memakai mode aplikasi dan sistem berbeda. **Use the fixed look** memulihkan pengaturan manual Anda sebelumnya. Memilih tema atau menerapkan tampilan langsung juga keluar dari berpindah otomatis.

File opsional `%ProgramData%\WinRust\windows-looks.txt` berisi `light=<nama tampilan tersimpan>` dan `dark=<nama tampilan tersimpan>`, satu per baris. Pasangan yang tak lengkap atau tampilan yang terhapus menjaga tampilan tetap. Perubahan mode Windows tidak menulis tampilan tersimpan atau file tampilan manual.

Pilihan disimpan di `%ProgramData%\WinRust\style.txt`.

Untuk dock floating teal, tambahkan dua baris dari [Mist Teal](assets/themes/mist-teal.txt) ke `%ProgramData%\WinRust\themes.txt` (file teks UTF-8). Buka **Bar settings → Saved looks** dan pilih **Mist Teal Light** atau **Mist Teal Dark**.

[Resource colors](assets/themes/resource-colors.txt) menambahkan sepuluh lainnya dengan cara yang sama: **Resource Blue**, **Purple**, **Green**, **Amber** dan **Red**, masing-masing di Light dan Dark. Ada satu warna untuk setiap resource sebuah PC: CPU, memori, disk, jaringan dan GPU. Mereka mewarnai taskbar, pengelola file, pencarian dan alat seperti Notepad dan Calculator; Task Manager memakai warnanya sendiri. Untuk tampilan milik Anda, salin satu baris dan ubah nama serta nilai `RRGGBB`-nya.

Nyalakan **Transparent preview background** di pengaturan taskbar (bagian transparansi) membuat tepi pratinjau jendela Alt+Tab dan taskbar translucent. Kartu jendela, judul dan thumbnail live tetap tidak tembus. Opsi ini mati secara default dan independen dari **Bar opacity**.

</details>

## Benchmark

Pengukuran sekali di satu mesin (Windows 11 IoT Enterprise 10.0.26300, RTX 4060 Laptop, NTFS). Perlakukan sebagai orde besar, bukan angka lab.

<p align="center"><img src="docs/screenshots/benchmark.webp" alt="Grafik benchmark WinRust: pencarian file 185× lebih cepat, pengemasan ZIP 64× lebih cepat, memori shell 8× lebih kecil dan jendela folder 7× lebih cepat daripada Windows" width="100%"></p>

| Yang | Windows | WinRust | Selisih |
|---|---:|---:|---:|
| Pencarian file seluruh C: (`dir /s` vs rust-search) | 8,340 ms | 45 ms | **185×** |
| Buka jendela folder | 420 ms | 60 ms | **7×** |
| Memori shell (empat proses shell vs explorer.exe) | 366 MB | 46 MB | **8×** |
| Kompres 5.000 file ke ZIP | 48,4 s | 0,75 s | **64×** |

Singkatnya: **61–99% lebih cepat atau lebih kecil di uji ukuran/kecepatan, setara pada CPU idle dan saat menyalin satu file besar.**

<details>
<summary><b>Semua baris benchmark, catatan, dan beban latar</b></summary>

| Yang | Windows | WinRust | Selisih |
|---|---|---|---|
| Pencarian file (rust-search seluruh C: vs `dir /s` satu folder) | 8,340 ms | 45 ms | **185×** · 99,5% lebih cepat |
| Sama vs `Get-ChildItem -Recurse` | 16.200 – 28.600 ms | 45 ms | **360–636×** · 99,7–99,8% lebih cepat |
| Buka jendela folder (rust-explorer, median 5 run) | 420 ms | 60 ms | **7×** · 86% lebih cepat |
| Memori shell (topbar + rust-explorer + rs-shell + reshell vs explorer.exe) | 366 MB | 46 MB | **8×** · 87% lebih sedikit |
| Sama, plus indeks pencarian (53 MB) | 366 MB | 99 MB | **3,7×** · 73% lebih sedikit |
| Ukuran biner pengelola file (sekarang dengan ZIP dan 7z di dalam) | 3.280 KB | 1.284 KB | **2,6×** · 61% lebih kecil |
| Ukuran biner Task Manager | 5.791 KB | 1.186 KB | **4,9×** · 80% lebih kecil |
| CPU idle taskbar (topbar setelah optimalisasi, % dari satu inti) | 0,00–0,10% (explorer) | 0,05–0,10% | sebanding dengan Explorer |
| Salin 5.000 file kecil, ~160 MB (rust-explorer: IFileOperation, mesin Explorer, vs copier miliknya) | 16,3 s | 2,3 s | **7×** · 86% lebih cepat |
| Salin satu file 1 GB (sama) | 0,58 s | 0,60 s | setara |
| Kompres 5.000 file yang sama ke ZIP (`Compress-Archive` vs Compress to ZIP rust-explorer) | 48,4 s | 0,75 s | **64×** · 98% lebih cepat |

Singkatnya: **61–99% lebih cepat atau lebih kecil di uji ukuran/kecepatan, setara pada CPU idle dan saat menyalin satu file besar.** Catatan: rs mencari indeks MFT yang sudah jadi (ia membayar 53 MB memori untuk itu), sementara `dir` dan PowerShell menjelajah disk dari nol; explorer.exe masih berjalan dengan jendela-jendelanya saat uji, jadi keuntungan memori sedikit dibesar-besarkan; Windows Search dan Task Manager bawaan tidak dibandingkan. Jalankan salin dan ZIP (`cargo test -p rust-explorer --release bench -- --ignored`) adalah run tunggal di data yang baru ditulis, jadi kedua sisi membaca dari cache memori; ZIP kami sedikit lebih besar (0,9 MB vs 0,7 MB) karena setiap file dikompres di inti sendiri.

### Beban latar

Program yang tetap berjalan, sebelum dan sesudah rework event-driven v0.5.7, di mesin yang sama: waktu CPU dipakai selama 60 s desktop idle (`TotalProcessorTime` proses), memori privat dan handle terbuka. "Sebelum" adalah build yang terpasang tepat sebelum rework.

| Program | CPU idle sebelum | CPU idle sesudah | Memori privat sebelum | sesudah | Handle sebelum | sesudah |
|---|---|---|---|---|---|---|
| topbar | 6,3 ms/s (0,63% dari satu inti) | 0,5 ms/s (0,05%) | 9,2 MB | 7,7 MB | 459 | 426 |
| rs-launcher (Alt+Space, tersembunyi) | 6,3 ms/s (0,63%) | 0 | 12,7 MB | 1,4 MB | 800 | 110 |
| rs-shell | 2,1 ms/s (0,21%) | 0 | 1,2 MB | 1,3 MB | 95 | 102 |
| rs (layanan indeks pencarian) | 0 | 0,26 ms/s | 59,6 MB | 56,7 MB | 70 | 70 |

Yang berubah: taskbar mengikuti event window alih-alih menyebut setiap window dua kali per detik, dan menggambar background-nya sekali alih-alih tiap frame; rs-launcher berhenti memperbarui daftar proses seluruhnya tiap 2 s; rs-shell berhenti memulai reg.exe dan mengambil petakan proses. Baris CPU idle di tabel di atas diukur cara lain, sebelum pekerjaan ini.

</details>

## Komunitas

<p align="center">
  <a href="https://discord.gg/5H4r7kBsxP"><img src="https://img.shields.io/badge/Discord-WinRust%20community-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Discord" height="42"></a>
</p>
<p align="center">Pertanyaan, bantuan, ide dan setup Anda: obrolan dengan pengguna lain dan developer, dalam English dan Russian.</p>

- **Temukan bug atau mau fitur?** [Buka issue](https://github.com/HuhDept/WinRust/issues/new). Sebut versi Windows Anda dan plugin yang terpasang; kalau instalator terlibat, lampirkan akhir `%ProgramData%\plugin-launcher\install.log`, dan kalau `rs-shell` terlibat, akhir `%LOCALAPPDATA%\rs-shell\log.txt`. English atau Russian sama-sama bisa.
- **Pull request diterima.** Satu perbaikan atau satu fitur per PR, dibangun dan diuji (`cargo test --workspace`). PR besar yang memadukan banyak perubahan sulit direview dan ditutup.
- **Terjemahan ada di kode:** makro `t!` / `tf!` di `common/`. Bahasa baru berarti menambahkannya di sana dan di setiap teks.

## Sejarah bintang

<p align="center">
  <a href="https://star-history.com/#HuhDept/WinRust&amp;Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=HuhDept/WinRust&type=Date&theme=dark">
      <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=HuhDept/WinRust&type=Date">
      <img alt="Star history chart for HuhDept/WinRust" src="https://api.star-history.com/svg?repos=HuhDept/WinRust&type=Date" width="100%">
    </picture>
  </a>
</p>

## Kontributor

<p align="center">Terima kasih kepada semua yang membantu membangun WinRust.</p>
<p align="center">
  <a href="https://github.com/HuhDept/WinRust/graphs/contributors">
    <img src="https://contrib.rocks/image?repo=HuhDept/WinRust" alt="Kontributor WinRust">
  </a>
</p>

## Untuk developer

### Cara bagian-bagiannya saling terhubung

```mermaid
flowchart LR
  installer["WinRust.exe<br/>plugin-launcher"]

  subgraph shell["Shell"]
    topbar["topbar"]
    reshell["ReShell"]
    explorer["rust-explorer"]
    rsshell["rs-shell"]
    search["rust-search"]
    launcher["rs-launcher"]
    oxid["oxid-settings"]
    spotify["view-bar-spotify"]
  end

  subgraph tools["Apps and tools"]
    taskmgr["rtaskmgr-win32"]
    rsdu["rs-du"]
    wiztree["wiztree"]
    photoview["photoview"]
    wintools["wintools"]
    settings["rust-settings"]
    wallpaper["rs-wallpaper"]
    shortcuts["rust-shortcuts"]
  end

  installer --> topbar
  installer --> explorer
  installer --> search
  installer --> taskmgr
  installer --> wintools
  installer --> settings
  installer --> shortcuts
  installer --> wiztree
  installer --> photoview

  topbar --> reshell
  topbar --> rsdu
  topbar --> oxid
  topbar --> spotify
  explorer --> rsshell
  search --> launcher
  taskmgr --> rsdu
  settings --> wallpaper
```

Setiap komponen tertanap dalam satu instalator dan dipasang urutan dependensi. Setiap plugin menyimpan nilai Windows yang ia ubah, sehingga uninstall bisa mengembalikannya.

### Tata letak

```
src/            the installer (plugin-launcher.exe)
  main.rs         the plugin table PLUGINS: name, texts, install/uninstall pair, icon
  install/        what each plugin changes and how it is undone (one file per plugin)
  cli.rs, ui.rs   the command line and the window; both call the same install functions
common/         winrust-common: language switch (t!/tf!: 15 languages), UI styles and palettes, reg.exe output parser, NTFS MFT reader
plugins/        sources of every plugin, each its own crate
ReShell/        reshell (desktop hotkeys, topbar safety net), ships with topbar
payload.txt     the exes embedded into the installer, and where the build puts them
payload/        those exes once built (not in git)
scripts/        build, update, release
```

Semua ini satu cargo workspace (satu `Cargo.lock`, semua exe di `target\release`). `plugins/rust-search` dibangun terpisah karena butuh `panic = "unwind"` (lihat `Cargo.toml`).

### Menambahkan bahasa

`t!("русский", "english", ja: "日本語", pt: "português", zh: "中文", ko: "한국어", uk: "українська")` dan `tf!(…)` mengembalikan setiap teks dalam bahasa aktif. Russian dan English wajib; yang lain opsional (`ja:`, `pt:`, `zh:`, `cs:`, `es:`, `de:`, `fr:`, `tr:`, `tw:`, `ko:`, `uk:`, `ar:`) dan menampilkan teks English bila tidak ada. Bahasanya adalah enum `Lang` di `common/src/i18n.rs`.

### Build

Perlu Windows x64, Rust stabil (1.95+) dengan toolchain MSVC.
```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```
Hasil: `target\release\plugin-launcher.exe`, dengan setiap plugin di dalamnya. Tutup instalator yang berjalan dulu. Uji: `cargo test --workspace` (dan `cargo test` di `plugins\rust-search`). CI menjalankan yang sama di setiap push untuk x64 dan ARM64 (`.github/workflows/build.yml`).

| Skrip | Yang dilakukan |
|---|---|
| `build-all.ps1` | semuanya: plugin → `payload\` → instalator |
| `build-plugins.ps1` | plugin saja → `payload\` (tanpa rebuild instalator) |
| `update-plugin.ps1 <plugin>` | bangun ulang dan pasang ulang satu plugin terpasang tanpa membangun ulang instalator (meminta admin lewat UAC) |
| `user-mode.ps1`, `dev-update.ps1` | mode developer: jalankan topbar, rust-explorer, rs-shell dan reshell dari `%LOCALAPPDATA%` di atas Explorer, tukar tanpa admin |
| `check.ps1` | clippy dan uji ketiga proyek; catatan untuk agen koding ada di [AGENTS.md](AGENTS.md) |
| `bench.ps1` | benchmark pencarian dan Task Manager |
| `publish.ps1`, `release.ps1` | commit dan push; rilis GitHub dengan `WinRust.exe` |

### Baris perintah

Dari terminal **dengan hak administrator**:
```
plugin-launcher list
plugin-launcher install <plugin>... --yes (one or more names, or `all` for the default components; without --yes it only prints warnings)
plugin-launcher install <plugin>...|all --dry-run --json
plugin-launcher update <plugin>|all        (reinstall from payload\ in a cargo target\release build)
plugin-launcher uninstall <plugin>
plugin-launcher rollback --yes [--settings] (remove everything)
plugin-launcher try [minutes]            (the bar for 15 min from a temporary folder, then everything as it was)
plugin-launcher autoupdate               (one update check now: what the WinRust-update task runs)
```

Sebelum memasang, jalankan `plugin-launcher install rust-explorer topbar --dry-run --json`. Ia mencetak satu objek JSON ke stdout dengan array `components`. Setiap entri punya `order` berbasis-1, `name` dan `warning`. Misalnya, `topbar` tercantum sebelum `rust-explorer` walau Anda menamakannya kedua. Itu urutan saat `install` mempertimbangkan komponen terpilih. Instalasi nyata melewati komponen yang sudah terpasang. Pratinjau tidak menyentuh setting dan file, termasuk bahasa instalator. Gunakan kedua flag tanpa `--yes` atau `--lang`.

Untuk memasukkan `rust-explorer` ke instalasi massal baru, jalankan `plugin-launcher install all rust-explorer --yes`. Kalau `topbar` sudah terpasang, Anda bisa memasang `rust-explorer` sendirian.

Beberapa plugin dalam satu perintah dipasang sesuai urutan tabel (topbar sebelum rust-explorer); yang gagal tidak menghentikan yang lain. Kode keluar: 0 sukses, 1 error (setidaknya satu plugin gagal), 2 argumen salah atau tanpa `--yes`. Tanpa argumen, jendela terbuka. Log instalasi: `%ProgramData%\plugin-launcher\install.log`.

### Kompatibilitas desktop native

Untuk mesin wallpaper dan pengatur desktop yang butuh desktop Explorer Windows, overlay mendukung [mode desktop native](docs/native-desktop.md) opsional.

Ia tetap memakai taskbar dan alat WinRust sementara Windows mengelola ikon dan menu desktop.

### Menambahkan plugin

1. Crate di `plugins/<name>`, ditambahkan ke `members` di `Cargo.toml` root.
2. Satu baris di `payload.txt`.
3. `src/install/<name>.rs` dengan pasangan install/uninstall (dan baris `mod` di `src/install/mod.rs`). Simpan nilai asli sebelum mengubah apa pun, sehingga uninstall bisa mengembalikannya.
4. Entri di `PLUGINS` (`src/main.rs`). Jendela, tingginya dan baris perintah menahannya sendiri.

## WinRust Store

WinRust tidak menyimpan data proyek: setiap proyek membawa `winrust.toml`, media dan unduhan sendiri, dan WinRust hanya menyimpan indeks proyek yang disetujui plus hash file. Persetujuan dipatok ke commit plus hash SHA-256 (termasuk gambar). Instalasi per pengguna, pernah sebagai admin. Lihat `docs/store.md` untuk spesifikasi lengkap dan `docs/examples/winrust.toml` untuk manifest contoh.

## Lisensi

Dilisensikan di bawah [MIT](LICENSE-MIT) atau [Apache-2.0](LICENSE-APACHE), pilihan Anda.

---

<p align="center">
  <img src="assets/logo.svg" alt="" width="42"><br>
  <sub>Dibuat dengan Rust · <a href="https://discord.gg/5H4r7kBsxP">Discord</a> · <a href="https://github.com/HuhDept/WinRust/issues/new">Laporkan bug</a> · Beri bintang ke reponya kalau WinRust membantu Anda</sub>
</p>