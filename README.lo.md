<p align="center"><img src="assets/logo.svg" alt="WinRust" width="120"></p>

<h1 align="center">WinRust</h1>

<p align="center"><b>Windows ຂອງທ່ານ ແບບປາດສະຈາກສ່ວນເກີນ.</b><br>ແຖບວຽກ, File Explorer, ລະບົບຄົ້ນຫາໄຟລ໌ ແລະ Task Manager ທີ່ສ້າງຂຶ້ນໃໝ່ດ້ວຍພາສາ Rust: ເປັນ native, ນ້ອຍກະທັດຮັດ ແລະ ໄວ.</p>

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
  <a href="https://github.com/HuhDept/WinRust/releases/latest"><b>ດາວໂຫຼດ WinRust.exe</b></a> ·
  <a href="#install">ຕິດຕັ້ງ</a> ·
  <a href="#what-gets-installed">ມີຫຍັງແດ່ພາຍໃນ</a> ·
  <a href="#benchmark">ຜົນທົດສອບຄວາມໄວ</a> ·
  <a href="#community">ຊຸມຊົນ</a> ·
  <a href="https://discord.gg/5H4r7kBsxP">Discord</a> ·
  <a href="CODE_SIGNING.md">ນະໂຍບາຍ Code Signing</a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.uk.md">Українська</a> · <a href="README.ja.md">日本語</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文（台灣）</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.de.md">Deutsch</a> · <b>ພາສາລາວ</b> · <a href="README.ar.md">العربية</a></p>

<p align="center"><img src="docs/screenshots/taskbar.webp" alt="ໜ້າຈໍ WinRust ໃນທີມປົກກະຕິ (Normal): ແຖບສີເຂັ້ມພ້ອມໄອຄອນແອັບ, ວິດເຈັດ CPU ແລະ ໜ່ວຍຄວາມຈຳ ເທິງພາບພື້ນຫຼັງ Windows 11 ທີ່ສະອາດ" width="100%"></p>

> [!WARNING]
> **ອ່ານຂໍ້ນີ້ກ່ອນ.** WinRust ຈະປິດ Windows Search, ເຊື່ອງແຖບວຽກເດີມ ແລະ ສາມາດປິດ Explorer ທີ່ເປັນ shell ຫຼັກໄດ້. ໄຟລ໌ exe ຍັງບໍ່ໄດ້ code-sign, ດັ່ງນັ້ນ SmartScreen ຈະຂຶ້ນແຈ້ງເຕືອນ. ຕົວຕິດຕັ້ງຈະພະຍາຍາມສ້າງຈຸດກູ້ຄືນລະບົບ (restore point) ກ່ອນ (Windows ຈະສ້າງໃຫ້ສະເພາະເມື່ອເປີດ System Protection ໄວ້, ສູງສຸດ 1 ຄັ້ງຕໍ່ 24 ຊົ່ວໂມງ), ສະນັ້ນຄວນທົດລອງໃນເຄື່ອງສຳຮອງ ຫຼື VM ກ່ອນ.
>
> ດາວໂຫຼດຈາກ [GitHub Releases](https://github.com/HuhDept/WinRust/releases) ເທົ່ານັ້ນ; `winrust.com` ບໍ່ແມ່ນເວັບຂອງພວກເຮົາ.

> [!IMPORTANT]
> **ແຈ້ງເຕືອນກ່ຽວກັບການຝຶກ AI.** ພວກເຮົາບໍ່ອະນຸຍາດໃຫ້ Anthropic ນຳ WinRust ຫຼື ສິ່ງໃດກໍຕາມທີ່ພວກເຮົາຜະລິດໄປໃຊ້ຝຶກ AI. ນີ້ລວມເຖິງໂຄ້ດ, ເອກະສານ, issues, pull requests ແລະ ຄອມເມັ້ນ. ອ່ານຖະແຫຼງການສະບັບເຕັມໄດ້ທີ່ [ANTHROPIC-AI-TRAINING-REFUSAL.md](ANTHROPIC-AI-TRAINING-REFUSAL.md).

<details>
<summary><b>ສາລະບານ</b></summary>

- [ເປັນຫຍັງຕ້ອງ WinRust](#why-winrust)
- [ເບິ່ງພາບຕົວຢ່າງ](#see-it)
- [ຕິດຕັ້ງ](#install)
- [ຄຳເຕືອນຈາກແອນຕີ້ໄວຣັສ](#antivirus-warnings)
- [ການຖອນການຕິດຕັ້ງ](#remove)
- [ສິ່ງທີ່ຈະຖືກຕິດຕັ້ງ](#what-gets-installed)
- [ຮູບແບບ (Styles)](#styles)
- [ຜົນທົດສອບຄວາມໄວ (Benchmark)](#benchmark)
- [ຊຸມຊົນ](#community)
- [ປະຫວັດດາວ (Star History)](#star-history)
- [ຜູ້ຮ່ວມພັດທະນາ](#contributors)
- [ສຳລັບນັກພັດທະນາ](#for-developers)
- [ໃບອະນຸຍາດ (License)](#license)

</details>

<a id="why-winrust"></a>
## ເປັນຫຍັງຕ້ອງ WinRust

<p align="center">ຄົ້ນຫາໄວຂຶ້ນ <b>185×</b> · ໜ່ວຍຄວາມຈຳ shell <b>46 MB</b> · <b>9</b> ຮູບແບບ · <b>14</b> ພາສາ</p>

<table>
<tr>
<td width="33%" valign="top"><b>ໄວ</b><br>ໜ້າຕ່າງໂຟນເດີເປີດໃນ 60 ms ແທນທີ່ຈະເປັນ 420 ms; ການຄົ້ນຫາທົ່ວໄດຣຟ໌ C: ໃຊ້ເວລາ 45 ms (<a href="#benchmark">ຜົນວັດແທກ</a>).</td>
<td width="33%" valign="top"><b>ເບົາ</b><br>ທັງລະບົບ shell ໃຊ້ໜ່ວຍຄວາມຈຳພຽງ 46 MB; explorer.exe ເຄີຍໃຊ້ເຖິງ 366 MB.</td>
<td width="33%" valign="top"><b>Native</b><br>ໂປຣແກຣມ Win32 ຂະໜາດນ້ອຍ: ບໍ່ມີ .NET, ບໍ່ມີ Electron.</td>
</tr>
<tr>
<td width="33%" valign="top"><b>ກູ້ຄືນໄດ້</b><br>ທຸກຄ່າຖືກບັນທຶກໄວ້ກ່ອນປ່ຽນແປງ ແລະ ກູ້ຄືນເມື່ອຖອນການຕິດຕັ້ງ. ປຸ່ມດຽວລຶບອອກທັງໝົດ.</td>
<td width="33%" valign="top"><b>ປັບແຕ່ງໄດ້ຕາມໃຈ</b><br>ເກົ້າຮູບແບບພ້ອມຮູບແບບທີ່ບັນທຶກໄວ້, ລວມທັງ Liquid Glass Oxid dock (BETA), ສີໃດກໍໄດ້, ວາງແຖບຂອບໃດກໍໄດ້, 14 ພາສາ (ລວມພາສາລາວ!).</td>
<td width="33%" valign="top"><b>ຮ່ວມກັນ</b><br>ຂໍຄວາມຊ່ວຍເຫຼືອ, ແລກປ່ຽນແນວຄວາມຄິດ ແລະ ຮູບແບບການຕັ້ງຄ່າເປັນພາສາອັງກິດ ແລະ ລັດເຊຍໄດ້ໃນ <a href="https://discord.gg/5H4r7kBsxP">Discord</a>.</td>
</tr>
</table>

<a id="see-it"></a>
## ເບິ່ງພາບຕົວຢ່າງ

<p align="center"><img src="docs/screenshots/explorer.webp" alt="Rust Explorer ໃນທີມ Normal ສະແດງແທັບ, ການເຂົ້າເຖິງດ່ວນ, ໄດຣຟ໌ ແລະ ໂຟນເດີ WinRustDemo" width="100%"></p>
<p align="center"><sub><b>Rust Explorer</b> · ແທັບ, ການເຂົ້າເຖິງດ່ວນ ແລະ ໂຟນເດີໂປຣເຈັກທີ່ເປັນລະບຽບ — ທີມ Normal</sub></p>

<p align="center"><img src="docs/screenshots/task-manager.webp" alt="ໜ້າປະສິດທິພາບຂອງ WinRust Task Manager ພ້ອມກຣາຟ CPU, ໜ່ວຍຄວາມຈຳ, ດິສກ໌, Ethernet ແລະ GPU ໃນທີມ Normal" width="100%"></p>
<p align="center"><sub><b>Task Manager</b> · ໜ້າປະສິດທິພາບ CPU, ໜ່ວຍຄວາມຈຳ, ດິສກ໌, Ethernet ແລະ GPU — ທີມ Normal</sub></p>

<p align="center"><img src="docs/screenshots/settings.webp" alt="ໜ້າພາບລວມ ຈໍພາບ ແລະ ລະບົບ ຂອງ WinRust Settings ພ້ອມແຖບນຳທາງດ້ານຂ້າງ" width="100%"></p>
<p align="center"><sub><b>Settings</b> · ແຖບນຳທາງດ້ານຂ້າງ ແລະ ພາບລວມຈໍພາບ ແລະ ລະບົບ</sub></p>

<p align="center"><img src="docs/screenshots/notepad.webp" alt="WinRust Notepad ໃນທີມ Normal ສະແດງບັນທຶກຕົວຢ່າງ ແລະ ແຖບແທັບ" width="100%"></p>
<p align="center"><sub><b>Notepad</b> · ຕົວແກ້ໄຂຂໍ້ຄວາມແບບມີແທັບທີ່ປັບຕາມທີມ WinRust — ທີມ Normal</sub></p>

<a id="install"></a>
## ຕິດຕັ້ງ

1. ດາວໂຫຼດ `WinRust.exe` ຈາກ [ເວີຊັນຫຼ້າສຸດ](https://github.com/HuhDept/WinRust/releases/latest) (Windows 10/11, x64) ຫຼື build ຈາກຊອສໂຄ້ດໃນ repo ນີ້.
2. ລັນມັນໃນສິດຜູ້ດູແລລະບົບ (Run as administrator).
3. ໜ້າຕ່າງຕິດຕັ້ງເປັນເດັສທັອບຈຳລອງຂະໜາດນ້ອຍ: ແຕ່ລະໜ້າຕ່າງ ແລະ ແຖບວຽກຄືໜຶ່ງສ່ວນປະກອບ. ຄລິກເລືອກສ່ວນທີ່ທ່ານຕ້ອງການແລ້ວກົດ **ຕິດຕັ້ງ (Install)**. ສຳລັບເຄື່ອງທີ່ຍັງບໍ່ເຄີຍລົງ WinRust, ລະບົບຈະເລືອກ ວິເຄາະດິສກ໌, ຕົວເບິ່ງຮູບ ແລະ ການຕັ້ງຄ່າ ໄວ້ໃຫ້ກ່ອນ: ພວກມັນບໍ່ໄດ້ແທນທີ່ ຫຼື ລຶບຫຍັງໃນ Windows. ຄລິກສ່ວນປະກອບທີ່ຕິດຕັ້ງແລ້ວເພື່ອຖອນການຕິດຕັ້ງ. ກ່ອນຈະປ່ຽນແປງ ຫຼື ລຶບສິ່ງໃດໃນ Windows, ຕົວຕິດຕັ້ງຈະບອກລາຍລະອຽດ ແລະ ຖາມຢືນຢັນກ່ອນສະເໝີ.

**ທົດລອງກ່ອນ:** ເມື່ອຍັງບໍ່ທັນໄດ້ຕິດຕັ້ງຫຍັງ, ເລືອກສ່ວນປະກອບແຖບວຽກເພື່ອສະແດງປຸ່ມ **ທົດລອງໃຊ້ 15 ນາທີໂດຍບໍ່ຕ້ອງຕິດຕັ້ງ**: ແຖບວຽກ, Start ແລະ ຕັ້ງຄ່າດ່ວນຈະລັນຈາກໂຟນເດີຊົ່ວຄາວ, ຈາກນັ້ນປິດລົງ ແລະ ແຖບວຽກ Windows ເດີມຈະກັບຄືນມາໂດຍບໍ່ໄດ້ຕິດຕັ້ງຫຍັງ.

<details>
<summary><b>ການອັບເດດ, ພາສາ ແລະ ໝາຍເຫດການຕິດຕັ້ງເພີ່ມເຕີມ</b></summary>

Windows Search ເປັນທາງເລືອກ: ໃນ Windows ທີ່ຕັດບໍລິການອອກ (ເຊັ່ນ LTSC ທີ່ບໍ່ມີບໍລິການ Windows Search) ຂັ້ນຕອນນັ້ນຈະຖືກຂ້າມພ້ອມຄຳເຕືອນແທນທີ່ຈະເຮັດໃຫ້ການຕິດຕັ້ງລົ້ມເຫຼວ.

ຖ້າ UAC ຖາມລະຫັດຜ່ານຂອງ **ຜູ້ດູແລລະບົບຄົນອື່ນ**, ການຕັ້ງຄ່າສະເພາະຜູ້ໃຊ້ (ລາຍການເລີ່ມຕົ້ນ, scheduled tasks, ໂປຣໄຟລ໌ PowerShell, ສິດການຊອກຫາ) ຈະຍັງໄປຫາຜູ້ໃຊ້ທີ່ລົງຊື່ເຂົ້າໃຊ້ຢູ່ ບໍ່ແມ່ນຜູ້ດູແລທີ່ທ່ານພິມ.

**ອັບເດດອັດຕະໂນມັດ:** ຫຼັງຕິດຕັ້ງຄັ້ງທຳອິດ, task `WinRust-update` (ລັນເປັນ SYSTEM, ບໍ່ຖາມ UAC) ຈະກວດເວີຊັນຫຼ້າສຸດຕອນເປີດເຄື່ອງ ແລະ ທຸກຊົ່ວໂມງເມື່ອອອນໄລນ໌ (ພ້ອມລ້າງບ່ອນກັກກັນ 30 ມື້ຂອງ `rs-du`). ບັນທຶກການທຳງານ: `%ProgramData%\plugin-launcher\install.log` (ແຖວ `autoupdate:`).

**Build ຫຼ້າສຸດ:** ທຸກການ push ຂຶ້ນ `main` ຈະອັບໂຫຼດ **`WinRust`** (x64) ແລະ **`WinRust-arm64`** ໄວ້ໃນ **Actions → `build`**.

**ອັບເດດດ້ວຍມື:** ດາວໂຫຼດ `WinRust.exe` ໃໝ່, ລັນໃນສິດຜູ້ດູແລລະບົບ ແລ້ວກົດ **Update…** ໃນໜ້າທຳອິດ. ການຕັ້ງຄ່າ ແລະ ຄ່າ Windows ເດີມທີ່ບັນທຶກໄວ້ຈະຍັງຢູ່ຄືເກົ່າ.

**ພາສາ:** ຢູ່ມຸມລຸ່ມຂອງຕົວຕິດຕັ້ງມີລາຍການເລືອກພາສາ — English, Русский, 日本語, Português (Brasil), 简体中文, Čeština, Español, Deutsch, Français, Türkçe, 繁體中文（台灣）, 한국어, Українська, **ພາສາລາວ** (ຂໍ້ຄວາມໃດຍັງບໍ່ມີຄຳແປຈະສະແດງເປັນພາສາອັງກິດ). ທ່ານຍັງປ່ຽນໄດ້ຢູ່ **ຕັ້ງຄ່າແຖບ → Language** ແລະ **WinRust Settings → ປັບແຕ່ງສ່ວນຕົວ → ພາສາໜ້າຕ່າງໂປຣແກຣມ**. ຄ່າທີ່ເລືອກຖືກເກັບໄວ້ໃນ `%ProgramData%\WinRust\lang.txt` (`en`, `ru`, `ja`, `pt`, `zh`, `cs`, `es`, `de`, `fr`, `tr`, `zh-TW`, `ko`, `uk`, `lo`). ທຸກໂປຣແກຣມ WinRust ທີ່ເປີດຢູ່ຈະປ່ຽນພາສາພາຍໃນ 1 ວິນາທີໂດຍບໍ່ຕ້ອງຣີສະຕາດ.

</details>

<a id="antivirus-warnings"></a>
## ຄຳເຕືອນຈາກແອນຕີ້ໄວຣັສ

ແອນຕີ້ໄວຣັສບາງຕົວ (Kaspersky, ESET, ຫຼື ບາງເອັນຈິນໃນ VirusTotal) ອາດຈະແຈ້ງເຕືອນ `WinRust.exe` ຫຼື ລຶບບາງໂປຣແກຣມທີ່ແຕກອອກມາ. ນີ້ເປັນການຄາດເດົາແບບ heuristic ບໍ່ແມ່ນລາຍເຊັນມັນແວແທ້, ເນື່ອງຈາກ:

- ໄຟລ໌ exe ຍັງບໍ່ໄດ້ code-sign;
- ມັນບັນຈຸຫຼາຍໂປຣແກຣມໄວ້ໃນໄຟລ໌ດຽວແລ້ວແຕກອອກມາຕອນຕິດຕັ້ງ;
- ມັນເຮັດໜ້າທີ່ຂອງຕົວແທນ shell: ເລີ່ມໂປຣແກຣມຜ່ານ scheduled tasks, ຮັບປຸ່ມລັດ Win-key, ຢຸດ Explorer ແລະ Windows Search.

ວິທີກວດສອບໄຟລ໌ທີ່ທ່ານດາວໂຫຼດ:

- `Get-FileHash WinRust.exe` ຕ້ອງກົງກັບ hash ໃນ `manifest.txt` ຂອງເວີຊັນດຽວກັນ (ເຊັນດ້ວຍກະແຈຂອງໂປຣເຈັກ);
- ຊອສໂຄ້ດທັງໝົດຢູ່ໃນ repository ນີ້ ແລະ CI ຈະ build/test ທຸກການ push.

<a id="remove"></a>
## ການຖອນການຕິດຕັ້ງ

- ກົດ **ລຶບ WinRust (Remove WinRust)** ຢູ່ໜ້າທຳອິດຂອງຕົວຕິດຕັ້ງ ເພື່ອກູ້ຄືນທຸກຢ່າງ: Windows Search, ແຖບວຽກ, Explorer ແລະ ບໍລິການຕ່າງໆ ຈະກັບຄືນມາ.
- ຖ້າບໍ່ມີຕົວຕິດຕັ້ງ: ໄປທີ່ **Settings → Apps → Installed apps → WinRust → Uninstall**.
- ຖອນເທື່ອລະປລັກອິນ: `plugin-launcher uninstall <plugin>` (ເບິ່ງ [ຄຳສັ່ງ CLI](#command-line)).
- **ຖ້າໜ້າຈໍບໍ່ມີແຖບວຽກ ຫຼື ເດັສທັອບ:** ກົດ Ctrl+Alt+Del → Task Manager → Run new task → `explorer.exe`, ແລ້ວເປີດຕົວຕິດຕັ້ງກົດ Remove WinRust.

<a id="what-gets-installed"></a>
## ສິ່ງທີ່ຈະຖືກຕິດຕັ້ງ

<details>
<summary><b>ສະແດງທຸກສ່ວນປະກອບ ແລະ ສິ່ງທີ່ມັນປ່ຽນແປງໃນ Windows</b></summary>

| ປລັກອິນ | ສິ່ງທີ່ທ່ານຈະໄດ້ | ສິ່ງທີ່ມັນປ່ຽນແປງໃນ Windows |
|---|---|---|
| **rust-search** | ຄົ້ນຫາໄຟລ໌ທຸກໄດຣຟ໌ NTFS ດ້ວຍ Alt+Space. ໃຊ້ຮ່ວມກັບ topbar, Win+R ເປີດໂໝດ Run (ມີປະຫວັດ, ກົດ Tab ຕື່ມໂຟນເດີ, Ctrl+Shift+Enter ລັນສິດ admin). Win+S ແລະ Win+Q ກໍເປີດການຊອກຫາໄດ້. ມີເຄື່ອງຄິດເລກທັນທີ (`2+2*2`), `kill <name>`, ແລະ **ຮ້ານຄ້າ Mod** (ພິມ `mods`). ຄົ້ນຫາພາຍໃນໄຟລ໌ດ້ວຍ `text:phrase *.rs C:\folder` (ຮອງຮັບ plain text, PDF ແລະ Office). | ປິດບໍລິການ Windows Search, ບລັອກ SearchHost.exe, ເຊື່ອງປ່ອງຊອກຫາໃນແຖບວຽກ |
| **rtaskmgr-win32** | Task Manager (ເປີດດ້ວຍ Ctrl+Shift+Esc) ພ້ອມໜ້າ **Speed** (ໂປຣໄຟລ໌ Game/Work, ລ້າງ standby cache, ບລັອກໂຄສະນາ hosts, ແລະ ອື່ນໆ), **Startup** ແລະ **What's slow** (ກວດ DPC/interrupts, ໜ້າຕ່າງຄ້າງ, ດິສກ໌ຊ້າ, ເວລາບູດ). | ປ່ຽນເສັ້ນທາງ `taskmgr.exe` ມາທີ່ໂປຣແກຣມນີ້ (ບໍ່ແຕະຕ້ອງໄຟລ໌ລະບົບ). ຕິດຕັ້ງຕົວລ້າງດິສກ໌ **rs-du** ນຳ. |
| **topbar** | ແຖບວຽກສະໄຕລ໌ Windows 11: ໜ້າຕ່າງ, ໂມງ, ສຽງ, ເມນູ, ການແຈ້ງເຕືອນ, ປະຕິທິນ, ເດັສທັອບສະເໝືອນ, ວິດເຈັດ CPU/RAM/GPU, ແລະ ເຄື່ອງມືຖ່າຍພາບໜ້າຈໍ/ບັນທຶກວິດີໂອ (Win+Shift+S / Win+Shift+R). | ເຊື່ອງແຖບວຽກເດີມ. ຕິດຕັ້ງ **reshell** (ປຸ່ມລັດ Win+Ctrl+1/2/3, Win+`, Win+D/I/E), **rs-du**, ແລະ PowerShell profile block (`zoxide`, `grep`, `ll`, `cat`). |
| **rust-explorer** | ຕົວຈັດການໄຟລ໌ແບບມີແທັບ ແລະ ເດັສທັອບ. ຖັງຂີ້ເຫຍື້ອ, WSL, OneDrive, Open in Terminal/VS Code, ເຄື່ອງມືສຳເນົາໄວ ແລະ **Compress to ZIP / Extract here** (ZIP/7z). | ໂຟນເດີ ແລະ ໄດຣຟ໌ຈະເປີດໃນໂປຣແກຣມນີ້; **Explorer ຢຸດເປັນ shell ຫຼັກ** (ຕ້ອງໃຊ້ຄູ່ກັບ topbar). |
| **rust-explorer-app** | ສະເພາະຕົວຈັດການໄຟລ໌ rust-explorer ຄຽງຄູ່ກັບແຖບວຽກ Windows ປົກກະຕິ (ບໍ່ຕ້ອງໃຊ້ topbar). | ບໍ່ປ່ຽນຫຍັງ ນອກຈາກໄຟລ໌ ແລະ ທາງລັດ |
| **wiztree** | ແຜນຜັງວິເຄາະພື້ນທີ່ດິສກ໌ ("WinRust Disk" ໃນ Start) | ບໍ່ປ່ຽນຫຍັງ ນອກຈາກໄຟລ໌ ແລະ ທາງລັດ |
| **photoview** | ຕົວເບິ່ງຮູບຄວາມໄວສູງ | ເພີ່ມໃສ່ເມນູ "Open with" (ບໍ່ໄດ້ຕັ້ງເປັນແອັບເລີ່ມຕົ້ນ) |
| **wintools** | ບັນທຶກຂໍ້ຄວາມ (Notepad), ເຄື່ອງຄິດເລກ, Registry Editor, Event Viewer, Device Manager, Disk Management, Media Player ແລະ ການແຈ້ງເຕືອນຂອງຕົນເອງ | ປ່ຽນແທນໂປຣແກຣມເດີມຜ່ານ IFEO; ຖອນການຕິດຕັ້ງແລ້ວຈະກັບຄືນເດີມ |
| **rust-settings** | ການຕັ້ງຄ່າທີ່ຂຽນດ້ວຍ Rust: ຈໍພາບ, ສຽງ, ພະລັງງານ, ເຄືອຂ່າຍ/Wi-Fi/VPN/Proxy/Hotspot, Bluetooth, ແອັບ, Windows Update, ລ້າງດິສກ໌, ທີມ, Topbar, ເມນູຄລິກຂວາ, ຄວາມປອດໄພ, ພາບພື້ນຫຼັງວິດີໂອ (Live wallpapers) ແລະ ອື່ນໆ | ບໍ່ປ່ຽນຫຍັງ ນອກຈາກໄຟລ໌ ແລະ ທາງລັດ. Win+I ຈະເປີດໜ້າຕ່າງນີ້ |
| **rust-shortcuts** | ຕັ້ງຄ່າປຸ່ມລັດ (`WinRust Shortcuts` ໃນ Start) ສຳລັບ 6 ເຄື່ອງມື WinRust ພ້ອມກວດສອບປຸ່ມຊ້ຳ ແລະ ໂຫຼດຄືນທັນທີ | ບໍ່ປ່ຽນຫຍັງ ນອກຈາກໄຟລ໌, ທາງລັດ ແລະ `%APPDATA%\WinRust\shortcuts.txt` |
| **voice-input** | ການປ້ອນດ້ວຍສຽງ TinyASR ໃນເຄື່ອງ (`WinRust Voice Input` ໃນ Start) ພ້ອມດາວໂຫຼດໂມເດວພາສາຕາມຄວາມຕ້ອງການ. | ບໍ່ປ່ຽນຫຍັງໃນລະບົບ ນອກຈາກໄຟລ໌, ທາງລັດ ແລະ ໂມເດວທີ່ເລືອກດາວໂຫຼດ. |
| **debloat** | ປິດ telemetry, diagnostics, Copilot, Recall, ໂຄສະນາໃນ Start, Edge ເບື້ອງຫຼັງ | ບໍລິການ, scheduled tasks ແລະ registry policies; ກູ້ຄືນໄດ້. **ຜ່ານ CLI ເທົ່ານັ້ນ:** `install debloat --yes` |
| **purge** | ລຶບແອັບສ່ວນເກີນແບບ Tiny11 (Clipchamp, News, Weather, Xbox overlays, Teams, Cortana, Widgets, Skype...) | **ກູ້ຄືນບໍ່ໄດ້ (IRREVERSIBLE).** **ຜ່ານ CLI ເທົ່ານັ້ນ:** `install purge --yes` |

ທຸກການປ່ຽນແປງ (ຍົກເວັ້ນ `purge`) ສາມາດກູ້ຄືນໄດ້ໝົດເມື່ອຖອນການຕິດຕັ້ງ.

</details>

<a id="styles"></a>
## ຮູບແບບ (Styles)

ກົດໄອຄອນເຟືອງຢູ່ປາຍຊ້າຍຂອງແຖບວຽກເພື່ອເປີດ **Bar settings**; ຮູບແບບທີ່ເລືອກຈະນຳໃຊ້ທັນທີກັບແຖບວຽກ, rust-explorer ແລະ ປ່ອງຊອກຫາ (Alt+Space):

| ຮູບແບບ | ໜ້າຕາ |
|---|---|
| **Normal** | ສີຟ້າ Windows 11, ແຖບຢູ່ດ້ານລຸ່ມ |
| **Terminal** | ສີຂຽວເທິງພື້ນດຳ, ຟອນ Consolas, ມຸມສີ່ຫຼ່ຽມ |
| **Floating dock** | ແຖບມົນລອຍຢູ່ກາງຈໍ; ໜ້າຕ່າງຂະຫຍາຍເຕັມຈໍໄດ້ເຕັມພື້ນທີ່ |
| **Tiling** | ແຖບບາງຢູ່ດ້ານເທິງ, ສີເນັ້ນ amber; ຈັດລຽງໜ້າຕ່າງຄຽງຂ້າງກັນໄດ້ |
| **White road** | ສີງາຊ້າງແຈ້ງຕັດສີທອງ ພ້ອມລາຍສາມຫຼ່ຽມ low-poly |
| **Ruby** | ສີແດງທັບທິມເຂັ້ມ ພ້ອມໄລ່ສີ ແລະ ຄວາມເງົາອ່ອນໆ |
| **Windows 98** (BETA) | ສີເທົາຄລາສຊິກ, ມຸມສີ່ຫຼ່ຽມ, ຟອນ Tahoma ພ້ອມຂອບນູນ 3D |
| **Windows 7** (BETA) | ສີຟ້າແກ້ວແບບ Aero ພ້ອມຂໍ້ຄວາມສີຂາວ |
| **Oxid** (BETA; ໂດຍ [@bloodyhill](https://github.com/bloodyhill)) | Liquid Glass dock ທີ່ເຣັນເດີດ້ວຍ GPU |

<a id="benchmark"></a>
## ຜົນທົດສອບຄວາມໄວ (Benchmark)

ຜົນວັດແທກເທິງເຄື່ອງດຽວ (Windows 11 IoT Enterprise 10.0.26300, RTX 4060 Laptop, NTFS):

<p align="center"><img src="docs/screenshots/benchmark.webp" alt="ກຣາຟທົດສອບຄວາມໄວ WinRust: ຄົ້ນຫາໄວຂຶ້ນ 185×, ບີບອັດ ZIP ໄວຂຶ້ນ 64×, ໃຊ້ໜ່ວຍຄວາມຈຳໜ້ອຍລົງ 8× ແລະ ເປີດໂຟນເດີໄວຂຶ້ນ 7×" width="100%"></p>

| ລາຍການ | Windows | WinRust | ຄວາມແຕກຕ່າງ |
|---|---:|---:|---:|
| ຄົ້ນຫາໄຟລ໌ທົ່ວໄດຣຟ໌ C: (`dir /s` vs rust-search) | 8,340 ms | 45 ms | **185×** |
| ເປີດໜ້າຕ່າງໂຟນເດີ | 420 ms | 60 ms | **7×** |
| ໜ່ວຍຄວາມຈຳ shell (4 ໂປຣເຊສ vs explorer.exe) | 366 MB | 46 MB | **8×** |
| ບີບອັດ 5,000 ໄຟລ໌ເປັນ ZIP | 48.4 s | 0.75 s | **64×** |

ສະຫຼຸບສັ້ນໆ: **ໄວຂຶ້ນ ຫຼື ນ້ອຍລົງ 61–99% ໃນການທົດສອບຄວາມໄວ/ຂະໜາດ, ແລະ ກິນ CPU ຕອນພັກເຄື່ອງເທົ່າກັນ.**

<a id="community"></a>
## ຊຸມຊົນ

<p align="center">
  <a href="https://discord.gg/5H4r7kBsxP"><img src="https://img.shields.io/badge/Discord-WinRust%20community-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Discord" height="42"></a>
</p>
<p align="center">ຖາມ-ຕອບ, ຂໍຄວາມຊ່ວຍເຫຼືອ, ແລກປ່ຽນແນວຄວາມຄິດ ໃນພາສາອັງກິດ ແລະ ລັດເຊຍ.</p>

- **ພົບ bug ຫຼື ຢາກຂໍຟີເຈີ?** [ເປີດ issue](https://github.com/HuhDept/WinRust/issues/new).
- **ຍິນດີຮັບ Pull Requests.** ໜຶ່ງການແກ້ໄຂ ຫຼື ໜຶ່ງຟີເຈີຕໍ່ PR, build ແລະ test ໃຫ້ຜ່ານ (`cargo test --workspace`).
- **ການແປພາສາ** ຢູ່ໃນໂຄ້ດໂດຍກົງ: macros `t!` / `tf!` ໃນ `common/`.

<a id="star-history"></a>
## ປະຫວັດດາວ (Star History)

<p align="center">
  <a href="https://star-history.com/#HuhDept/WinRust&amp;Date">
    <picture>
      <source media="(prefers-color-scheme: dark)" srcset="https://api.star-history.com/svg?repos=HuhDept/WinRust&amp;type=Date&amp;theme=dark">
      <source media="(prefers-color-scheme: light)" srcset="https://api.star-history.com/svg?repos=HuhDept/WinRust&amp;type=Date">
      <img alt="Star history chart for HuhDept/WinRust" src="https://api.star-history.com/svg?repos=HuhDept/WinRust&amp;type=Date" width="100%">
    </picture>
  </a>
</p>

<a id="contributors"></a>
## ຜູ້ຮ່ວມພັດທະນາ

<p align="center">ຂອບໃຈທຸກຄົນທີ່ຊ່ວຍສ້າງ WinRust — ແລະ ສະບັບແປພາສາລາວໂດຍ <a href="https://github.com/bounkirdni-2025"><b>BoneNI (@bounkirdni-2025)</b></a>.</p>
<p align="center">
  <a href="https://github.com/HuhDept/WinRust/graphs/contributors">
    <img src="https://contrib.rocks/image?repo=HuhDept/WinRust" alt="WinRust contributors">
  </a>
</p>

<a id="for-developers"></a>
## ສຳລັບນັກພັດທະນາ

### ໂຄງສ້າງການເຮັດວຽກ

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
  end

  subgraph tools["Apps and tools"]
    taskmgr["rtaskmgr-win32"]
    rsdu["rs-du"]
    wintools["wintools"]
    settings["rust-settings"]
    shortcuts["rust-shortcuts"]
  end

  installer --> topbar
  installer --> explorer
  installer --> search
  installer --> taskmgr
  installer --> wintools
  installer --> settings
  installer --> shortcuts

  topbar --> reshell
  topbar --> rsdu
  explorer --> rsshell
  search --> launcher
  taskmgr --> rsdu
```

### ໂຄງສ້າງໂຟນເດີ

```
src/            ຕົວຕິດຕັ້ງ (plugin-launcher.exe)
  main.rs         ຕາຕະລາງ PLUGINS: ຊື່, ຂໍ້ຄວາມ, ຟັງຊັນຕິດຕັ້ງ/ຖອນ, ໄອຄອນ
  install/        ສິ່ງທີ່ແຕ່ລະປລັກອິນປ່ຽນແປງ ແລະ ວິທີກູ້ຄືນ
  cli.rs, ui.rs   CLI ແລະ ໜ້າຕ່າງ UI
common/         winrust-common: ສະຫຼັບພາສາ (t!/tf!: 14 ພາສາ ລວມ lo), ທີມ, reg parser, MFT reader
plugins/        ຊອສໂຄ້ດຂອງແຕ່ລະປລັກອິນ
ReShell/        reshell (ປຸ່ມລັດເດັສທັອບ ແລະ ຕົວປ້ອງກັນ topbar)
payload.txt     ລາຍຊື່ exe ທີ່ຝັງໃນຕົວຕິດຕັ້ງ
payload/        exe ທີ່ build ແລ້ວ (ບໍ່ຢູ່ໃນ git)
scripts/        build, update, release
```

### ການເພີ່ມພາສາ

`t!("русский", "english", ja: "日本語", pt: "português", zh: "中文", ko: "한국어", uk: "українська", lo: "ພາສາລາວ")` ແລະ `tf!(…)` ຈະສົ່ງຄືນຂໍ້ຄວາມຕາມພາສາປັດຈຸບັນ. ພາສາລັດເຊຍ ແລະ ອັງກິດແມ່ນບັງຄັບ; ພາສາອື່ນເປັນທາງເລືອກ ແລະ ຈະສະແດງພາສາອັງກິດເມື່ອຍັງບໍ່ມີຄຳແປ. ລາຍຊື່ພາສາແມ່ນ `Lang` enum ໃນ `common/src/i18n.rs`.

### ການ Build

ຕ້ອງການ Windows x64, Rust stable (1.95+) ພ້ອມ MSVC toolchain:
```powershell
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```
ຜົນລັບ: `target\release\plugin-launcher.exe` (ພ້ອມທຸກປລັກອິນພາຍໃນ). ການທົດສອບ: `cargo test --workspace` (ແລະ `cargo test` ໃນ `plugins\rust-search`).

<a id="command-line"></a>
### ຄຳສັ່ງ CLI

ລັນຈາກ Terminal **ໃນສິດຜູ້ດູແລລະບົບ**:
```
plugin-launcher list
plugin-launcher install <plugin>... --yes
plugin-launcher install <plugin>...|all --dry-run --json
plugin-launcher update <plugin>|all
plugin-launcher uninstall <plugin>
plugin-launcher rollback --yes
plugin-launcher try [minutes]
plugin-launcher autoupdate
```

<a id="license"></a>
## ໃບອະນຸຍາດ (License)

ໃຊ້ໃບອະນຸຍາດ [MIT](LICENSE-MIT) ຫຼື [Apache-2.0](LICENSE-APACHE) ຕາມທີ່ທ່ານເລືອກ.

---

<p align="center">
  <img src="assets/logo.svg" alt="" width="42"><br>
  <sub>ສ້າງດ້ວຍ Rust · <a href="https://discord.gg/5H4r7kBsxP">Discord</a> · <a href="https://github.com/HuhDept/WinRust/issues/new">ລາຍງານ bug</a> · ກົດ Star ຖ້າ WinRust ຊ່ວຍທ່ານໄດ້</sub>
</p>
