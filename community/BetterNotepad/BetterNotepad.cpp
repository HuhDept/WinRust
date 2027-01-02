// BetterNotepad: Notepad, rewritten to save everything by itself and never ask.
// One file, plain Win32 + GDI + the rich edit control that ships with Windows. Build with build.ps1.

#define UNICODE
#define _UNICODE
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <windowsx.h>
#include <commctrl.h>
#include <dwmapi.h>
#include <ole2.h>
#include <richedit.h>
#include <richole.h>
#include <shellapi.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <tom.h>
#include <uxtheme.h>
#include <wrl/client.h>
#include <emmintrin.h>
#include <intrin.h>
#include <algorithm>
#include <cstdint>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>

using Microsoft::WRL::ComPtr;
using std::string;
using std::vector;
using std::wstring;

static const wchar_t* kClass = L"BetterNotepadWindow";
static const wchar_t* kBoxClass = L"BetterNotepadRecent";
static const wchar_t* kTitle = L"Better Notepad";

enum { WM_APP_READY = WM_APP + 1 };
enum { TIMER_SAVE = 1, TIMER_STATUS, TIMER_FIND, TIMER_TOAST, TIMER_SESSION };

// Commands. The numbers are sent as WM_COMMAND by tests/test.py, so keep them in this order.
enum Cmd {
    C_NEW = 100, C_OPEN, C_RECENT, C_SAVE, C_CLOSETAB, C_FIND, C_NEXT, C_PREV, C_FINDCLOSE,
    C_ZOOMIN, C_ZOOMOUT, C_ZOOMRESET, C_NEXTTAB, C_PREVTAB,
};

// ---------------------------------------------------------------- state

enum Enc { UTF8, UTF8BOM, UTF16LE, UTF16BE, ANSI };
enum Eol { CRLF, LF, CR };

struct Tab {
    wstring path;                  // empty until a new note is first saved
    wstring title;
    bool note = false;             // we picked where it lives, so the tab is named after its first line
    HWND ed = nullptr;             // created the first time the tab is shown
    ComPtr<ITextDocument> doc;
    bool dirty = false, locked = false;   // locked: shown, but never written back
    Enc enc = UTF8;
    Eol eol = CRLF;
    FILETIME mtime{};
    bool backedUp = false;         // the version from before this session is safe in Backups
    ULONGLONG firstEdit = 0, lastEdit = 0;
    ULONGLONG saveCost = 0;        // ms the last save took; big files are saved less often
    int failures = 0;
    unsigned rev = 0;              // goes up with every edit
    LONG selA = 0, selB = 0, topLine = 0;  // restored when the tab is loaded
};

static HWND g_wnd;
static int g_dpi = 96;
static vector<std::unique_ptr<Tab>> g_tabs;
static int g_active = 0;
static bool g_veiled = true;       // blurred until the text is clicked; only ever set at launch
static bool g_loading = false;     // ignore change notifications we caused

static wstring g_home, g_notes, g_backups;   // settings folder, new notes, safety copies
static wstring g_notesHome;                  // where new notes go unless the user picks another folder

static const wchar_t* kFont = L"Consolas";
static const int kFontPt = 11;
static int g_zoom = 100;

static HFONT g_ui, g_uiSmall, g_glyph;
static wstring g_toast, g_pos, g_count;

// Dark, always.
static struct { COLORREF title, panel, edit, text, dim, hover, line, accent, warn; } g_t = {
    RGB(28,28,28), RGB(44,44,44), RGB(39,39,39), RGB(255,255,255), RGB(165,165,165),
    RGB(62,62,62), RGB(60,60,60), RGB(76,194,255), RGB(255,120,120) };

static bool g_finding = false;     // the find bar is open
static HWND g_findEdit;
static HBRUSH g_editBrush;
static vector<int> g_hits;         // where every match starts
static int g_hitLen = 0, g_cur = -1;
static LONG g_origin = 0;          // typing in the find box searches from here

// The active tab's text, kept for searching. fold is the lowercase copy.
static struct { const Tab* tab = nullptr; unsigned rev = 0; wstring text, fold; bool folded = false; } g_cache;

enum HitKind { H_NONE, H_TAB, H_TABX, H_NEW, H_MIN, H_MAX, H_CLOSE, H_CMD, H_TEXT, H_CAPTION };
struct Hit { HitKind kind = H_NONE; int i = 0; bool operator==(const Hit& o) const { return kind == o.kind && i == o.i; } };
static Hit g_hover, g_press;
static int g_tabScroll = 0, g_dragTab = -1, g_dragX = 0;
static bool g_dragging = false;

static void run(int cmd);
static void layout();
static void saveSession();
static void updateTitle();
static void openPath(const wstring& path);
static void closeRecent();
static void placeRecent();
static void refreshHits();

static int S(int v) { return MulDiv(v, g_dpi, 96); }
static Tab* cur() { return g_active >= 0 && g_active < (int)g_tabs.size() ? g_tabs[g_active].get() : nullptr; }

// ---------------------------------------------------------------- files

static wstring widen(const char* s, size_t n) {
    if (!n) return {};
    int len = MultiByteToWideChar(CP_UTF8, 0, s, (int)n, nullptr, 0);
    wstring w(len, 0);
    MultiByteToWideChar(CP_UTF8, 0, s, (int)n, w.data(), len);
    return w;
}
static string narrow(const wstring& w, UINT cp = CP_UTF8, BOOL* lossy = nullptr) {
    if (w.empty()) return {};
    int len = WideCharToMultiByte(cp, 0, w.data(), (int)w.size(), nullptr, 0, nullptr, nullptr);
    string s(len, 0);
    WideCharToMultiByte(cp, 0, w.data(), (int)w.size(), s.data(), len, nullptr, lossy);
    return s;
}

static bool readFile(const wstring& path, string& out, FILETIME* mtime = nullptr) {
    HANDLE f = CreateFileW(path.c_str(), GENERIC_READ, FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
                           nullptr, OPEN_EXISTING, FILE_FLAG_SEQUENTIAL_SCAN, nullptr);
    if (f == INVALID_HANDLE_VALUE) return false;
    LARGE_INTEGER size{};
    bool ok = GetFileSizeEx(f, &size) && size.QuadPart < 500ll * 1024 * 1024;
    if (ok) {
        if (mtime) GetFileTime(f, nullptr, nullptr, mtime);
        out.resize((size_t)size.QuadPart);
        DWORD got = 0;
        ok = out.empty() || (ReadFile(f, out.data(), (DWORD)out.size(), &got, nullptr) && got == out.size());
    } else SetLastError(ERROR_FILE_TOO_LARGE);
    DWORD err = GetLastError();
    CloseHandle(f);
    SetLastError(err);
    return ok;
}

// Overwrites in place, so links, permissions and the creation date survive. The file is only
// shortened after the new contents are in it.
static bool writeFile(const wstring& path, const string& data, FILETIME* mtime = nullptr, bool isNew = false) {
    HANDLE f = CreateFileW(path.c_str(), GENERIC_WRITE | FILE_READ_ATTRIBUTES, FILE_SHARE_READ, nullptr,
                           isNew ? CREATE_NEW : OPEN_ALWAYS, FILE_ATTRIBUTE_NORMAL, nullptr);
    if (f == INVALID_HANDLE_VALUE) return false;
    DWORD put = 0;
    bool ok = (data.empty() || (WriteFile(f, data.data(), (DWORD)data.size(), &put, nullptr) && put == data.size()))
              && SetEndOfFile(f);
    if (!CloseHandle(f)) ok = false;
    WIN32_FILE_ATTRIBUTE_DATA a;
    if (ok && mtime && GetFileAttributesExW(path.c_str(), GetFileExInfoStandard, &a)) *mtime = a.ftLastWriteTime;
    return ok;
}

static bool fileTime(const wstring& path, FILETIME& t) {
    WIN32_FILE_ATTRIBUTE_DATA a;
    if (!GetFileAttributesExW(path.c_str(), GetFileExInfoStandard, &a)) return false;
    t = a.ftLastWriteTime;
    return true;
}

static wstring fileName(const wstring& p) { size_t i = p.find_last_of(L"\\/"); return i == wstring::npos ? p : p.substr(i + 1); }
static wstring dirName(const wstring& p) { size_t i = p.find_last_of(L"\\/"); return i == wstring::npos ? L"" : p.substr(0, i); }
static bool samePath(const wstring& a, const wstring& b) { return CompareStringOrdinal(a.c_str(), -1, b.c_str(), -1, TRUE) == CSTR_EQUAL; }

static wstring fullPath(const wstring& p) {
    wchar_t buf[32768];
    DWORD n = GetFullPathNameW(p.c_str(), 32768, buf, nullptr);
    return n && n < 32768 ? wstring(buf, n) : p;
}

static wstring stamp() {
    SYSTEMTIME t; GetLocalTime(&t);
    wchar_t b[64];
    swprintf_s(b, L"%04d-%02d-%02d %02d.%02d.%02d", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    return b;
}

static wstring freeName(const wstring& dir, const wstring& base, const wstring& ext) {
    wstring p = dir + L"\\" + base + ext;
    for (int i = 2; GetFileAttributesW(p.c_str()) != INVALID_FILE_ATTRIBUTES; i++)
        p = dir + L"\\" + base + L" (" + std::to_wstring(i) + L")" + ext;
    return p;
}

// Auto-save overwrites without asking, so the first time it touches a file in a session (and
// whenever another program changed the file meanwhile) the version on disk is copied here first.
static void backup(const wstring& path) {
    SHCreateDirectoryExW(nullptr, g_backups.c_str(), nullptr);
    wstring to = freeName(g_backups, stamp() + L" " + fileName(path), L"");
    if (!CopyFileW(path.c_str(), to.c_str(), TRUE)) return;
    SetFileAttributesW(to.c_str(), FILE_ATTRIBUTE_NORMAL);

    // Names start with the date, so the oldest sort first. Keep 200 of them or 1 GB.
    struct Old { wstring name; ULONGLONG size; };
    vector<Old> all;
    ULONGLONG total = 0;
    WIN32_FIND_DATAW d;
    HANDLE h = FindFirstFileW((g_backups + L"\\????-??-?? ??.??.?? *").c_str(), &d);
    if (h == INVALID_HANDLE_VALUE) return;
    do {
        if (d.dwFileAttributes & FILE_ATTRIBUTE_DIRECTORY) continue;
        all.push_back({ d.cFileName, ((ULONGLONG)d.nFileSizeHigh << 32) | d.nFileSizeLow });
        total += all.back().size;
    } while (FindNextFileW(h, &d));
    FindClose(h);
    std::sort(all.begin(), all.end(), [](const Old& a, const Old& b) { return a.name < b.name; });
    for (size_t i = 0; i + 20 < all.size() && (all.size() - i > 200 || total > (1ull << 30)); i++) {
        DeleteFileW((g_backups + L"\\" + all[i].name).c_str());
        total -= all[i].size;
    }
}

// Bytes to text with bare \r line ends, which is what the edit control uses inside.
static wstring decode(const string& in, Enc& enc, Eol& eol, bool& binary) {
    wstring w;
    const char* p = in.data();
    size_t n = in.size();
    auto b = [&](size_t i) { return (unsigned char)p[i]; };
    if (n >= 2 && ((b(0) == 0xFF && b(1) == 0xFE) || (b(0) == 0xFE && b(1) == 0xFF))) {
        enc = b(0) == 0xFF ? UTF16LE : UTF16BE;
        w.resize((n - 2) / 2);
        memcpy(w.data(), p + 2, w.size() * 2);
        if (enc == UTF16BE) for (auto& c : w) c = _byteswap_ushort(c);
        if (n & 1) binary = true;
    } else {
        enc = UTF8;
        if (n >= 3 && b(0) == 0xEF && b(1) == 0xBB && b(2) == 0xBF) { enc = UTF8BOM; p += 3; n -= 3; }
        if (n) {
            w.resize(n);   // never more characters than bytes
            int len = MultiByteToWideChar(CP_UTF8, MB_ERR_INVALID_CHARS, p, (int)n, w.data(), (int)n);
            if (!len) {
                if (enc == UTF8BOM) binary = true;
                enc = ANSI;
                len = MultiByteToWideChar(GetACP() == CP_UTF8 ? 1252 : CP_ACP, 0, p, (int)n, w.data(), (int)n);
            }
            w.resize(len);
        }
    }
    size_t crlf = 0, lf = 0, cr = 0, out = 0;
    for (size_t i = 0; i < w.size(); i++) {
        wchar_t c = w[i];
        if (c == L'\r') {
            if (i + 1 < w.size() && w[i + 1] == L'\n') { i++; crlf++; } else cr++;
        } else if (c == L'\n') { lf++; c = L'\r'; }
        else if (!c) { binary = true; c = L' '; }
        w[out++] = c;
    }
    w.resize(out);
    eol = lf > crlf && lf >= cr ? LF : cr > crlf ? CR : CRLF;
    return w;
}

static string encode(const wstring& text, Enc& enc, Eol eol) {
    wstring w;
    if (eol == CRLF) {
        w.resize(text.size() + std::count(text.begin(), text.end(), L'\r'));
        wchar_t* o = w.data();
        for (wchar_t c : text) { *o++ = c; if (c == L'\r') *o++ = L'\n'; }
    } else {
        w = text;
        if (eol == LF) std::replace(w.begin(), w.end(), L'\r', L'\n');
    }
    if (enc == ANSI) {
        UINT cp = GetACP() == CP_UTF8 ? 1252 : GetACP();
        BOOL lossy = FALSE;
        string s = narrow(w, cp, &lossy);
        if (!lossy) return s;
        enc = UTF8;   // something was typed that the old encoding can't hold
    }
    if (enc == UTF16LE || enc == UTF16BE) {
        w.insert(w.begin(), (wchar_t)0xFEFF);
        if (enc == UTF16BE) for (auto& c : w) c = _byteswap_ushort(c);
        return string((const char*)w.data(), w.size() * 2);
    }
    return (enc == UTF8BOM ? "\xEF\xBB\xBF" : "") + narrow(w);
}

// ---------------------------------------------------------------- recent files

// Every file ever opened, newest first. On disk it's a log that only gets appended to:
// O = opened, T = title changed, D = forget it.
struct Recent { wstring path, title; };
static vector<Recent> g_recent;
static bool g_recentLoaded = false;

static wstring clean(wstring s) { for (auto& c : s) if (c < 32) c = L' '; return s; }

static wstring lowerKey(const wstring& p) {
    wstring k(p.size(), 0);
    if (!p.empty()) LCMapStringEx(LOCALE_NAME_INVARIANT, LCMAP_LOWERCASE, p.data(), (int)p.size(), k.data(), (int)k.size(), nullptr, nullptr, 0);
    return k;
}

static vector<wstring> split(const wstring& s, wchar_t sep) {
    vector<wstring> out;
    size_t a = 0;
    for (size_t i; (i = s.find(sep, a)) != wstring::npos; a = i + 1) out.push_back(s.substr(a, i - a));
    out.push_back(s.substr(a));
    return out;
}

static void loadRecent() {
    if (g_recentLoaded) return;
    g_recentLoaded = true;
    string raw;
    readFile(g_home + L"\\recent.log", raw);
    struct Entry { wstring path, title; size_t order; bool gone; };
    std::unordered_map<wstring, Entry> seen;
    size_t n = 0;
    for (auto& line : split(widen(raw.data(), raw.size()), L'\n')) {
        auto f = split(line, L'\t');
        if (f.size() < 3 || f[0].size() != 1) continue;
        n++;
        auto& e = seen[lowerKey(f[1])];
        if (f[0] == L"O") e = { f[1], f[2], n, false };
        else if (f[0] == L"T") e.title = f[2];
        else if (f[0] == L"D") e.gone = true;
    }
    vector<Entry> all;
    for (auto& kv : seen) if (!kv.second.gone && !kv.second.path.empty()) all.push_back(kv.second);
    std::sort(all.begin(), all.end(), [](const Entry& a, const Entry& b) { return a.order > b.order; });
    for (auto& e : all) g_recent.push_back({ e.path, e.title });

    if (n > 500 && n > g_recent.size() * 4) {   // mostly repeats by now: write it out short
        string s;
        for (size_t i = g_recent.size(); i--;) s += narrow(L"O\t" + g_recent[i].path + L"\t" + g_recent[i].title + L"\n");
        wstring tmp = g_home + L"\\recent.tmp";
        if (writeFile(tmp, s)) MoveFileExW(tmp.c_str(), (g_home + L"\\recent.log").c_str(), MOVEFILE_REPLACE_EXISTING);
    }
}

static void logRecent(wchar_t op, const wstring& path, const wstring& title) {
    if (path.empty()) return;
    HANDLE f = CreateFileW((g_home + L"\\recent.log").c_str(), FILE_APPEND_DATA, FILE_SHARE_READ, nullptr, OPEN_ALWAYS, 0, nullptr);
    if (f != INVALID_HANDLE_VALUE) {
        string s = narrow(wstring(1, op) + L"\t" + path + L"\t" + clean(title) + L"\n");
        DWORD put;
        WriteFile(f, s.data(), (DWORD)s.size(), &put, nullptr);
        CloseHandle(f);
    }
    if (!g_recentLoaded) return;
    auto it = std::find_if(g_recent.begin(), g_recent.end(), [&](const Recent& r) { return samePath(r.path, path); });
    if (op == L'T') { if (it != g_recent.end()) it->title = clean(title); return; }
    if (it != g_recent.end()) g_recent.erase(it);
    if (op == L'O') g_recent.insert(g_recent.begin(), { path, clean(title) });
}

// ---------------------------------------------------------------- the text control

static void invalidate(const RECT* r = nullptr) { InvalidateRect(g_wnd, r, FALSE); }

static void toast(const wstring& s) {
    g_toast = s;
    SetTimer(g_wnd, TIMER_TOAST, 6000, nullptr);
    invalidate();
}

static wstring getText(HWND ed) {
    GETTEXTLENGTHEX gl{ GTL_NUMCHARS | GTL_PRECISE, 1200 };
    LRESULT n = SendMessageW(ed, EM_GETTEXTLENGTHEX, (WPARAM)&gl, 0);
    if (n <= 0) return {};
    wstring w((size_t)n + 1, 0);
    GETTEXTEX gt{ (DWORD)(w.size() * 2), GT_DEFAULT, 1200, nullptr, nullptr };
    n = SendMessageW(ed, EM_GETTEXTEX, (WPARAM)&gt, (LPARAM)w.data());
    w.resize((size_t)std::max<LRESULT>(n, 0));
    return w;
}

struct Source { const char* p; size_t left; };
static DWORD CALLBACK feed(DWORD_PTR cookie, LPBYTE buf, LONG want, LONG* got) {
    auto& s = *(Source*)cookie;
    size_t n = std::min((size_t)want, s.left);
    memcpy(buf, s.p, n);
    s.p += n; s.left -= n;
    *got = (LONG)n;
    return 0;
}

static void setText(HWND ed, const wstring& w) {
    // Streaming says outright that this is plain text; the other ways of setting text would
    // interpret a file that happens to start with "{\rtf".
    Source s{ (const char*)w.data(), w.size() * 2 };
    EDITSTREAM es{ (DWORD_PTR)&s, 0, feed };
    SendMessageW(ed, EM_STREAMIN, SF_TEXT | SF_UNICODE, (LPARAM)&es);
}

static void setFormat(HWND ed, WPARAM scope, COLORREF color) {
    CHARFORMAT2W cf{};
    cf.cbSize = sizeof cf;
    cf.dwMask = CFM_FACE | CFM_SIZE | CFM_COLOR | CFM_BOLD | CFM_ITALIC | CFM_CHARSET;
    cf.yHeight = kFontPt * 20;
    cf.crTextColor = color;
    cf.bCharSet = DEFAULT_CHARSET;
    wcscpy_s(cf.szFaceName, kFont);
    SendMessageW(ed, EM_SETCHARFORMAT, scope, (LPARAM)&cf);
}

static void styleEditor(Tab& t) {
    bool was = g_loading;
    g_loading = true;
    SendMessageW(t.ed, EM_SETBKGNDCOLOR, 0, g_t.edit);
    setFormat(t.ed, SCF_DEFAULT, g_t.text);
    setFormat(t.ed, SCF_ALL, g_t.text);
    SetWindowTheme(t.ed, L"DarkMode_Explorer", nullptr);
    SendMessageW(t.ed, EM_SETMARGINS, EC_LEFTMARGIN | EC_RIGHTMARGIN, MAKELPARAM(S(10), S(6)));
    SendMessageW(t.ed, EM_SETZOOM, g_zoom, 100);
    g_loading = was;
}

static LRESULT CALLBACK editorProc(HWND h, UINT m, WPARAM w, LPARAM l, UINT_PTR, DWORD_PTR);

static void loadRichEdit() {
    static HMODULE lib = LoadLibraryExW(L"msftedit.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
    (void)lib;
}

static HWND makeEditor() {
    loadRichEdit();
    HWND ed = CreateWindowExW(0, MSFTEDIT_CLASS, L"", WS_CHILD | WS_VSCROLL | WS_CLIPSIBLINGS | ES_MULTILINE |
        ES_AUTOVSCROLL | ES_NOHIDESEL | ES_NOOLEDRAGDROP, 0, 0, 10, 10, g_wnd, nullptr, nullptr, nullptr);
    SendMessageW(ed, EM_SETTEXTMODE, TM_PLAINTEXT | TM_MULTILEVELUNDO | TM_MULTICODEPAGE, 0);
    SendMessageW(ed, EM_EXLIMITTEXT, 0, 0x7ffffffe);
    SendMessageW(ed, EM_SETUNDOLIMIT, 10000, 0);
    LRESULT lang = SendMessageW(ed, EM_GETLANGOPTIONS, 0, 0);
    SendMessageW(ed, EM_SETLANGOPTIONS, 0, lang & ~(IMF_DUALFONT | IMF_AUTOFONTSIZEADJUST | IMF_AUTOKEYBOARD));
    return ed;
}

static wstring firstLine(const wstring& s) {
    size_t a = s.find_first_not_of(L" \t\r\n");
    if (a == wstring::npos) return L"Untitled";
    return clean(s.substr(a, std::min<size_t>(s.find_first_of(L"\r\n", a) - a, 60)));
}

static void retitle(Tab& t) {
    if (!t.note || !t.ed || t.locked) return;
    wchar_t buf[301]{};
    TEXTRANGEW r{ { 0, 300 }, buf };
    SendMessageW(t.ed, EM_GETTEXTRANGE, 0, (LPARAM)&r);
    wstring s = firstLine(buf);
    if (s != t.title) { t.title = s; if (&t == cur()) updateTitle(); invalidate(); }
}

static void readInto(Tab& t) {
    g_loading = true;
    string raw;
    bool binary = false;
    wstring text;
    t.locked = false;
    if (!t.path.empty()) {
        if (readFile(t.path, raw, &t.mtime)) {
            text = decode(raw, t.enc, t.eol, binary);
            raw = {};
        } else {
            DWORD e = GetLastError();
            text = L"Can't open " + t.path + L"\r\r" + (e == ERROR_FILE_NOT_FOUND || e == ERROR_PATH_NOT_FOUND
                ? L"It isn't there anymore. It may have been moved, renamed or deleted."
                : e == ERROR_FILE_TOO_LARGE ? L"It's bigger than 500 MB."
                : L"Windows won't let this program read it, or another program is using it.");
            t.locked = true;
        }
    }
    // Looking for a font for every character is a fifth of the loading time, and ASCII never needs it.
    LRESULT lang = SendMessageW(t.ed, EM_GETLANGOPTIONS, 0, 0);
    bool ascii = std::all_of(text.begin(), text.end(), [](wchar_t c) { return c < 128; });
    if (ascii) SendMessageW(t.ed, EM_SETLANGOPTIONS, 0, lang & ~IMF_AUTOFONT);
    setText(t.ed, text);
    if (ascii) SendMessageW(t.ed, EM_SETLANGOPTIONS, 0, lang);
    // If the control changed anything on the way in, saving would damage the file. Don't.
    if (!t.locked && (binary || getText(t.ed) != text)) {
        t.locked = true;
        toast(L"This isn't a plain text file, so it's read-only here");
    }
    SendMessageW(t.ed, EM_SETREADONLY, t.locked, 0);
    SendMessageW(t.ed, EM_EMPTYUNDOBUFFER, 0, 0);
    t.dirty = false;
    t.rev++;
    g_loading = false;
}

static void ensureLoaded(Tab& t) {
    if (t.ed) return;
    t.ed = makeEditor();
    styleEditor(t);
    ComPtr<IRichEditOle> ole;
    if (SendMessageW(t.ed, EM_GETOLEINTERFACE, 0, (LPARAM)ole.GetAddressOf()) && ole) ole.As(&t.doc);
    readInto(t);
    CHARRANGE cr{ t.selA, t.selB };
    SendMessageW(t.ed, EM_EXSETSEL, 0, (LPARAM)&cr);
    SendMessageW(t.ed, EM_SETEVENTMASK, 0, ENM_CHANGE | ENM_SELCHANGE);
    SetWindowSubclass(t.ed, editorProc, 1, 0);
    DragAcceptFiles(t.ed, TRUE);
}

// ---------------------------------------------------------------- saving

static bool writeTab(Tab& t, const wstring& path, bool isNew) {
    Enc enc = t.enc;
    string data = encode(getText(t.ed), enc, t.eol);
    FILETIME ft{};
    if (!writeFile(path, data, &ft, isNew)) return false;
    t.enc = enc;
    t.mtime = ft;
    t.dirty = false;
    t.firstEdit = 0;
    t.failures = 0;
    return true;
}

// Saves the tab as a new file in the notes folder, or in the standard one if that can't be used
// (a chosen folder can be on a drive that isn't plugged in).
static bool writeNote(Tab& t, const wstring& base, const wstring& ext, wstring& path) {
    for (const wstring& dir : { g_notes, g_notesHome }) {
        SHCreateDirectoryExW(nullptr, dir.c_str(), nullptr);
        DWORD a = GetFileAttributesW(dir.c_str());
        if (a == INVALID_FILE_ATTRIBUTES || !(a & FILE_ATTRIBUTE_DIRECTORY)) continue;
        path = freeName(dir, base, ext);
        if (writeTab(t, path, true)) {
            if (!samePath(dir, g_notes)) toast(L"Couldn't save to " + g_notes + L", so this note is in " + dir);
            return true;
        }
    }
    return false;
}

// Writes the tab to disk if it has changes. last: there won't be another chance, so if the file
// can't be written, put the text in the notes folder instead.
static bool saveTab(Tab& t, bool last = false) {
    if (!t.dirty || t.locked || !t.ed) return true;
    ULONGLONG start = GetTickCount64();
    retitle(t);
    if (t.path.empty()) {
        GETTEXTLENGTHEX gl{ GTL_NUMCHARS, 1200 };
        if (!SendMessageW(t.ed, EM_GETTEXTLENGTHEX, (WPARAM)&gl, 0)) { t.dirty = false; t.firstEdit = 0; return true; }
        wstring p;
        if (!writeNote(t, stamp(), L".txt", p)) { t.lastEdit = start; toast(L"Couldn't save to " + g_notes); return false; }
        t.path = p;
        t.backedUp = true;
        logRecent(L'O', t.path, t.title);
        saveSession();      // now, so the tab comes back even if the PC dies this second
    } else {
        FILETIME now{};
        bool exists = fileTime(t.path, now);
        if (exists && (!t.backedUp || CompareFileTime(&now, &t.mtime))) { backup(t.path); t.backedUp = true; }
        if (!writeTab(t, t.path, false)) {
            if (!last && ++t.failures < 5) { t.lastEdit = start; return false; }
            wstring p;
            if (!writeNote(t, stamp() + L" " + fileName(t.path), L"", p)) { t.lastEdit = start; toast(L"Couldn't save " + t.title); return false; }
            toast(L"Couldn't write to " + t.path + L", so your changes are in " + p);
            t.path = p;
            t.title = fileName(p);
            t.note = false;
            logRecent(L'O', t.path, t.title);
        }
    }
    t.saveCost = GetTickCount64() - start;
    invalidate();
    return true;
}

static void saveSession() {
    WINDOWPLACEMENT wp{ sizeof wp };
    GetWindowPlacement(g_wnd, &wp);
    RECT r = wp.rcNormalPosition;
    bool max = wp.showCmd == SW_SHOWMAXIMIZED || (wp.showCmd == SW_SHOWMINIMIZED && (wp.flags & WPF_RESTORETOMAXIMIZED));
    wchar_t b[256];
    swprintf_s(b, L"window\t%d\t%d\t%d\t%d\t%d\n", r.left, r.top, r.right, r.bottom, max);
    wstring s = b;
    swprintf_s(b, L"zoom\t%d\n", g_zoom);
    s += b;
    if (!samePath(g_notes, g_notesHome)) s += L"notes\t" + g_notes + L"\n";
    for (auto& t : g_tabs) {
        if (t->path.empty()) continue;
        if (t->ed) {
            CHARRANGE cr;
            SendMessageW(t->ed, EM_EXGETSEL, 0, (LPARAM)&cr);
            t->selA = cr.cpMin; t->selB = cr.cpMax;
            t->topLine = (LONG)SendMessageW(t->ed, EM_GETFIRSTVISIBLELINE, 0, 0);
        }
        swprintf_s(b, L"tab\t%d\t%d\t%ld\t%ld\t%ld\t", t.get() == cur(), t->note, t->selA, t->selB, t->topLine);
        s += b + t->path + L"\t" + clean(t->title) + L"\n";
    }
    wstring tmp = g_home + L"\\session.tmp";
    if (writeFile(tmp, narrow(s))) MoveFileExW(tmp.c_str(), (g_home + L"\\session.txt").c_str(), MOVEFILE_REPLACE_EXISTING);
}

static WINDOWPLACEMENT g_place{ sizeof(WINDOWPLACEMENT) };

static void loadSession() {
    string raw;
    if (!readFile(g_home + L"\\session.txt", raw)) return;
    for (auto& line : split(widen(raw.data(), raw.size()), L'\n')) {
        auto f = split(line, L'\t');
        auto n = [&](size_t i) { return i < f.size() ? _wtoi(f[i].c_str()) : 0; };
        if (f[0] == L"window" && f.size() >= 6) {
            g_place.rcNormalPosition = { n(1), n(2), n(3), n(4) };
            g_place.showCmd = n(5) ? SW_SHOWMAXIMIZED : SW_SHOWNORMAL;
        } else if (f[0] == L"zoom") {
            g_zoom = std::clamp(n(1), 10, 500);
        } else if (f[0] == L"notes" && f.size() >= 2 && !f[1].empty()) {
            g_notes = f[1];
        } else if (f[0] == L"tab" && f.size() >= 8) {
            auto t = std::make_unique<Tab>();
            t->note = n(2);
            t->selA = n(3); t->selB = n(4); t->topLine = n(5);
            t->path = f[6];
            t->title = f[7];
            if (n(1)) g_active = (int)g_tabs.size();
            g_tabs.push_back(std::move(t));
        }
    }
}

// ---------------------------------------------------------------- tabs

static void updateTitle() {
    Tab* t = cur();
    SetWindowTextW(g_wnd, g_veiled || !t ? kTitle : (t->title + L" - " + kTitle).c_str());
}

// Another program changed the file and we have nothing unsaved: show the new version.
static void checkDisk(Tab& t) {
    FILETIME now;
    if (!t.ed || t.dirty || t.path.empty() || !fileTime(t.path, now) || !CompareFileTime(&now, &t.mtime)) return;
    CHARRANGE cr;
    SendMessageW(t.ed, EM_EXGETSEL, 0, (LPARAM)&cr);
    LRESULT top = SendMessageW(t.ed, EM_GETFIRSTVISIBLELINE, 0, 0);
    readInto(t);
    t.backedUp = false;
    SendMessageW(t.ed, EM_EXSETSEL, 0, (LPARAM)&cr);
    SendMessageW(t.ed, EM_LINESCROLL, 0, top - SendMessageW(t.ed, EM_GETFIRSTVISIBLELINE, 0, 0));
}

static void showActive() {
    Tab* t = cur();
    if (!t) return;
    updateTitle();
    if (g_veiled) { invalidate(); return; }
    bool fresh = !t->ed;
    ensureLoaded(*t);
    if (!fresh) checkDisk(*t);
    layout();
    if (fresh && t->topLine) {
        SendMessageW(t->ed, EM_LINESCROLL, 0, t->topLine - SendMessageW(t->ed, EM_GETFIRSTVISIBLELINE, 0, 0));
    }
    ShowWindow(t->ed, SW_SHOW);
    for (auto& o : g_tabs) if (o.get() != t && o->ed) ShowWindow(o->ed, SW_HIDE);
    if (g_finding) { g_origin = 0; refreshHits(); }
    else SetFocus(t->ed);
    SetTimer(g_wnd, TIMER_STATUS, 10, nullptr);
    invalidate();
}

static void activate(int i) {
    if (i < 0 || i >= (int)g_tabs.size()) return;
    if (Tab* old = cur()) saveTab(*old);
    g_active = i;
    showActive();
    SetTimer(g_wnd, TIMER_SESSION, 500, nullptr);
}

static void newTab() {
    auto t = std::make_unique<Tab>();
    t->note = true;
    t->title = L"Untitled";
    g_tabs.push_back(std::move(t));
    activate((int)g_tabs.size() - 1);
}

static bool isBlank(const Tab& t) { return t.path.empty() && !t.dirty; }

static void openPath(const wstring& raw) {
    wstring path = fullPath(raw);
    for (size_t i = 0; i < g_tabs.size(); i++)
        if (samePath(g_tabs[i]->path, path)) { logRecent(L'O', path, g_tabs[i]->title); activate((int)i); return; }
    auto t = std::make_unique<Tab>();
    t->path = path;
    t->title = fileName(path);
    loadRecent();       // a note goes by its first line; any other file is listed under its own name
    for (auto& r : g_recent) if (samePath(r.path, path)) { t->note = r.title != fileName(r.path); if (t->note) t->title = r.title; break; }
    logRecent(L'O', path, t->title);
    // Take the place of an untouched empty tab instead of leaving it behind.
    Tab* now = cur();
    if (now && isBlank(*now)) {
        if (now->ed) DestroyWindow(now->ed);
        g_tabs[g_active] = std::move(t);
        showActive();
        SetTimer(g_wnd, TIMER_SESSION, 500, nullptr);
    } else {
        g_tabs.push_back(std::move(t));
        activate((int)g_tabs.size() - 1);
    }
}

static void closeTab(int i) {
    if (i < 0 || i >= (int)g_tabs.size()) return;
    Tab& t = *g_tabs[i];
    if (!saveTab(t, true)) return;      // couldn't be saved anywhere: keep it
    if (t.note) logRecent(L'T', t.path, t.title);
    if (g_tabs.size() == 1) {
        g_tabs.clear();
        DestroyWindow(g_wnd);
        return;
    }
    if (t.ed) DestroyWindow(t.ed);
    g_cache.tab = nullptr;
    g_tabs.erase(g_tabs.begin() + i);
    if (i < g_active || g_active >= (int)g_tabs.size()) g_active--;
    showActive();
    saveSession();
}

static ComPtr<IFileDialog> fileDialog(bool save) {
    ComPtr<IFileDialog> d;
    CoCreateInstance(save ? CLSID_FileSaveDialog : CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&d));
    if (!d) return d;
    static const COMDLG_FILTERSPEC types[] = { { L"Text files", L"*.txt" }, { L"All files", L"*.*" } };
    d->SetFileTypes(2, types);
    d->SetFileTypeIndex(save ? 1 : 2);
    FILEOPENDIALOGOPTIONS o;
    d->GetOptions(&o);
    d->SetOptions(o | FOS_FORCEFILESYSTEM | FOS_DONTADDTORECENT | (save ? 0 : FOS_ALLOWMULTISELECT | FOS_FILEMUSTEXIST));
    return d;
}

static wstring itemPath(IShellItem* it) {
    wstring s;
    PWSTR p = nullptr;
    if (it && SUCCEEDED(it->GetDisplayName(SIGDN_FILESYSPATH, &p))) { s = p; CoTaskMemFree(p); }
    return s;
}

static void openDialog() {
    auto d = fileDialog(false);
    ComPtr<IFileOpenDialog> od;
    ComPtr<IShellItemArray> items;
    if (!d || d->Show(g_wnd) != S_OK || FAILED(d.As(&od)) || FAILED(od->GetResults(&items))) return;
    DWORD n = 0;
    items->GetCount(&n);
    for (DWORD i = 0; i < n; i++) {
        ComPtr<IShellItem> it;
        items->GetItemAt(i, &it);
        wstring p = itemPath(it.Get());
        if (!p.empty()) openPath(p);
    }
}

static void saveAs() {
    Tab* t = cur();
    if (!t || !t->ed) return;
    if (t->locked) { toast(L"This tab is read-only"); return; }
    auto d = fileDialog(true);
    if (!d) return;
    wstring name = t->title;
    for (auto& c : name) if (wcschr(L"\\/:*?\"<>|", c)) c = L' ';
    if (t->note) while (!name.empty() && (name.back() == L'.' || name.back() == L' ')) name.pop_back();
    d->SetFileName(name.c_str());
    d->SetDefaultExtension(L"txt");
    ComPtr<IShellItem> it;
    if (d->Show(g_wnd) != S_OK || FAILED(d->GetResult(&it))) return;
    wstring path = itemPath(it.Get());
    if (path.empty()) return;
    if (samePath(path, t->path)) { t->dirty = true; saveTab(*t); return; }
    if (GetFileAttributesW(path.c_str()) != INVALID_FILE_ATTRIBUTES) backup(path);
    if (!writeTab(*t, path, false)) { toast(L"Couldn't save to " + path); return; }
    wstring old = t->path;
    // If that file is open in another tab, that tab is now out of date: this one replaces it.
    for (size_t i = 0; i < g_tabs.size(); i++) {
        if (g_tabs[i].get() == t || !samePath(g_tabs[i]->path, path)) continue;
        if (g_tabs[i]->ed) DestroyWindow(g_tabs[i]->ed);
        g_tabs.erase(g_tabs.begin() + i);
        if ((int)i < g_active) g_active--;
        break;
    }
    if (t->note && !old.empty()) {      // it has a real home now, so the automatic copy is just clutter
        DeleteFileW(old.c_str());
        logRecent(L'D', old, L"");
    }
    t->path = path;
    t->title = fileName(path);
    t->note = false;
    t->backedUp = true;
    logRecent(L'O', path, t->title);
    updateTitle();
    saveSession();
    invalidate();
}

// ---------------------------------------------------------------- find

static void refreshCache(Tab& t) {
    if (g_cache.tab == &t && g_cache.rev == t.rev) return;
    g_cache.tab = &t;
    g_cache.rev = t.rev;
    g_cache.text = getText(t.ed);
    g_cache.folded = false;
}

static wstring boxText(HWND e) {
    wstring s(GetWindowTextLengthW(e) + 1, 0);
    s.resize(GetWindowTextW(e, s.data(), (int)s.size()));
    return s;
}

// Every place needle occurs, without overlaps. Checks eight positions at a time by looking for
// the needle's first and last characters.
static void findAll(const wstring& hay, const wstring& needle, vector<int>& out) {
    out.clear();
    size_t n = needle.size(), i = 0;
    if (!n || hay.size() < n) return;
    const wchar_t* h = hay.data();
    size_t last = hay.size() - n;
    const __m128i a = _mm_set1_epi16(needle[0]), z = _mm_set1_epi16(needle[n - 1]);
    size_t from = 0;
    while (i + 7 <= last) {
        __m128i x = _mm_cmpeq_epi16(a, _mm_loadu_si128((const __m128i*)(h + i)));
        __m128i y = _mm_cmpeq_epi16(z, _mm_loadu_si128((const __m128i*)(h + i + n - 1)));
        unsigned mask = _mm_movemask_epi8(_mm_and_si128(x, y));
        while (mask) {
            unsigned long bit;
            _BitScanForward(&bit, mask);
            mask &= ~(3u << bit);
            size_t p = i + bit / 2;
            if (p >= from && !wmemcmp(h + p, needle.data(), n)) { out.push_back((int)p); from = p + n; }
        }
        i += 8;
    }
    for (; i <= last; i++) if (i >= from && !wmemcmp(h + i, needle.data(), n)) { out.push_back((int)i); from = i + n; }
}

static void select(Tab& t, LONG a, LONG b) {
    CHARRANGE cr{ a, b };
    SendMessageW(t.ed, EM_EXSETSEL, 0, (LPARAM)&cr);
    // Bring it to the middle if it isn't comfortably on screen.
    RECT rc;
    GetClientRect(t.ed, &rc);
    POINTL p{}, q{};
    SendMessageW(t.ed, EM_POSFROMCHAR, (WPARAM)&p, a);
    int lh = S(20);
    LRESULT line = SendMessageW(t.ed, EM_EXLINEFROMCHAR, 0, a), next = SendMessageW(t.ed, EM_LINEINDEX, line + 1, 0);
    if (next > 0) { SendMessageW(t.ed, EM_POSFROMCHAR, (WPARAM)&q, next); if (q.y > p.y) lh = q.y - p.y; }
    if (p.y < lh || p.y > rc.bottom - lh * 3) SendMessageW(t.ed, EM_LINESCROLL, 0, (p.y - rc.bottom / 2) / lh);
    SendMessageW(t.ed, EM_SCROLLCARET, 0, 0);
}

static void refreshHits() {
    Tab* t = cur();
    g_hits.clear();
    g_cur = -1;
    if (!t || !t->ed || !g_finding) return;
    wstring needle = boxText(g_findEdit);
    g_hitLen = (int)needle.size();
    if (g_hitLen) {
        refreshCache(*t);
        if (!g_cache.folded) { g_cache.fold = lowerKey(g_cache.text); g_cache.folded = true; }
        findAll(g_cache.fold, lowerKey(needle), g_hits);
        CHARRANGE cr;
        SendMessageW(t->ed, EM_EXGETSEL, 0, (LPARAM)&cr);
        auto it = std::lower_bound(g_hits.begin(), g_hits.end(), (int)cr.cpMin);
        if (it != g_hits.end() && *it == cr.cpMin && cr.cpMax - cr.cpMin == g_hitLen) g_cur = int(it - g_hits.begin());
    }
    InvalidateRect(t->ed, nullptr, FALSE);
    invalidate();
}

static void goHit(int i) {
    Tab* t = cur();
    g_cur = i;
    g_origin = g_hits[i];
    select(*t, g_hits[i], g_hits[i] + g_hitLen);
    InvalidateRect(t->ed, nullptr, FALSE);
    invalidate();
}

// The text in the find box changed: jump to the first match from where we started, wrapping.
static void findTyped() {
    refreshHits();
    Tab* t = cur();
    if (g_hits.empty()) { if (t && t->ed) select(*t, g_origin, g_origin); return; }
    auto it = std::lower_bound(g_hits.begin(), g_hits.end(), (int)g_origin);
    goHit(it == g_hits.end() ? 0 : int(it - g_hits.begin()));
}

static void findStep(int dir) {
    Tab* t = cur();
    if (!t || !t->ed) return;
    if (!g_finding) { run(C_FIND); return; }
    refreshHits();
    if (g_hits.empty()) return;
    int n = (int)g_hits.size();
    if (g_cur >= 0) { goHit((g_cur + dir + n) % n); return; }
    CHARRANGE cr;
    SendMessageW(t->ed, EM_EXGETSEL, 0, (LPARAM)&cr);
    int i = int(std::lower_bound(g_hits.begin(), g_hits.end(), (int)cr.cpMin) - g_hits.begin());
    goHit(dir > 0 ? i % n : (i - 1 + n) % n);
}

static void openFind() {
    Tab* t = cur();
    if (!t || !t->ed) return;
    g_finding = true;
    CHARRANGE cr;
    SendMessageW(t->ed, EM_EXGETSEL, 0, (LPARAM)&cr);
    g_origin = cr.cpMin;
    if (cr.cpMax > cr.cpMin && cr.cpMax - cr.cpMin <= 200) {    // search for what's selected
        wchar_t buf[202]{};
        SendMessageW(t->ed, EM_GETSELTEXT, 0, (LPARAM)buf);
        g_loading = true;
        if (!wcschr(buf, L'\r')) SetWindowTextW(g_findEdit, buf);
        g_loading = false;
    }
    layout();
    SetFocus(g_findEdit);
    SendMessageW(g_findEdit, EM_SETSEL, 0, -1);
    refreshHits();
    invalidate();
}

static void closeFind() {
    g_finding = false;
    g_hits.clear();
    layout();
    if (Tab* t = cur()) if (t->ed) { SetFocus(t->ed); InvalidateRect(t->ed, nullptr, FALSE); }
    invalidate();
}

// Tints the matches that are on screen, on top of what the control painted.
static void paintHits(HWND h, HRGN clip) {
    RECT rc;
    GetClientRect(h, &rc);
    POINTL a{ 0, 0 }, b{ rc.right, rc.bottom };
    int from = (int)SendMessageW(h, EM_CHARFROMPOS, 0, (LPARAM)&a) - g_hitLen;
    int to = (int)SendMessageW(h, EM_CHARFROMPOS, 0, (LPARAM)&b) + 1;
    HDC dc = GetDC(h), mem = CreateCompatibleDC(dc);
    SelectClipRgn(dc, clip);
    HBITMAP bmp = CreateCompatibleBitmap(dc, 2, 1);
    HGDIOBJ old = SelectObject(mem, bmp);
    SetPixelV(mem, 0, 0, RGB(255, 200, 0));
    SetPixelV(mem, 1, 0, RGB(255, 110, 0));
    int i = int(std::lower_bound(g_hits.begin(), g_hits.end(), from) - g_hits.begin());
    int lh = 0;
    for (int seen = 0; i < (int)g_hits.size() && g_hits[i] <= to && seen < 4000; i++, seen++) {
        POINTL p{}, q{};
        SendMessageW(h, EM_POSFROMCHAR, (WPARAM)&p, g_hits[i]);
        SendMessageW(h, EM_POSFROMCHAR, (WPARAM)&q, g_hits[i] + g_hitLen);
        if (!lh) {
            TEXTMETRICW tm;
            HFONT f = CreateFontW(-MulDiv(kFontPt * g_zoom, g_dpi, 7200), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, 0, 0, 0, 0, kFont);
            HGDIOBJ of = SelectObject(dc, f);
            GetTextMetricsW(dc, &tm);
            SelectObject(dc, of);
            DeleteObject(f);
            lh = tm.tmHeight;
        }
        BLENDFUNCTION bf{ AC_SRC_OVER, 0, (BYTE)(i == g_cur ? 150 : 90), 0 };
        auto fill = [&](int x0, int x1, int y) { if (x1 > x0) AlphaBlend(dc, x0, y, x1 - x0, lh, mem, i == g_cur, 0, 1, 1, bf); };
        if (q.y == p.y) fill(p.x, q.x, p.y);
        else { fill(p.x, rc.right, p.y); fill(S(10), q.x, q.y); }   // wrapped onto the next line
    }
    SelectObject(mem, old);
    DeleteObject(bmp);
    DeleteDC(mem);
    ReleaseDC(h, dc);
}

static LRESULT CALLBACK editorProc(HWND h, UINT m, WPARAM w, LPARAM l, UINT_PTR, DWORD_PTR) {
    if (m == WM_PAINT && !g_hits.empty()) {
        HRGN rgn = CreateRectRgn(0, 0, 0, 0);
        GetUpdateRgn(h, rgn, FALSE);
        LRESULT r = DefSubclassProc(h, m, w, l);
        HideCaret(h);
        paintHits(h, rgn);
        ShowCaret(h);
        DeleteObject(rgn);
        return r;
    }
    if (m == WM_DROPFILES) return SendMessageW(g_wnd, m, w, l);
    return DefSubclassProc(h, m, w, l);
}

// ---------------------------------------------------------------- drawing

static void fill(HDC dc, const RECT& r, COLORREF c) {
    SetDCBrushColor(dc, c);
    FillRect(dc, &r, (HBRUSH)GetStockObject(DC_BRUSH));
}
static void roundFill(HDC dc, const RECT& r, COLORREF c, int rad) {
    SetDCBrushColor(dc, c);
    SetDCPenColor(dc, c);
    SelectObject(dc, GetStockObject(DC_BRUSH));
    SelectObject(dc, GetStockObject(DC_PEN));
    RoundRect(dc, r.left, r.top, r.right, r.bottom, rad, rad);
}
static void text(HDC dc, HFONT f, const wstring& s, RECT r, COLORREF c, UINT fmt = DT_LEFT) {
    SelectObject(dc, f);
    SetTextColor(dc, c);
    SetBkMode(dc, TRANSPARENT);
    DrawTextW(dc, s.c_str(), (int)s.size(), &r, fmt | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
}
static int textWidth(HFONT f, const wstring& s) {
    HDC dc = GetDC(nullptr);
    HGDIOBJ o = SelectObject(dc, f);
    SIZE z{};
    GetTextExtentPoint32W(dc, s.c_str(), (int)s.size(), &z);
    SelectObject(dc, o);
    ReleaseDC(nullptr, dc);
    return z.cx;
}

struct Canvas {      // a 32-bit bitmap you can draw on with GDI and read as pixels
    HDC dc = nullptr; HBITMAP bmp = nullptr; HGDIOBJ old = nullptr; uint32_t* px = nullptr; int w = 0, h = 0;
    void size(int nw, int nh) {
        if (nw == w && nh == h && dc) return;
        free();
        w = std::max(nw, 1); h = std::max(nh, 1);
        BITMAPINFO bi{};
        bi.bmiHeader = { sizeof(BITMAPINFOHEADER), w, -h, 1, 32, BI_RGB };
        dc = CreateCompatibleDC(nullptr);
        bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, (void**)&px, nullptr, 0);
        old = SelectObject(dc, bmp);
    }
    void free() { if (dc) { SelectObject(dc, old); DeleteObject(bmp); DeleteDC(dc); dc = nullptr; } }
    ~Canvas() { free(); }
};

static void boxBlur(Canvas& c, int r) {
    vector<uint32_t> tmp(std::max(c.w, c.h));
    auto pass = [&](uint32_t* p, int n, int step) {
        int sum[3] = {}, d = 2 * r + 1;
        auto at = [&](int i) { return p[(size_t)std::clamp(i, 0, n - 1) * step]; };
        for (int i = -r; i <= r; i++) for (int k = 0; k < 3; k++) sum[k] += (at(i) >> (8 * k)) & 255;
        for (int i = 0; i < n; i++) {
            tmp[i] = (sum[0] / d) | (sum[1] / d) << 8 | (sum[2] / d) << 16;
            uint32_t in = at(i + r + 1), out = at(i - r);
            for (int k = 0; k < 3; k++) sum[k] += int((in >> (8 * k)) & 255) - int((out >> (8 * k)) & 255);
        }
        for (int i = 0; i < n; i++) p[(size_t)i * step] = tmp[i];
    };
    for (int again = 0; again < 3; again++) {     // three box blurs are as good as a gaussian
        for (int y = 0; y < c.h; y++) pass(c.px + (size_t)y * c.w, c.w, 1);
        for (int x = 0; x < c.w; x++) pass(c.px + x, c.h, c.w);
    }
}

static void stretchSmooth(const Canvas& s, Canvas& d) {
    for (int y = 0; y < d.h; y++) {
        int fy = std::max(0, (2 * y + 1) * s.h * 128 / d.h - 128), y0 = std::min(fy >> 8, s.h - 1), y1 = std::min(y0 + 1, s.h - 1), wy = fy & 255;
        for (int x = 0; x < d.w; x++) {
            int fx = std::max(0, (2 * x + 1) * s.w * 128 / d.w - 128), x0 = std::min(fx >> 8, s.w - 1), x1 = std::min(x0 + 1, s.w - 1), wx = fx & 255;
            uint32_t a = s.px[y0 * s.w + x0], b = s.px[y0 * s.w + x1], c = s.px[y1 * s.w + x0], e = s.px[y1 * s.w + x1], o = 0;
            for (int k = 0; k < 24; k += 8) {
                int top = int((a >> k) & 255) * (256 - wx) + int((b >> k) & 255) * wx;
                int bot = int((c >> k) & 255) * (256 - wx) + int((e >> k) & 255) * wx;
                o |= uint32_t((top * (256 - wy) + bot * wy) >> 16) << k;
            }
            d.px[(size_t)y * d.w + x] = o;
        }
    }
}

// What's behind the blur is always this, never the real text.
static const wchar_t* kFake[] = {
    L"Things to do this week", L"", L"- water the plants and take the bins out on Thursday night", L"- call back about the appointment",
    L"- pick up milk, eggs, bread, coffee and something for dinner", L"", L"The quick brown fox jumps over the lazy dog, then stops for a rest in the shade.",
    L"It was a bright cold day and the clocks were all wrong, but nobody seemed to mind very much.", L"",
    L"Ideas", L"    a boat that folds up small enough to fit in a drawer", L"    a clock that only shows the hour",
    L"    a very long list of names for a very small dog", L"", L"Remember to measure the shelf before buying anything else for it.", L"",
};
static const wchar_t* kFakeTabs[] = { L"Shopping list.txt", L"Notes from today", L"Garden plans.txt", L"Untitled", L"Recipe ideas.txt" };

static void drawVeil(HDC dc, const RECT& r) {
    static Canvas big;
    int w = r.right - r.left, h = r.bottom - r.top;
    if (w <= 0 || h <= 0) return;
    if (big.w != w || big.h != h || !big.dc) {
        big.size(w, h);
        const int k = 4;       // blurring a quarter-size picture looks the same and costs far less
        Canvas tiny;
        tiny.size(w / k + 1, h / k + 1);
        fill(tiny.dc, { 0, 0, tiny.w, tiny.h }, g_t.edit);
        int lh = S(21);
        HFONT f = CreateFontW(-S(15) / k, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, L"Segoe UI");
        HGDIOBJ of = SelectObject(tiny.dc, f);
        SetBkMode(tiny.dc, TRANSPARENT);
        SetTextColor(tiny.dc, g_t.text);
        for (int y = S(8), i = 0; y < h; y += lh, i++) {
            const wchar_t* s = kFake[i % _countof(kFake)];
            TextOutW(tiny.dc, S(12) / k, y / k, s, (int)wcslen(s));
        }
        SelectObject(tiny.dc, of);
        DeleteObject(f);
        GdiFlush();
        boxBlur(tiny, std::max(1, S(11) / k));
        stretchSmooth(tiny, big);
    }
    BitBlt(dc, r.left, r.top, w, h, big.dc, 0, 0, SRCCOPY);
    wstring hint = L"Click to show";
    int pw = textWidth(g_ui, hint) + S(36), ph = S(36);
    RECT p{ (r.left + r.right - pw) / 2, (r.top + r.bottom - ph) / 2, 0, 0 };
    p.right = p.left + pw; p.bottom = p.top + ph;
    if (h < ph * 2) return;
    roundFill(dc, p, g_t.panel, S(12));
    text(dc, g_ui, hint, p, g_t.text, DT_CENTER);
}

static void drawVeiledLabel(HDC dc, const RECT& r, int i, COLORREF bg) {
    int w = r.right - r.left, h = r.bottom - r.top;
    if (w <= 0 || h <= 0) return;
    Canvas tiny, big;
    tiny.size(w / 2 + 1, h / 2 + 1);
    big.size(w, h);
    fill(tiny.dc, { 0, 0, tiny.w, tiny.h }, bg);
    HFONT f = CreateFontW(-S(14) / 2, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, L"Segoe UI");
    text(tiny.dc, f, kFakeTabs[i % _countof(kFakeTabs)], { S(4) / 2, 0, tiny.w, tiny.h }, g_t.text);
    SelectObject(tiny.dc, GetStockObject(SYSTEM_FONT));
    DeleteObject(f);
    GdiFlush();
    boxBlur(tiny, std::max(1, S(4) / 2));
    stretchSmooth(tiny, big);
    BitBlt(dc, r.left, r.top, w, h, big.dc, 0, 0, SRCCOPY);
}

// ---------------------------------------------------------------- layout

struct Button { RECT r; int cmd; const wchar_t* glyph; };
static struct {
    int w, h, titleH, barH, statusH, tabW, tabsLeft, tabsRight;
    RECT text, newTab, findBox;
    Button buttons[3];             // in the find bar
} L_;

static RECT tabRect(int i) {
    int x = L_.tabsLeft + i * L_.tabW - g_tabScroll;
    return { x, S(6), x + L_.tabW, L_.titleH };
}
static RECT closeRect(int i) {
    RECT r = tabRect(i);
    int m = (r.top + r.bottom) / 2;
    return { r.right - S(30), m - S(11), r.right - S(8), m + S(11) };
}

static void layout() {
    RECT rc;
    GetClientRect(g_wnd, &rc);
    auto& L = L_;
    L.w = rc.right; L.h = rc.bottom;
    L.titleH = S(40);
    L.statusH = S(30);
    L.barH = g_finding ? S(44) : 0;
    L.tabsLeft = S(44);      // after the icon
    L.tabsRight = L.w - S(46 * 3 + 44 + 20);
    int n = std::max(1, (int)g_tabs.size());
    L.tabW = std::clamp((L.tabsRight - L.tabsLeft) / n, S(90), S(220));
    int total = L.tabW * n, room = std::max(1, L.tabsRight - L.tabsLeft);
    static int lastActive = -1, lastCount = 0;
    if (lastActive != g_active || lastCount != n) {     // keep the current tab in view
        g_tabScroll = std::min(g_tabScroll, g_active * L.tabW);
        g_tabScroll = std::max(g_tabScroll, (g_active + 1) * L.tabW - room);
        lastActive = g_active; lastCount = n;
    }
    g_tabScroll = std::clamp(g_tabScroll, 0, std::max(0, total - room));
    int x = L.tabsLeft + std::min(total, room) + S(6);
    L.newTab = { x, S(8), x + S(32), S(36) };
    L.text = { 0, L.titleH + L.barH, L.w, L.h - L.statusH };
    if (L.text.bottom < L.text.top) L.text.bottom = L.text.top;

    int top = L.titleH + S(6), bh = S(32), boxW = std::clamp(L.w - S(260), S(80), S(360));
    L.findBox = { S(12), top, S(12) + boxW, top + bh };
    int bx = L.findBox.right + S(100);
    const Button all[] = { { {}, C_PREV, L"\xE70E" }, { {}, C_NEXT, L"\xE70D" }, { {}, C_FINDCLOSE, L"\xE711" } };
    for (int i = 0; i < 3; i++, bx += S(36)) { L.buttons[i] = all[i]; L.buttons[i].r = { bx, top, bx + S(32), top + bh }; }
    int eh = S(20);
    SetWindowPos(g_findEdit, nullptr, L.findBox.left + S(10), top + (bh - eh) / 2, boxW - S(20), eh,
                 SWP_NOZORDER | SWP_NOACTIVATE | (g_finding && !g_veiled ? SWP_SHOWWINDOW : SWP_HIDEWINDOW));

    Tab* t = cur();
    if (t && t->ed) SetWindowPos(t->ed, nullptr, 0, L.text.top + S(4), L.w, std::max<int>(0, L.text.bottom - L.text.top - S(4)), SWP_NOZORDER | SWP_NOACTIVATE);
    placeRecent();
}

static Hit hitTest(POINT p) {
    auto in = [&](const RECT& r) { return PtInRect(&r, p) != 0; };
    auto& L = L_;
    if (p.y < L.titleH) {
        int bw = S(46);
        if (p.x >= L.w - bw) return { H_CLOSE };
        if (p.x >= L.w - bw * 2) return { H_MAX };
        if (p.x >= L.w - bw * 3) return { H_MIN };
        if (in(L.newTab)) return { H_NEW };
        if (p.x >= L.tabsLeft && p.x < L.tabsRight)
            for (int i = 0; i < (int)g_tabs.size(); i++)
                if (in(tabRect(i))) return { !g_veiled && in(closeRect(i)) ? H_TABX : H_TAB, i };
        return { H_CAPTION };
    }
    if (g_finding) for (auto& b : L.buttons) if (in(b.r)) return { H_CMD, b.cmd };
    if (in(L.text)) return { H_TEXT };
    return {};
}

static HWND g_recEdit;             // its search box
static HWND g_recentWnd;           // the box with recent files, while it's open

static void paint(HDC target, const RECT& dirty) {
    static Canvas c;
    auto& L = L_;
    c.size(L.w, L.h);
    HDC dc = c.dc;
    IntersectClipRect(dc, dirty.left, dirty.top, dirty.right, dirty.bottom);

    // title bar and tabs
    if (dirty.top < L.titleH) {
        fill(dc, { 0, 0, L.w, L.titleH }, g_t.title);
        static HICON icon = (HICON)LoadImageW(GetModuleHandleW(nullptr), MAKEINTRESOURCEW(1), IMAGE_ICON, S(20), S(20), 0);
        DrawIconEx(dc, S(13), S(11), icon, S(20), S(20), 0, nullptr, DI_NORMAL);
        int saved = SaveDC(dc);
        IntersectClipRect(dc, L.tabsLeft - S(4), 0, L.tabsRight + S(4), L.titleH);
        for (int i = 0; i < (int)g_tabs.size(); i++) {
            RECT r = tabRect(i);
            bool on = i == g_active, hot = (g_hover.kind == H_TAB || g_hover.kind == H_TABX) && g_hover.i == i;
            COLORREF bg = on ? g_t.panel : hot ? g_t.hover : g_t.title;
            if (on || hot) roundFill(dc, { r.left, r.top, r.right, r.bottom + (on ? S(10) : -S(2)) }, bg, S(14));
            RECT label{ r.left + S(12), r.top, r.right - S(on || hot ? 32 : 10), r.bottom - S(2) };
            if (g_veiled) { label.right = r.right - S(14); drawVeiledLabel(dc, label, i, bg); continue; }
            text(dc, g_ui, g_tabs[i]->title, label, on ? g_t.text : g_t.dim);
            if (on || hot) {
                RECT x = closeRect(i);
                if (g_hover.kind == H_TABX && g_hover.i == i) roundFill(dc, x, on ? g_t.hover : g_t.line, S(6));
                text(dc, g_glyph, L"\xE711", x, g_t.text, DT_CENTER);
            }
        }
        RestoreDC(dc, saved);
        if (g_hover.kind == H_NEW || g_recentWnd) roundFill(dc, L.newTab, g_t.hover, S(8));
        text(dc, g_glyph, L"\xE710", L.newTab, g_t.text, DT_CENTER);
        const wchar_t* glyphs[] = { L"\xE921", IsZoomed(g_wnd) ? L"\xE923" : L"\xE922", L"\xE8BB" };
        for (int i = 0; i < 3; i++) {
            RECT r{ L.w - S(46) * (3 - i), 0, L.w - S(46) * (2 - i), S(36) };
            bool hot = g_hover.kind == H_MIN + i;
            if (hot) fill(dc, r, i == 2 ? RGB(196, 43, 28) : g_t.hover);
            text(dc, g_glyph, glyphs[i], r, hot && i == 2 ? RGB(255, 255, 255) : g_t.text, DT_CENTER);
        }
    }
    // find bar
    if (g_finding) {
        fill(dc, { 0, L.titleH, L.w, L.text.top }, g_t.panel);
        roundFill(dc, L.findBox, GetFocus() == g_findEdit ? g_t.accent : g_t.line, S(8));
        RECT in = L.findBox;
        InflateRect(&in, -S(1), -S(1));
        roundFill(dc, in, g_t.edit, S(7));
        if (g_hitLen) {
            wstring n = g_hits.empty() ? L"No results" : (g_cur >= 0 ? std::to_wstring(g_cur + 1) : L"?") + L"/" + std::to_wstring(g_hits.size());
            text(dc, g_ui, n, { L.findBox.right + S(8), L.findBox.top, L.findBox.right + S(98), L.findBox.bottom }, g_hits.empty() ? g_t.warn : g_t.dim, DT_CENTER);
        }
        for (auto& b : L.buttons) {
            if (g_hover == Hit{ H_CMD, b.cmd }) roundFill(dc, b.r, g_t.hover, S(8));
            text(dc, g_glyph, b.glyph, b.r, g_t.text, DT_CENTER);
        }
    }
    fill(dc, { 0, L.text.top - 1, L.w, L.text.top }, g_t.line);
    // text area
    if (g_veiled) drawVeil(dc, L.text);
    else fill(dc, L.text, g_t.edit);
    // status bar
    RECT sr{ 0, L.h - L.statusH, L.w, L.h };
    fill(dc, sr, g_t.panel);
    fill(dc, { 0, sr.top, L.w, sr.top + 1 }, g_t.line);
    Tab* t = cur();
    if (!g_veiled && t && t->ed) {
        static const wchar_t* encs[] = { L"UTF-8", L"UTF-8 with BOM", L"UTF-16 LE", L"UTF-16 BE", L"ANSI" };
        static const wchar_t* eols[] = { L"Windows (CRLF)", L"Unix (LF)", L"Mac (CR)" };
        struct Cell { int w; wstring s; } cells[] = {
            { 110, t->locked ? L"Read-only" : L"Plain text" }, { 70, std::to_wstring(g_zoom) + L"%" }, { 130, eols[t->eol] }, { 116, encs[t->enc] } };
        int x = L.w;
        for (auto& c2 : cells) x -= S(c2.w);
        int left = x;
        auto cell = [&](int cx, int cw, const wstring& s, COLORREF col, bool line) {
            if (line) fill(dc, { cx, sr.top + S(7), cx + 1, sr.bottom - S(7) }, g_t.hover);
            text(dc, g_uiSmall, s, { cx + S(12), sr.top, cx + cw - S(4), sr.bottom }, col);
        };
        if (!g_toast.empty()) cell(0, left, g_toast, g_t.text, false);
        else { cell(0, S(130), g_pos, g_t.dim, false); if (left > S(230)) cell(S(130), left - S(130), g_count, g_t.dim, true); }
        for (auto& c2 : cells) { cell(x, S(c2.w), c2.s, g_t.dim, true); x += S(c2.w); }
    }
    BitBlt(target, dirty.left, dirty.top, dirty.right - dirty.left, dirty.bottom - dirty.top, dc, dirty.left, dirty.top, SRCCOPY);
    SelectClipRgn(dc, nullptr);
}

static void updateStatus() {
    Tab* t = cur();
    if (!t || !t->ed || g_veiled) return;
    CHARRANGE cr;
    SendMessageW(t->ed, EM_EXGETSEL, 0, (LPARAM)&cr);
    long line = 1, start = 0;
    ComPtr<ITextRange> r;
    if (t->doc && SUCCEEDED(t->doc->Range(cr.cpMin, cr.cpMin, &r)) && r) {
        r->GetIndex(tomParagraph, &line);
        r->StartOf(tomParagraph, tomMove, nullptr);
        r->GetStart(&start);
    }
    GETTEXTLENGTHEX gl{ GTL_NUMCHARS, 1200 };
    LRESULT n = SendMessageW(t->ed, EM_GETTEXTLENGTHEX, (WPARAM)&gl, 0);
    wstring pos = L"Ln " + std::to_wstring(line) + L", Col " + std::to_wstring(cr.cpMin - start + 1), count;
    if (cr.cpMax > cr.cpMin) count = std::to_wstring(cr.cpMax - cr.cpMin) + L" of ";
    count += std::to_wstring(n) + (n == 1 ? L" character" : L" characters");
    if (pos == g_pos && count == g_count) return;
    g_pos = pos;
    g_count = count;
    RECT sr{ 0, L_.h - L_.statusH, L_.w, L_.h };
    invalidate(&sr);
}

// ---------------------------------------------------------------- recent box

// Opened by +. It sits in the middle of the text and stays until you pick something, click
// outside it, or press Esc. Wherever the mouse wanders makes no difference.
static int g_recSel = -1, g_recScroll = 0;    // -1 is the "New tab" row
static wstring g_recFilter;
static vector<int> g_recShown;     // indexes into g_recent that match the filter
static bool g_recDrag = false;

static const int kRecRow = 44, kRecTop = 96;   // rows start below "New tab" and the search box
static int recVisible() { RECT rc; GetClientRect(g_recentWnd, &rc); return std::max(1, int(rc.bottom - S(kRecTop) - S(8)) / S(kRecRow)); }

static void filterRecent() {
    g_recShown.clear();
    wstring f = lowerKey(g_recFilter);
    for (int i = 0; i < (int)g_recent.size(); i++)
        if (f.empty() || lowerKey(g_recent[i].path + L"\n" + g_recent[i].title).find(f) != wstring::npos) g_recShown.push_back(i);
    g_recScroll = 0;
    g_recSel = f.empty() || g_recShown.empty() ? -1 : 0;
    if (g_recentWnd) InvalidateRect(g_recentWnd, nullptr, FALSE);
}

static void scrollRecent(int rows) {
    g_recScroll = std::clamp(g_recScroll + rows, 0, std::max(0, (int)g_recShown.size() - recVisible()));
    InvalidateRect(g_recentWnd, nullptr, FALSE);
}

static void placeRecent() {
    if (!g_recentWnd) return;
    const RECT& t = L_.text;
    int tw = t.right - t.left, th = t.bottom - t.top;
    int w = std::min(S(520), tw - S(24)), rows = std::max(1, std::min(std::clamp((int)g_recent.size(), 1, 12), (th - S(kRecTop + 24)) / S(kRecRow)));
    int h = S(kRecTop + 8) + rows * S(kRecRow);
    SetWindowPos(g_recentWnd, HWND_TOP, t.left + (tw - w) / 2, t.top + (th - h) / 2, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    SetWindowRgn(g_recentWnd, CreateRoundRectRgn(0, 0, w + 1, h + 1, S(14), S(14)), TRUE);
    SetWindowPos(g_recEdit, nullptr, S(20), S(60), w - S(28 + 90), S(20), SWP_NOZORDER | SWP_NOACTIVATE);
    scrollRecent(0);
}

static void closeRecent() {
    HWND w = g_recentWnd;
    if (!w) return;
    g_recentWnd = nullptr;
    g_recDrag = false;
    if (GetFocus() == g_recEdit && cur() && cur()->ed) SetFocus(cur()->ed);
    g_recEdit = nullptr;
    DestroyWindow(w);
    invalidate();
}

static void openRecent() {
    if (g_veiled || g_recentWnd) return;
    loadRecent();
    g_recFilter.clear();
    filterRecent();
    g_recentWnd = CreateWindowExW(0, kBoxClass, L"", WS_CHILD | WS_CLIPSIBLINGS | WS_CLIPCHILDREN, 0, 0, 10, 10, g_wnd, nullptr, nullptr, nullptr);
    g_recEdit = CreateWindowExW(0, L"EDIT", L"", WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL, 0, 0, 10, 10, g_recentWnd, nullptr, nullptr, nullptr);
    SendMessageW(g_recEdit, WM_SETFONT, (WPARAM)g_ui, FALSE);
    SendMessageW(g_recEdit, EM_SETCUEBANNER, TRUE, (LPARAM)L"Open recent (type to search)");
    placeRecent();
    SetFocus(g_recEdit);
    invalidate();
}

static void pickRecent(int row) {
    if (row < -1 || row >= (int)g_recShown.size()) return;
    wstring p = row < 0 ? L"" : g_recent[g_recShown[row]].path;
    closeRecent();
    if (p.empty()) newTab(); else openPath(p);
}

static void paintRecent(HDC dc, const RECT& rc) {
    fill(dc, rc, g_t.panel);
    SelectObject(dc, GetStockObject(NULL_BRUSH));
    SelectObject(dc, GetStockObject(DC_PEN));
    SetDCPenColor(dc, RGB(90, 90, 90));
    RoundRect(dc, 0, 0, rc.right, rc.bottom, S(14), S(14));

    RECT nt{ S(8), S(8), rc.right - S(8), S(46) };
    if (g_recSel < 0) roundFill(dc, nt, g_t.hover, S(8));
    text(dc, g_glyph, L"\xE710", { nt.left + S(8), nt.top, nt.left + S(32), nt.bottom }, g_t.text, DT_CENTER);
    text(dc, g_ui, L"New tab", { nt.left + S(38), nt.top, nt.right, nt.bottom }, g_t.text);
    RECT box{ S(8), S(52), rc.right - S(8), S(88) };
    roundFill(dc, box, GetFocus() == g_recEdit ? g_t.accent : g_t.line, S(8));
    RECT in = box;
    InflateRect(&in, -S(1), -S(1));
    roundFill(dc, in, g_t.edit, S(7));
    text(dc, g_uiSmall, std::to_wstring(g_recShown.size()) + (g_recShown.size() == 1 ? L" file" : L" files"), { box.right - S(90), box.top, box.right - S(12), box.bottom }, g_t.dim, DT_RIGHT);

    int vis = recVisible(), n = (int)g_recShown.size();
    if (!n) text(dc, g_ui, g_recent.empty() ? L"Nothing opened yet" : L"No matches", { S(20), S(kRecTop), rc.right, S(kRecTop + kRecRow) }, g_t.dim);
    bool bar = n > vis;
    for (int k = 0; k < vis && k + g_recScroll < n; k++) {
        int i = k + g_recScroll;
        auto& e = g_recent[g_recShown[i]];
        RECT r{ S(8), S(kRecTop) + k * S(kRecRow), rc.right - S(bar ? 22 : 8), S(kRecTop) + (k + 1) * S(kRecRow) };
        if (i == g_recSel) roundFill(dc, r, g_t.hover, S(8));
        text(dc, g_ui, e.title, { r.left + S(12), r.top + S(4), r.right - S(8), r.top + S(24) }, g_t.text);
        RECT pr{ r.left + S(12), r.top + S(22), r.right - S(8), r.bottom - S(4) };
        SelectObject(dc, g_uiSmall);
        SetTextColor(dc, g_t.dim);
        wstring d = e.title != fileName(e.path) ? L"Note, " + e.path : dirName(e.path);
        DrawTextW(dc, d.c_str(), -1, &pr, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_PATH_ELLIPSIS);
    }
    if (bar) {
        int track = vis * S(kRecRow), th = std::max(S(28), track * vis / n), y = S(kRecTop) + int((long long)(track - th) * g_recScroll / (n - vis));
        roundFill(dc, { rc.right - S(17), y, rc.right - S(8), y + th }, g_t.dim, S(8));
    }
}

static LRESULT CALLBACK boxProc(HWND h, UINT m, WPARAM w, LPARAM l) {
    POINT p{ GET_X_LPARAM(l), GET_Y_LPARAM(l) };
    RECT rc;
    GetClientRect(h, &rc);
    int vis = h == g_recentWnd ? recVisible() : 1, n = (int)g_recShown.size();
    auto rowAt = [&]() -> int {        // -2: nothing there
        if (p.y >= S(8) && p.y < S(46)) return -1;
        if (p.y < S(kRecTop) || !PtInRect(&rc, p)) return -2;
        int i = (p.y - S(kRecTop)) / S(kRecRow);
        return i < vis && i + g_recScroll < n ? i + g_recScroll : -2;
    };
    auto dragBar = [&] {
        int track = vis * S(kRecRow), th = std::max(S(28), track * vis / std::max(n, 1));
        if (n <= vis || track <= th) return;
        g_recScroll = 0;
        scrollRecent(MulDiv(p.y - S(kRecTop) - th / 2, n - vis, track - th));
    };
    switch (m) {
    case WM_ERASEBKGND: return 1;
    case WM_PAINT: {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(h, &ps);
        Canvas c;
        c.size(rc.right, rc.bottom);
        if (h == g_recentWnd) paintRecent(c.dc, rc);
        BitBlt(dc, 0, 0, rc.right, rc.bottom, c.dc, 0, 0, SRCCOPY);
        EndPaint(h, &ps);
        return 0;
    }
    case WM_MOUSEMOVE: {
        if (g_recDrag) { dragBar(); return 0; }
        int i = rowAt();
        if (i > -2 && i != g_recSel) { g_recSel = i; InvalidateRect(h, nullptr, FALSE); }
        return 0;
    }
    case WM_CTLCOLOREDIT:
        SetTextColor((HDC)w, g_t.text);
        SetBkColor((HDC)w, g_t.edit);
        return (LRESULT)g_editBrush;
    case WM_COMMAND:
        if (!g_recEdit || (HWND)l != g_recEdit) return 0;
        if (HIWORD(w) == EN_CHANGE) { g_recFilter = boxText(g_recEdit); filterRecent(); }
        else if (HIWORD(w) == EN_SETFOCUS || HIWORD(w) == EN_KILLFOCUS) InvalidateRect(h, nullptr, FALSE);
        return 0;
    case WM_LBUTTONDOWN:
        if (p.y >= S(52) && p.y < S(88)) SetFocus(g_recEdit);    // the edges of the search box count too
        if (p.x > rc.right - S(22) && p.y > S(kRecTop) && n > vis) { g_recDrag = true; SetCapture(h); dragBar(); }
        return 0;
    case WM_LBUTTONUP:
        if (g_recDrag) { g_recDrag = false; ReleaseCapture(); }
        else pickRecent(rowAt());
        return 0;
    }
    return DefWindowProcW(h, m, w, l);
}

// Sees every message first while the box is open. True: the box used it.
static bool recentFilter(const MSG& m) {
    if (!g_recentWnd) return false;
    if (m.message == WM_MOUSEWHEEL) {
        static int acc = 0;
        acc += GET_WHEEL_DELTA_WPARAM(m.wParam);
        int k = acc / 40;
        acc -= k * 40;
        if (k) scrollRecent(-k);
        return true;
    }
    if (m.message == WM_LBUTTONDOWN || m.message == WM_RBUTTONDOWN || m.message == WM_MBUTTONDOWN || m.message == WM_LBUTTONDBLCLK) {
        if (m.hwnd == g_recentWnd || m.hwnd == g_recEdit) return false;
        closeRecent();
        // Clicking + again just closes it.
        return m.hwnd == g_wnd && hitTest({ GET_X_LPARAM(m.lParam), GET_Y_LPARAM(m.lParam) }).kind == H_NEW;
    }
    if (m.message == WM_CHAR) {
        if (m.wParam != 127) SendMessageW(g_recEdit, WM_CHAR, m.wParam, m.lParam);
        return true;
    }
    if (m.message != WM_KEYDOWN) return false;
    int k = (int)m.wParam, n = (int)g_recShown.size(), vis = recVisible();
    auto toBox = [&] {      // ordinary typing and editing
        SetFocus(g_recEdit);
        MSG t = m;
        t.hwnd = g_recEdit;
        TranslateMessage(&t);
        DispatchMessageW(&t);
        return true;
    };
    if (GetKeyState(VK_CONTROL) < 0 && GetKeyState(VK_MENU) >= 0) {
        if (k == VK_CONTROL || k == VK_SHIFT || k == VK_LEFT || k == VK_RIGHT || k == VK_HOME || k == VK_END ||
            k == VK_BACK || k == VK_DELETE || k == VK_INSERT || (k >= 'A' && k <= 'Z' && strchr("ACVXZ", k))) return toBox();
        closeRecent();      // some other shortcut: get out of its way
        return false;
    }
    auto move = [&](int d) {
        g_recSel = std::clamp(g_recSel + d, -1, n - 1);
        if (g_recSel >= 0 && g_recSel < g_recScroll) g_recScroll = g_recSel;
        if (g_recSel >= g_recScroll + vis) g_recScroll = g_recSel - vis + 1;
        InvalidateRect(g_recentWnd, nullptr, FALSE);
    };
    if (k == VK_ESCAPE) closeRecent();
    else if (k == VK_DOWN) move(1);
    else if (k == VK_UP) move(-1);
    else if (k == VK_NEXT) move(vis);
    else if (k == VK_PRIOR) move(-vis);
    else if (k == VK_RETURN) pickRecent(g_recSel);
    else if (k != VK_TAB && k != VK_F3) return toBox();
    return true;
}

// ---------------------------------------------------------------- commands

static void setZoom(int z) {
    g_zoom = std::clamp(z, 10, 500);
    for (auto& t : g_tabs) if (t->ed) SendMessageW(t->ed, EM_SETZOOM, g_zoom, 100);
    SetTimer(g_wnd, TIMER_SESSION, 500, nullptr);
    invalidate();
}

static void run(int cmd) {
    Tab* t = cur();
    if (g_veiled || !t) return;
    switch (cmd) {
    case C_NEW: newTab(); break;
    case C_OPEN: openDialog(); break;
    case C_RECENT: openRecent(); break;
    case C_SAVE: saveAs(); break;
    case C_CLOSETAB: closeTab(g_active); break;
    case C_FIND: openFind(); break;
    case C_NEXT: findStep(1); break;
    case C_PREV: findStep(-1); break;
    case C_FINDCLOSE: closeFind(); break;
    case C_ZOOMIN: setZoom(g_zoom + 10); break;
    case C_ZOOMOUT: setZoom(g_zoom - 10); break;
    case C_ZOOMRESET: setZoom(100); break;
    case C_NEXTTAB: activate((g_active + 1) % (int)g_tabs.size()); break;
    case C_PREVTAB: activate((g_active - 1 + (int)g_tabs.size()) % (int)g_tabs.size()); break;
    }
}

// Opens the folder in Explorer with the file selected.
static void showInFolder(const wstring& path) {
    PIDLIST_ABSOLUTE id = nullptr;
    HRESULT hr = SHParseDisplayName(path.c_str(), nullptr, &id, 0, nullptr);
    if (SUCCEEDED(hr)) hr = SHOpenFolderAndSelectItems(id, 0, nullptr, 0);
    CoTaskMemFree(id);
    // The file may be gone; its folder is still worth showing.
    if (FAILED(hr) && (INT_PTR)ShellExecuteW(g_wnd, L"open", dirName(path).c_str(), nullptr, nullptr, SW_SHOWNORMAL) <= 32)
        toast(L"Can't find " + dirName(path));
}

// A right-click menu with one thing in it. True if it was picked.
static bool rightClickMenu(const wchar_t* label, bool enabled = true) {
    static bool dark = false;
    if (!dark) {                // undocumented, but the only way to get a dark system menu
        dark = true;
        auto setMode = (int(WINAPI*)(int))GetProcAddress(GetModuleHandleW(L"uxtheme.dll"), MAKEINTRESOURCEA(135));
        if (setMode) setMode(2);
    }
    HMENU menu = CreatePopupMenu();
    AppendMenuW(menu, enabled ? MF_ENABLED : MF_GRAYED, 1, label);
    POINT p;
    GetCursorPos(&p);
    int pick = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, 0, g_wnd, nullptr);
    DestroyMenu(menu);
    return pick == 1;
}

static void tabMenu(int i) {
    saveTab(*g_tabs[i]);        // a new note has no folder until it's saved
    wstring path = g_tabs[i]->path;
    if (rightClickMenu(L"Open folder containing file", !path.empty())) showInFolder(path);
}

// Where new notes are saved from now on. Notes that already exist stay where they are.
static void changeFolder() {
    ComPtr<IFileOpenDialog> d;
    CoCreateInstance(CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&d));
    if (!d) return;
    FILEOPENDIALOGOPTIONS o;
    d->GetOptions(&o);
    d->SetOptions(o | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_DONTADDTORECENT);
    d->SetTitle(L"Save new notes in");
    ComPtr<IShellItem> it;
    if (SUCCEEDED(SHCreateItemFromParsingName(g_notes.c_str(), nullptr, IID_PPV_ARGS(&it)))) d->SetFolder(it.Get());
    it.Reset();
    if (d->Show(g_wnd) != S_OK || FAILED(d->GetResult(&it))) return;
    wstring path = itemPath(it.Get());
    if (path.empty()) return;
    g_notes = path;
    saveSession();
    toast(L"New notes will be saved in " + path);
}

static bool hotkey(const MSG& m) {
    if (m.message == WM_CHAR && m.wParam == 127 && m.hwnd == g_findEdit) return true;
    if (m.message == WM_MOUSEWHEEL && (GET_KEYSTATE_WPARAM(m.wParam) & MK_CONTROL)) {
        if (!g_veiled) run(GET_WHEEL_DELTA_WPARAM(m.wParam) > 0 ? C_ZOOMIN : C_ZOOMOUT);
        return true;
    }
    if (m.message != WM_KEYDOWN && m.message != WM_SYSKEYDOWN) return false;
    if (m.hwnd != g_wnd && !IsChild(g_wnd, m.hwnd)) return false;
    int k = (int)m.wParam;
    bool ctrl = GetKeyState(VK_CONTROL) < 0, shift = GetKeyState(VK_SHIFT) < 0, alt = GetKeyState(VK_MENU) < 0;
    if (alt) return false;      // Ctrl+Alt is AltGr, which types characters
    bool box = m.hwnd == g_findEdit;
    if (!ctrl) {
        if (k == VK_F3) { run(shift ? C_PREV : C_NEXT); return true; }
        if (k == VK_ESCAPE && g_finding) { closeFind(); return true; }
        if (box && k == VK_RETURN) { findStep(shift ? -1 : 1); return true; }
        return box && k == VK_TAB;
    }
    int cmd = 0;
    switch (k) {
    case 'N': case 'T': cmd = C_NEW; break;
    case 'O': cmd = C_OPEN; break;
    case 'S': cmd = C_SAVE; break;
    case 'W': case VK_F4: cmd = C_CLOSETAB; break;
    case 'F': cmd = C_FIND; break;
    case 'G': cmd = shift ? C_PREV : C_NEXT; break;
    case VK_TAB: cmd = shift ? C_PREVTAB : C_NEXTTAB; break;
    case VK_OEM_PLUS: case VK_ADD: cmd = C_ZOOMIN; break;
    case VK_OEM_MINUS: case VK_SUBTRACT: cmd = C_ZOOMOUT; break;
    case '0': case VK_NUMPAD0: cmd = C_ZOOMRESET; break;
    case 'Z': if (shift && cur() && cur()->ed) { SendMessageW(cur()->ed, EM_REDO, 0, 0); return true; } break;
    }
    if (cmd) { run(cmd); return true; }
    if (k >= '1' && k <= '9') { if (!g_veiled) activate(k == '9' ? (int)g_tabs.size() - 1 : k - '1'); return true; }
    // Let the usual editing keys through; the control's other shortcuts are for formatting.
    return !box && k >= 'A' && k <= 'Z' && !strchr("ACVXYZ", k);
}

// ---------------------------------------------------------------- window

static void unveil() {
    g_veiled = false;
    showActive();
}

static void makeFonts() {
    for (HFONT* f : { &g_ui, &g_uiSmall, &g_glyph }) if (*f) DeleteObject(*f);
    auto make = [](int px, const wchar_t* face) { return CreateFontW(-S(px), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, face); };
    g_ui = make(14, L"Segoe UI");
    g_uiSmall = make(12, L"Segoe UI");
    g_glyph = make(10, L"Segoe MDL2 Assets");
    if (g_findEdit) SendMessageW(g_findEdit, WM_SETFONT, (WPARAM)g_ui, TRUE);
}

static void setHover(Hit h) {
    if (h == g_hover) return;
    g_hover = h;
    RECT r{ 0, 0, L_.w, L_.text.top };
    invalidate(&r);
}

static bool saveAll() {
    bool ok = true;
    for (auto& t : g_tabs) ok &= saveTab(*t, true);
    saveSession();
    return ok;
}

static LRESULT CALLBACK wndProc(HWND h, UINT m, WPARAM w, LPARAM l) {
    switch (m) {
    case WM_CREATE:
        g_wnd = h;
        g_dpi = GetDpiForWindow(h);
        makeFonts();
        { BOOL dark = TRUE; DwmSetWindowAttribute(h, 20 /* DWMWA_USE_IMMERSIVE_DARK_MODE */, &dark, sizeof dark); }
        g_editBrush = CreateSolidBrush(g_t.edit);
        g_findEdit = CreateWindowExW(0, L"EDIT", L"", WS_CHILD | ES_AUTOHSCROLL, 0, 0, 10, 10, h, nullptr, nullptr, nullptr);
        SendMessageW(g_findEdit, WM_SETFONT, (WPARAM)g_ui, FALSE);
        SendMessageW(g_findEdit, EM_SETCUEBANNER, TRUE, (LPARAM)L"Find");
        DragAcceptFiles(h, TRUE);
        SetWindowPos(h, nullptr, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        return 0;
    case WM_NCCALCSIZE: {
        if (!w) break;
        RECT& r = ((NCCALCSIZE_PARAMS*)l)->rgrc[0];
        LONG top = r.top;
        DefWindowProcW(h, m, w, l);
        r.top = top;                    // the tabs go where the caption was
        if (IsZoomed(h)) {
            int dpi = GetDpiForWindow(h);
            r.top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
            APPBARDATA ab{ sizeof ab };
            if (SHAppBarMessage(ABM_GETSTATE, &ab) & ABS_AUTOHIDE) r.bottom--;   // leave an edge for a hidden taskbar
        }
        return 0;
    }
    case WM_NCHITTEST: {
        LRESULT d = DefWindowProcW(h, m, w, l);
        if (d != HTCLIENT && d != HTCAPTION && d != HTTOP && d != HTSYSMENU && d != HTMINBUTTON && d != HTMAXBUTTON && d != HTCLOSE) return d;
        POINT p{ GET_X_LPARAM(l), GET_Y_LPARAM(l) };
        ScreenToClient(h, &p);
        if (!IsZoomed(h) && p.y < S(5)) return p.x < S(8) ? HTTOPLEFT : p.x > L_.w - S(8) ? HTTOPRIGHT : HTTOP;
        switch (hitTest(p).kind) {
        case H_CAPTION: return HTCAPTION;
        case H_MIN: return HTMINBUTTON;
        case H_MAX: return HTMAXBUTTON;     // lets Windows show its snap layouts
        case H_CLOSE: return HTCLOSE;
        default: return HTCLIENT;
        }
    }
    case WM_NCMOUSEMOVE:
        setHover(w == HTMINBUTTON ? Hit{ H_MIN } : w == HTMAXBUTTON ? Hit{ H_MAX } : w == HTCLOSE ? Hit{ H_CLOSE } : Hit{});
        { TRACKMOUSEEVENT te{ sizeof te, TME_LEAVE | TME_NONCLIENT, h }; TrackMouseEvent(&te); }
        break;
    case WM_NCMOUSELEAVE: case WM_MOUSELEAVE: setHover({}); break;
    case WM_NCLBUTTONDOWN: case WM_NCLBUTTONDBLCLK:
        if (w == HTMINBUTTON || w == HTMAXBUTTON || w == HTCLOSE) { g_press = { H_NONE, (int)w }; return 0; }
        break;
    case WM_NCRBUTTONDOWN: if (w == HTCAPTION) return 0; break;
    case WM_NCRBUTTONUP:        // the top bar, where there are no tabs
        if (w != HTCAPTION) break;
        closeRecent();
        if (!g_veiled && rightClickMenu(L"Change default folder...")) changeFolder();
        return 0;
    case WM_NCLBUTTONUP:
        if (w != HTMINBUTTON && w != HTMAXBUTTON && w != HTCLOSE) break;
        if (g_press.i == (int)w) {
            g_press = {};
            if (w == HTCLOSE) PostMessageW(h, WM_CLOSE, 0, 0);
            else ShowWindow(h, w == HTMINBUTTON ? SW_MINIMIZE : IsZoomed(h) ? SW_RESTORE : SW_MAXIMIZE);
        }
        return 0;
    case WM_MOUSEMOVE: {
        POINT p{ GET_X_LPARAM(l), GET_Y_LPARAM(l) };
        if (g_dragTab >= 0) {
            if (!g_dragging && abs(p.x - g_dragX) > S(6)) g_dragging = true;
            if (g_dragging) {
                int to = std::clamp((int)(p.x - L_.tabsLeft + g_tabScroll) / L_.tabW, 0, (int)g_tabs.size() - 1);
                if (to != g_dragTab) {
                    auto t = std::move(g_tabs[g_dragTab]);
                    g_tabs.erase(g_tabs.begin() + g_dragTab);
                    g_tabs.insert(g_tabs.begin() + to, std::move(t));
                    g_active = g_dragTab = to;
                    invalidate();
                    SetTimer(h, TIMER_SESSION, 500, nullptr);
                }
            }
            return 0;
        }
        Hit hit = hitTest(p);
        setHover(hit);
        TRACKMOUSEEVENT te{ sizeof te, TME_LEAVE, h };
        TrackMouseEvent(&te);
        return 0;
    }
    case WM_LBUTTONDOWN: case WM_LBUTTONDBLCLK: {
        POINT p{ GET_X_LPARAM(l), GET_Y_LPARAM(l) };
        Hit hit = hitTest(p);
        g_press = hit;
        if (g_veiled) return 0;
        if (hit.kind == H_TAB) {
            if (hit.i != g_active) activate(hit.i);
            g_dragTab = hit.i;
            g_dragX = p.x;
            g_dragging = false;
            SetCapture(h);
        } else if (hit.kind == H_TEXT && cur() && cur()->ed) SetFocus(cur()->ed);
        return 0;
    }
    case WM_LBUTTONUP: {
        Hit hit = hitTest({ GET_X_LPARAM(l), GET_Y_LPARAM(l) }), was = g_press;
        g_press = {};
        if (g_dragTab >= 0) { ReleaseCapture(); return 0; }
        if (!(hit == was)) return 0;
        if (g_veiled) { if (hit.kind == H_TEXT) unveil(); return 0; }
        if (hit.kind == H_TABX) closeTab(hit.i);
        else if (hit.kind == H_NEW) openRecent();
        else if (hit.kind == H_CMD) run(hit.i);
        return 0;
    }
    case WM_CAPTURECHANGED: g_dragTab = -1; g_dragging = false; return 0;
    case WM_MBUTTONUP: {
        Hit hit = hitTest({ GET_X_LPARAM(l), GET_Y_LPARAM(l) });
        if (!g_veiled && (hit.kind == H_TAB || hit.kind == H_TABX)) closeTab(hit.i);
        return 0;
    }
    case WM_RBUTTONUP: {
        Hit hit = hitTest({ GET_X_LPARAM(l), GET_Y_LPARAM(l) });
        if (!g_veiled && (hit.kind == H_TAB || hit.kind == H_TABX)) tabMenu(hit.i);
        return 0;
    }
    case WM_MOUSEWHEEL: {
        POINT p{ GET_X_LPARAM(l), GET_Y_LPARAM(l) };
        ScreenToClient(h, &p);
        if (p.y < L_.titleH) { g_tabScroll -= GET_WHEEL_DELTA_WPARAM(w); layout(); invalidate(); }
        return 0;
    }
    case WM_COMMAND:
        if ((HWND)l == g_findEdit && HIWORD(w) == EN_CHANGE && !g_loading) findTyped();
        else if (l && (HWND)l == g_findEdit) {
            if (HIWORD(w) == EN_SETFOCUS || HIWORD(w) == EN_KILLFOCUS) invalidate();
        } else if (l && HIWORD(w) == EN_CHANGE && !g_loading) {
            for (auto& t : g_tabs) {
                if (t->ed != (HWND)l || t->locked) continue;
                bool was = t->dirty;
                t->dirty = true;
                t->rev++;
                t->lastEdit = GetTickCount64();
                if (!t->firstEdit) t->firstEdit = t->lastEdit;
                if (t->rev % 8 == 0 || !was) retitle(*t);
                if (!was) invalidate();
                SetTimer(h, TIMER_SAVE, 100, nullptr);
                SetTimer(h, TIMER_STATUS, 30, nullptr);
                if (g_finding) SetTimer(h, TIMER_FIND, 150, nullptr);
            }
        } else if (!l) run(LOWORD(w));
        return 0;
    case WM_NOTIFY:
        if (((NMHDR*)l)->code == EN_SELCHANGE) SetTimer(h, TIMER_STATUS, 30, nullptr);
        return 0;
    case WM_CTLCOLOREDIT:
        SetTextColor((HDC)w, g_t.text);
        SetBkColor((HDC)w, g_t.edit);
        return (LRESULT)g_editBrush;
    case WM_TIMER: {
        if (w == TIMER_SAVE) {
            ULONGLONG now = GetTickCount64();
            bool left = false;
            for (auto& t : g_tabs) {
                if (!t->dirty) continue;
                ULONGLONG wait = std::clamp<ULONGLONG>(t->saveCost * 20, 400, 10000);
                if (now - t->lastEdit >= wait || now - t->firstEdit >= wait * 5) saveTab(*t);
                left |= t->dirty;
            }
            if (!left) KillTimer(h, TIMER_SAVE);
            return 0;
        }
        KillTimer(h, w);
        if (w == TIMER_STATUS) updateStatus();
        else if (w == TIMER_FIND) refreshHits();
        else if (w == TIMER_TOAST) { g_toast.clear(); invalidate(); }
        else if (w == TIMER_SESSION) saveSession();
        return 0;
    }
    case WM_APP_READY:      // the window is up; get the text ready behind the blur
        if (Tab* t = cur()) ensureLoaded(*t);
        return 0;
    case WM_ACTIVATE:
        if (LOWORD(w) == WA_INACTIVE) {
            for (auto& t : g_tabs) saveTab(*t);
        } else if (!g_veiled && cur()) {
            checkDisk(*cur());
        }
        break;
    case WM_SETFOCUS:
        if (g_recEdit) SetFocus(g_recEdit);
        else if (!g_veiled && cur() && cur()->ed) SetFocus(cur()->ed);
        return 0;
    case WM_DROPFILES: {
        HDROP d = (HDROP)w;
        UINT n = DragQueryFileW(d, 0xFFFFFFFF, nullptr, 0);
        vector<wstring> files;
        for (UINT i = 0; i < n; i++) {
            wstring p(DragQueryFileW(d, i, nullptr, 0) + 1, 0);
            p.resize(DragQueryFileW(d, i, p.data(), (UINT)p.size()));
            if (!(GetFileAttributesW(p.c_str()) & FILE_ATTRIBUTE_DIRECTORY)) files.push_back(p);
        }
        DragFinish(d);
        for (auto& p : files) openPath(p);
        return 0;
    }
    case WM_COPYDATA: {     // another copy was started; it hands us its files
        auto* c = (COPYDATASTRUCT*)l;
        if (c->dwData != 1 && c->dwData != 2) return FALSE;
        wstring all((const wchar_t*)c->lpData, c->cbData / 2);
        for (auto& p : split(all, L'\n')) if (!p.empty()) openPath(p);
        if (c->dwData == 2) return TRUE;      // started in the background: don't steal the focus
        if (IsIconic(h)) ShowWindow(h, SW_RESTORE);
        SetForegroundWindow(h);
        return TRUE;
    }
    case WM_GETMINMAXINFO:
        ((MINMAXINFO*)l)->ptMinTrackSize = { S(460), S(240) };
        return 0;
    case WM_SIZE:
        if (w != SIZE_MINIMIZED) { layout(); invalidate(); }
        return 0;
    case WM_DPICHANGED: {
        g_dpi = HIWORD(w);
        makeFonts();
        RECT* r = (RECT*)l;
        SetWindowPos(h, nullptr, r->left, r->top, r->right - r->left, r->bottom - r->top, SWP_NOZORDER | SWP_NOACTIVATE);
        for (auto& t : g_tabs) if (t->ed) styleEditor(*t);
        layout();
        invalidate();
        return 0;
    }
    case WM_ERASEBKGND: return 1;
    case WM_PAINT: {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(h, &ps);
        if (!IsRectEmpty(&ps.rcPaint)) paint(dc, ps.rcPaint);
        EndPaint(h, &ps);
        return 0;
    }
    case WM_QUERYENDSESSION: saveAll(); return TRUE;
    case WM_CLOSE:
        if (saveAll()) DestroyWindow(h);
        return 0;
    case WM_DESTROY:
        if (g_tabs.empty()) saveSession();
        for (auto& t : g_tabs) if (t->note) logRecent(L'T', t->path, t->title);
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(h, m, w, l);
}

static wstring knownFolder(REFKNOWNFOLDERID id) {
    PWSTR p = nullptr;
    wstring s;
    if (SUCCEEDED(SHGetKnownFolderPath(id, 0, nullptr, &p))) s = p;
    CoTaskMemFree(p);
    return s;
}

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE, PWSTR, int show) {
    // --home <folder> keeps everything (settings, notes, backups) in that folder.
    vector<wstring> files;
    wstring home;
    int argc = 0;
    LPWSTR* argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    for (int i = 1; i < argc; i++) {
        if (!wcscmp(argv[i], L"--home") && i + 1 < argc) home = fullPath(argv[++i]);
        else files.push_back(fullPath(argv[i]));
    }
    LocalFree(argv);
    if (home.empty()) {
        g_home = knownFolder(FOLDERID_LocalAppData) + L"\\BetterNotepad";
        g_notes = knownFolder(FOLDERID_Documents) + L"\\Better Notepad";
        g_backups = g_home + L"\\Backups";
    } else {
        g_home = home;
        g_notes = home + L"\\Notes";
        g_backups = home + L"\\Backups";
    }
    g_notesHome = g_notes;

    // One window per home folder. A second start passes its files to the first and leaves.
    size_t id = std::hash<wstring>()(lowerKey(g_home));
    wstring cls = kClass + (home.empty() ? L"" : L"-" + std::to_wstring(id));
    HANDLE mutex = CreateMutexW(nullptr, FALSE, (L"Local\\" + cls).c_str());
    if (GetLastError() == ERROR_ALREADY_EXISTS) {
        for (int i = 0; i < 100; i++, Sleep(50)) {
            // The first copy may be on its way out; if it goes, carry on as the only one.
            CloseHandle(mutex);
            mutex = CreateMutexW(nullptr, FALSE, (L"Local\\" + cls).c_str());
            if (GetLastError() != ERROR_ALREADY_EXISTS) break;
            HWND other = FindWindowW(cls.c_str(), nullptr);
            if (!other) continue;
            wstring all;
            for (auto& f : files) all += f + L"\n";
            bool quiet = show == SW_SHOWNOACTIVATE || show == SW_SHOWMINNOACTIVE || show == SW_SHOWNA;
            COPYDATASTRUCT c{ quiet ? 2u : 1u, (DWORD)(all.size() * 2), all.data() };
            DWORD pid;
            GetWindowThreadProcessId(other, &pid);
            AllowSetForegroundWindow(pid);
            if (SendMessageW(other, WM_COPYDATA, 0, (LPARAM)&c)) return 0;
        }
    }

    (void)OleInitialize(nullptr);
    SHCreateDirectoryExW(nullptr, g_home.c_str(), nullptr);
    loadSession();

    WNDCLASSEXW wc{ sizeof wc };
    wc.style = CS_DBLCLKS;
    wc.lpfnWndProc = wndProc;
    wc.hInstance = inst;
    wc.hIcon = LoadIconW(inst, MAKEINTRESOURCEW(1));
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    wc.lpszClassName = cls.c_str();
    RegisterClassExW(&wc);
    wc.style = 0;
    wc.lpfnWndProc = boxProc;
    wc.lpszClassName = kBoxClass;
    RegisterClassExW(&wc);

    int dpi = GetDpiForSystem();
    CreateWindowExW(0, cls.c_str(), kTitle, WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT,
                    MulDiv(1000, dpi, 96), MulDiv(700, dpi, 96), nullptr, nullptr, inst, nullptr);
    if (!g_wnd) return 1;

    for (auto& f : files) openPath(f);
    if (g_tabs.empty()) newTab();
    g_active = std::clamp(g_active, 0, (int)g_tabs.size() - 1);
    layout();

    if (show != SW_SHOWDEFAULT && show != SW_SHOWNORMAL && show != SW_SHOW) g_place.showCmd = show;
    RECT& r = g_place.rcNormalPosition;
    if (r.right > r.left && MonitorFromRect(&r, MONITOR_DEFAULTTONULL)) SetWindowPlacement(g_wnd, &g_place);
    else ShowWindow(g_wnd, g_place.showCmd ? g_place.showCmd : SW_SHOWNORMAL);
    UpdateWindow(g_wnd);
    PostMessageW(g_wnd, WM_APP_READY, 0, 0);

    MSG m;
    while (GetMessageW(&m, nullptr, 0, 0) > 0) {
        if (recentFilter(m) || hotkey(m)) continue;
        TranslateMessage(&m);
        DispatchMessageW(&m);
    }
    return 0;
}
