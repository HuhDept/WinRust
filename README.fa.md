<div dir="rtl">

<p align="center"><img src="assets/logo.svg" alt="WinRust" width="120"></p>

<h1 align="center">WinRust</h1>

<p align="center"><b>ویندوز شما، بدون اضافات.</b><br>تسکبار، فایل‌منیجر (File Explorer)، جستجوی فایل و تسک‌منیجر بازنویسی‌شده با Rust: بومی (native)، کم‌حجم و فوق‌سریع.</p>

<p align="center">
  <a href="https://github.com/HuhDept/WinRust/releases/latest"><img src="https://img.shields.io/github/v/release/HuhDept/WinRust?style=for-the-badge&logo=github&label=release&color=B7410E" alt="Latest release"></a>
  <a href="https://github.com/HuhDept/WinRust/releases"><img src="https://img.shields.io/github/downloads/HuhDept/WinRust/total?style=for-the-badge&label=downloads&color=0078D4" alt="Downloads"></a>
  <a href="https://github.com/HuhDept/WinRust/actions/workflows/build.yml"><img src="https://img.shields.io/github/actions/workflow/status/HuhDept/WinRust/build.yml?branch=main&style=for-the-badge&logo=githubactions&logoColor=white&label=build" alt="Build"></a>
  <a href="https://discord.gg/5H4r7kBsxP"><img src="https://img.shields.io/badge/Discord-join-5865F2?style=for-the-badge&logo=discord&logoColor=white" alt="Discord"></a>
</p>
<p align="center">
  <img src="https://img.shields.io/badge/Windows-10%20%7C%2011%20x64-0078D4?style=flat-square" alt="Windows 10 | 11 x64">
  <img src="https://img.shields.io/badge/made%20with-Rust-B7410E?style=flat-square&logo=rust&logoColor=white" alt="Rust">
  <img src="https://img.shields.io/badge/no-.NET%20%C2%B7%20Electron-6E5494?style=flat-square" alt="No .NET, no Electron">
  <img src="https://img.shields.io/badge/license-MIT%20%7C%20Apache--2.0-555?style=flat-square" alt="License">
</p>

<p align="center">
  <a href="https://github.com/HuhDept/WinRust/releases/latest"><b>دانلود WinRust.exe</b></a> ·
  <a href="#نصب">نصب</a> ·
  <a href="#امکانات-و-اجزا">اجزای برنامه</a> ·
  <a href="#بنچمارک">بنچمارک</a> ·
  <a href="#انجمن">انجمن</a> ·
  <a href="https://discord.gg/5H4r7kBsxP">Discord</a> ·
  <a href="CODE_SIGNING.md">سیاست امضای کد</a>
</p>

<p align="center"><a href="README.md">English</a> · <a href="README.ru.md">Русский</a> · <a href="README.uk.md">Українська</a> · <a href="README.ja.md">日本語</a> · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.zh.md">简体中文</a> · <a href="README.zh-TW.md">繁體中文（台灣）</a> · <a href="README.ko.md">한국어</a> · <a href="README.es.md">Español</a> · <a href="README.fr.md">Français</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.de.md">Deutsch</a> · <b>فارسی</b></p>

<p align="center"><img src="docs/screenshots/taskbar.webp" alt="دسکتاپ WinRust در تم Normal" width="100%"></p>

> [!WARNING]
> **ابتدا این را بخوانید.** WinRust سرویس Windows Search را غیرفعال می‌کند، تسکبار پیش‌فرض را مخفی می‌کند و می‌تواند Explorer را از حالت shell خارج کند. فایل اجرایی هنوز code-sign نشده است، بنابراین SmartScreen ممکن است هشدار دهد. قبل از اعمال تغییرات، نصب‌کننده تلاش می‌کند یک Restore Point بسازد؛ پیشنهاد می‌شود ابتدا روی سیستم آزمایشی یا ماشین مجازی (VM) تست کنید.
>
> فقط از [GitHub Releases](https://github.com/HuhDept/WinRust/releases) دانلود کنید.

> [!IMPORTANT]
> **اعلامیه آموزش هوش مصنوعی.** این پروژه اجازه آموزش مدل‌های Anthropic روی کدها، مستندات، issueها و PRهای WinRust را نمی‌دهد. متن کامل در [ANTHROPIC-AI-TRAINING-REFUSAL.md](ANTHROPIC-AI-TRAINING-REFUSAL.md).

## چرا WinRust؟

<p align="center"><b>۱۸۵ برابر</b> جستجوی سریع‌تر · <b>۴۶ مگابایت</b> مصرف رم کل shell · <b>۱۳</b> تم · <b>۱۶</b> زبان</p>

| ویژگی | توضیح |
| :--- | :--- |
| **سریع** | باز شدن پنجره پوشه در `60 ms` به‌جای `420 ms`؛ جستجو در کل درایو `C:` فقط در `45 ms`. |
| **سبک** | کل shell فقط `46 MB` رم مصرف می‌کند؛ در مقابل `366 MB` در `explorer.exe`. |
| **بومی (Native)** | برنامه‌های کوچک Win32 بدون `.NET` و بدون `Electron`. |
| **قابل بازگشت** | تمام مقادیر قبل از تغییر ذخیره می‌شوند و هنگام Uninstall با یک کلیک برمی‌گردند. |
| **شخصی‌سازی کامل** | ۱۳ تم آماده، رنگ‌های دلخواه، قرارگیری تسکبار روی هر لبه، ۱۶ زبان از جمله فارسی + تقویم جلالی. |
| **همراه جامعه** | پشتیبانی، ایده و بحث در [Discord](https://discord.gg/5H4r7kBsxP). |

## نصب

1. فایل `WinRust.exe` را از [آخرین نسخه منتشرشده](https://github.com/HuhDept/WinRust/releases/latest) دانلود کنید (Windows 10/11 x64).
2. برنامه را با دسترسی Administrator اجرا کنید.
3. اجزای موردنظر خود را انتخاب کرده و روی **Install** بزنید.
4. برای امتحان بدون نصب، گزینه **Try for 15 minutes without installing** تسکبار، منوی استارت و تنظیمات سریع را از یک پوشه موقت اجرا می‌کند و سپس همه چیز را به حالت قبل برمی‌گرداند.

### تغییر زبان و تقویم جلالی

- زبان فارسی (`fa`) از منوی زبان نصب‌کننده، تنظیمات تسکبار (**Bar settings → Language**) یا بخش **Personalization → Interface language** در `rust-settings` قابل انتخاب است.
- تنظیم انتخاب‌شده در `%ProgramData%\WinRust\lang.txt` ذخیره می‌شود و تمام برنامه‌های WinRust بلافاصله تغییر می‌کنند.
- تنظیمات تقویم در `%ProgramData%\WinRust\calendar.txt` و در بخش **Personalization** برنامه `rust-settings` قرار دارد:
  - **حالت تقویم و اولویت:** خودکار (مطابق زبان) / هر دو (اولویت: جلالی) / فقط جلالی / هر دو (اولویت: میلادی) / فقط میلادی
  - **ارقام فارسی در تقویم جلالی:** روشن / خاموش
  - **تاریخ جلالی در ساعت تسکبار:** خودکار / روشن / خاموش
  - **تاریخ جلالی در فایل‌منیجر:** خودکار / روشن / خاموش

## حذف برنامه

- دکمه **Remove WinRust** در صفحه اول نصب‌کننده تمام تغییرات را به حالت اولیه برمی‌گرداند.
- بدون نصب‌کننده: **Settings → Apps → Installed apps → WinRust → Uninstall**.
- اگر دسکتاپ یا تسکبار ناپدید شد: `Ctrl+Alt+Del` ← **Task Manager** ← **Run new task** ← `explorer.exe`.

## اجزای برنامه

- **`topbar`** — تسکبار سبک ویندوز 11 با آیکون‌ها، ساعت، تقویم (با پشتیبانی کامل تقویم جلالی و راست‌به‌چپ)، نوتیفیکیشن، صدا، منوی استارت و ویجت‌ها.
- **`rust-explorer`** — فایل‌منیجر با تب، Quick Access، موتور ZIP/7z سریع، تاریخ جلالی اختیاری و دسکتاپ.
- **`rust-search`** — جستجوی فوق‌سریع روی درایوهای NTFS با `Alt+Space` و حالت Run (`Win+R`).
- **`rtaskmgr-win32`** — تسک‌منیجر سبک (`Ctrl+Shift+Esc`) به همراه ابزار پاکسازی دیسک `rs-du`.
- **`rust-settings`** — تنظیمات بومی WinRust شامل نمایشگر، صدا، شبکه، تم، زبان و تقویم.
- **`wintools`** — نوت‌پد، ماشین‌حساب، Registry Editor، Event Viewer، Device Manager، Disk Management و پخش‌کننده رسانه.
- **`wiztree`** — نقشه مصرف فضای دیسک.
- **`photoview`** — نمایشگر عکس سریع.
- **`rust-shortcuts`** — مدیریت شورتکات‌های کیبورد.

## بنچمارک

| مورد | ویندوز | WinRust | تفاوت |
| :--- | ---: | ---: | ---: |
| جستجوی کل درایو `C:` (`dir /s` در مقابل `rust-search`) | `8,340 ms` | `45 ms` | **۱۸۵ برابر** |
| باز کردن پنجره پوشه | `420 ms` | `60 ms` | **۷ برابر** |
| مصرف رم shell | `366 MB` | `46 MB` | **۸ برابر کمتر** |
| فشرده‌سازی ۵٬۰۰۰ فایل در ZIP | `48.4 s` | `0.75 s` | **۶۴ برابر** |

## برای توسعه‌دهندگان

نیازمندی‌ها: Windows x64 و Rust stable (نسخه 1.95 یا جدیدتر) با toolchain مربوط به MSVC.

```powershell
# بیلد کامل (پلاگین‌ها -> payload -> نصب‌کننده)
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1

# بررسی کاتالوگ‌های ترجمه
python -X utf8 scripts/check-locales.py

# اجرای تست‌های واحد ماژول‌های مشترک (از جمله تقویم جلالی و i18n)
cargo test -p winrust-common --lib -- jalali i18n locales plural
```

## مجوز (License)

تحت هر کدام از مجوزهای [MIT](LICENSE-MIT) یا [Apache-2.0](LICENSE-APACHE) به انتخاب شما منتشر شده است.

</div>
