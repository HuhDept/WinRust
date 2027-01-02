// BetterVolume: a faster, calmer replacement for the Windows volume mixer (SndVol.exe).
// One file, plain Win32 + GDI + Core Audio. Build with build.ps1.

#define UNICODE
#define _UNICODE
#define NOMINMAX
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <windowsx.h>
#include <mmdeviceapi.h>
#include <audiopolicy.h>
#include <endpointvolume.h>
#include <appmodel.h>
#include <dwmapi.h>
#include <shellapi.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <tlhelp32.h>
#include <wrl/client.h>
#include <wrl/implements.h>
#include <initguid.h>   // last, so it only applies to the property keys below
#include <functiondiscoverykeys_devpkey.h>
#include <algorithm>
#include <atomic>
#include <cmath>
#include <condition_variable>
#include <deque>
#include <mutex>
#include <string>
#include <thread>
#include <vector>

using Microsoft::WRL::ComPtr;
using std::vector;
using std::wstring;

static const wchar_t* kClass = L"BetterVolumeWindow";
static const wchar_t* kTitle = L"BetterVolume";
static const wchar_t* kRegKey = L"Software\\BetterVolume";

enum { WM_APP_LOOK = WM_APP + 1 };
enum { TIMER_TICK = 1 };

// How sound decides the order. An app has to be heard for a moment before it is bumped to
// the front, and stays "live" through short gaps, so pings and pauses don't move anything.
static const double kBumpAfterMs = 500, kGapMs = 1000, kQuietAfterMs = 5000;
static const float kAudible = 0.0005f;

// ---------------------------------------------------------------- audio types

// Undocumented but stable since Windows 7: the only way to set the default device from code.
MIDL_INTERFACE("f8679f50-850a-41cf-9c72-430f290290c8")
IPolicyConfig : public IUnknown {
    virtual HRESULT STDMETHODCALLTYPE GetMixFormat(PCWSTR, void**) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetDeviceFormat(PCWSTR, INT, void**) = 0;
    virtual HRESULT STDMETHODCALLTYPE ResetDeviceFormat(PCWSTR) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetDeviceFormat(PCWSTR, void*, void*) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetProcessingPeriod(PCWSTR, INT, void*, void*) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetProcessingPeriod(PCWSTR, void*) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetShareMode(PCWSTR, void*) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetShareMode(PCWSTR, void*) = 0;
    virtual HRESULT STDMETHODCALLTYPE GetPropertyValue(PCWSTR, const PROPERTYKEY&, PROPVARIANT*) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetPropertyValue(PCWSTR, const PROPERTYKEY&, PROPVARIANT*) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetDefaultEndpoint(PCWSTR, ERole) = 0;
    virtual HRESULT STDMETHODCALLTYPE SetEndpointVisibility(PCWSTR, INT) = 0;
};
static const CLSID CLSID_PolicyConfigClient =
    { 0x870af99c, 0x171d, 0x4f9e, { 0xaf, 0x0d, 0xe6, 0x3d, 0xf4, 0x0c, 0x2b, 0xc9 } };

struct Session {
    ComPtr<IAudioSessionControl2> control;
    ComPtr<ISimpleAudioVolume> volume;
    ComPtr<IAudioMeterInformation> meter;
    AudioSessionState state = AudioSessionStateInactive;
};

// One column in the window. strips[0] is always the master.
struct Strip {
    int uid = 0;
    DWORD pid = 0;
    bool master = false, system = false;
    bool dead = false;             // app closed while the mouse was here; removed once it leaves
    vector<Session> sessions;
    wstring name;
    HBITMAP icon = nullptr;
    float vol = 1;
    bool mute = false;
    float level = 0;               // what the meter shows, 0..1 of the slider
    int drawnLevelPx = -1;
    double heardFor = 0, lastHeard = -1e12;
    bool live = false;
};

struct Device {
    ComPtr<IMMDevice> device;
    ComPtr<IAudioSessionManager2> manager;
};

struct LookJob { int uid; DWORD pid; int size; };
struct LookResult { int uid; int size; wstring name; HBITMAP icon; };

// ---------------------------------------------------------------- state

static HWND g_wnd;
static int g_dpi = 96, g_unit = 96;   // g_unit is the dpi times the user's scale
static bool g_dark = true;
static vector<Strip> g_strips;
static int g_nextUid = 1;

static ComPtr<IMMDeviceEnumerator> g_enum;
static ComPtr<IAudioEndpointVolume> g_masterVol;
static ComPtr<IAudioMeterInformation> g_masterMeter;
static vector<Device> g_devices;
static std::atomic<bool> g_devicesDirty{ false }, g_sessionsDirty{ false };
static double g_nextRetry = 0, g_lastTick = 0, g_nextSlowPoll = 0;

static HDC g_mem;
static HBITMAP g_memBmp;
static uint32_t* g_px;
static int g_w, g_h;
static HFONT g_fontName, g_fontNum, g_fontGlyph, g_fontGlyphBig, g_fontTiny;

static int g_stripW = 88;          // in 96-dpi units; shrinks when the screen gets full
static int g_scroll = 0;
static int g_cols = 1, g_rows = 1; // how the apps are stacked right now
// What the user asked for by dragging the window's edges. Widths are in 96-dpi units.
static int g_wantRows = 1, g_minW = 450, g_maxW = 0;   // no g_maxW: as wide as the apps need
static double g_zoom = 1;
static bool g_sizing = false;
static struct { int unit, w, h; double zoom; bool bar, tight; } g_from;   // when a drag started
static bool g_needFit = false, g_dockRight = true, g_menuOpen = false;
static int g_hoverUid = -1, g_hoverPart = 0;
static int g_dragUid = -1, g_dragOffset = 0;
static bool g_barDrag = false;
static int g_barGrab = 0;
static int g_keyUid = -1;
static bool g_showKeys = false;

static std::mutex g_jobLock;
static std::condition_variable g_jobReady;
static std::deque<LookJob> g_jobs;

static double Now() {
    static LARGE_INTEGER f = [] { LARGE_INTEGER x; QueryPerformanceFrequency(&x); return x; }();
    LARGE_INTEGER c;
    QueryPerformanceCounter(&c);
    return c.QuadPart * 1000.0 / f.QuadPart;
}
static int S(int v) { return MulDiv(v, g_unit, 96); }   // layout units to pixels, at the user's scale

// ---------------------------------------------------------------- layout (96-dpi units)

static const int kPad = 8, kMasterW = 112, kStripMax = 88, kStripMin = 60;
static const int kIconY = 14, kIcon = 32, kNameY = 52, kNameH = 32;
static const int kChanY = 98, kChanH = 150, kChanW = 14, kThumbW = 26, kThumbH = 8;
static const int kNumY = 256, kNumH = 18, kMuteY = 272, kMuteH = 24, kMuteW = 40;
static const int kHeight = 312, kRowH = 296;   // one row, and each row stacked under it
static const double kZoomMin = 0.5, kZoomMax = 1.6;
static const int kBarH = 16, kBarSpace = 20;   // scroll bar, only there when the apps don't fit
static const int kMinW = 450;      // same as SndVol's window, even with nothing to put there

enum Part { PartNone, PartHead, PartChannel, PartMute };

static int StripsLeft() { return S(kPad + kMasterW + 4); }
static int BodyH() { return S(kHeight + (g_rows - 1) * kRowH); }
static int RowOf(int i) { return i == 0 || g_rows == 1 ? 0 : std::min((i - 1) / g_cols, g_rows - 1); }
static int RowTop(int i) { return S(RowOf(i) * kRowH); }
// The master's slider runs the full height of the stack; the controls under it move down to match.
static int Stretch(int i) { return i ? 0 : BodyH() - S(kHeight); }
static int ChanTop(int i) { return RowTop(i) + S(kChanY); }
static int ChanLen(int i) { return S(kChanH) + Stretch(i); }
static RECT StripRect(int i) {
    if (i == 0) return { S(kPad), S(kPad), S(kPad + kMasterW), BodyH() - S(kPad) };
    int row = RowOf(i), x = StripsLeft() + (i - 1 - row * g_cols) * S(g_stripW) - g_scroll;
    if (g_rows == 1) x = StripsLeft() + (i - 1) * S(g_stripW) - g_scroll;
    int y = RowTop(i);
    return { x, y, x + S(g_stripW), row == g_rows - 1 ? BodyH() : y + S(kRowH) };
}
static RECT ChannelRect(int i) {
    RECT r = StripRect(i);
    int c = (r.left + r.right) / 2;
    return { c - S(kThumbW) / 2 - 1, ChanTop(i) - S(kThumbH), c + S(kThumbW) / 2 + 2, ChanTop(i) + ChanLen(i) + S(kThumbH) };
}
static int MaxScroll() {
    int n = (int)g_strips.size() - 1, cols = g_rows == 1 ? n : std::max(g_cols, n - (g_rows - 1) * g_cols);
    int content = StripsLeft() + cols * S(g_stripW) + S(kPad);
    return std::max(0, content - g_w);
}
static bool HasBar() { return MaxScroll() > 0 && g_h > BodyH(); }
static RECT BarTrack() { return { S(kPad), BodyH(), g_w - S(kPad), BodyH() + S(kBarH) }; }
static RECT BarThumb() {
    RECT t = BarTrack();
    int track = t.right - t.left, view = g_w - StripsLeft(), max = std::max(1, MaxScroll());
    int len = std::max(S(60), MulDiv(track, view, view + max));
    t.left += MulDiv(track - len, g_scroll, max);
    t.right = t.left + len;
    return t;
}
static int IndexOf(int uid) {
    for (size_t i = 0; i < g_strips.size(); i++)
        if (g_strips[i].uid == uid) return (int)i;
    return -1;
}
static int HitTest(POINT p, Part& part) {
    part = PartNone;
    for (int i = 0; i < (int)g_strips.size(); i++) {
        if (i > 0 && p.x < StripsLeft()) break;
        RECT r = StripRect(i);
        if (p.x < r.left || p.x >= r.right || p.y < RowTop(i) || p.y >= r.bottom) continue;
        int y = p.y - RowTop(i);
        if (y < S(kChanY) - S(kThumbH)) part = PartHead;
        else if (y < S(kNumY) + Stretch(i)) part = PartChannel;
        else if (y >= S(kMuteY) + Stretch(i)) part = PartMute;
        return i;
    }
    return -1;
}

// ---------------------------------------------------------------- drawing

struct Theme { COLORREF bg, panel, hover, text, dim, groove, fill, level, muted, thumb; };
static const Theme kDark = { RGB(32,32,32), RGB(43,43,43), RGB(61,61,61), RGB(245,245,245), RGB(160,160,160),
                             RGB(62,62,62), RGB(38,84,112), RGB(96,205,255), RGB(96,96,96), RGB(255,255,255) };
static const Theme kLight = { RGB(243,243,243), RGB(255,255,255), RGB(226,226,226), RGB(27,27,27), RGB(96,96,96),
                              RGB(214,214,214), RGB(163,204,238), RGB(0,103,192), RGB(165,165,165), RGB(40,40,40) };
static const Theme& T() { return g_dark ? kDark : kLight; }

// Anti-aliased rounded rectangle straight into the back buffer.
static void Round(float x, float y, float w, float h, float rad, COLORREF c, int clipLeft) {
    if (w <= 0 || h <= 0) return;
    GdiFlush();
    rad = std::min(rad, std::min(w, h) / 2);
    int x0 = std::max(clipLeft, (int)std::floor(x)), x1 = std::min(g_w, (int)std::ceil(x + w));
    int y0 = std::max(0, (int)std::floor(y)), y1 = std::min(g_h, (int)std::ceil(y + h));
    float cx = x + w / 2, cy = y + h / 2, hx = w / 2 - rad, hy = h / 2 - rad;
    int cr = GetRValue(c), cg = GetGValue(c), cb = GetBValue(c);
    for (int py = y0; py < y1; py++) {
        uint32_t* row = g_px + (size_t)py * g_w;
        for (int px = x0; px < x1; px++) {
            float dx = std::max(std::fabs(px + 0.5f - cx) - hx, 0.0f);
            float dy = std::max(std::fabs(py + 0.5f - cy) - hy, 0.0f);
            float a = rad + 0.5f - std::sqrt(dx * dx + dy * dy);
            if (a <= 0) continue;
            if (a >= 1) { row[px] = (cr << 16) | (cg << 8) | cb; continue; }
            int k = (int)(a * 256);
            uint32_t d = row[px];
            int r = (d >> 16) & 255, g = (d >> 8) & 255, b = d & 255;
            r += ((cr - r) * k) >> 8; g += ((cg - g) * k) >> 8; b += ((cb - b) * k) >> 8;
            row[px] = (r << 16) | (g << 8) | b;
        }
    }
}
static void Fill(RECT r, COLORREF c) {
    SetDCBrushColor(g_mem, c);
    FillRect(g_mem, &r, (HBRUSH)GetStockObject(DC_BRUSH));
}
static void Text(HFONT f, const wchar_t* s, RECT r, COLORREF c, UINT flags) {
    SelectObject(g_mem, f);
    SetTextColor(g_mem, c);
    DrawTextW(g_mem, s, -1, &r, flags | DT_NOPREFIX);
}

// Up to two centred lines, cut off with "..." (DrawText can only do that on one line).
static void DrawName(const wstring& s, RECT r, COLORREF c) {
    SelectObject(g_mem, g_fontName);
    int fit = 0, len = (int)s.size(), width = r.right - r.left;
    SIZE sz;
    GetTextExtentExPointW(g_mem, s.c_str(), len, width, &fit, nullptr, &sz);
    int split = len;
    if (fit < len) {
        size_t space = s.rfind(L' ', fit);
        if (space != wstring::npos && space > 0) split = (int)space;
    }
    RECT line = r;
    line.bottom = r.top + (r.bottom - r.top) / 2;
    Text(g_fontName, s.substr(0, split).c_str(), line, c, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOCLIP);
    if (split >= len) return;
    line.top = line.bottom;
    line.bottom = r.bottom;
    Text(g_fontName, s.c_str() + split + 1, line, c, DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOCLIP);
}

static int LevelPx(int i) { return (int)(g_strips[i].level * ChanLen(i) + 0.5f); }

static void DrawChannel(int i) {
    Strip& s = g_strips[i];
    int clip = i ? StripsLeft() : 0;
    RECT r = ChannelRect(i);
    RECT bg = r;
    bg.left = std::max<LONG>(bg.left, clip);
    if (bg.left < bg.right) Fill(bg, i ? T().bg : T().panel);
    float cx = (r.left + r.right) / 2.0f, w = (float)S(kChanW), h = (float)ChanLen(i), top = (float)ChanTop(i);
    float x = std::floor(cx - w / 2), bottom = top + h, rad = w / 2;
    Round(x, top, w, h, rad, T().groove, clip);
    s.drawnLevelPx = LevelPx(i);
    if (s.dead) return;
    // The fill has to keep the groove's rounded bottom, so very low values are drawn at least
    // as tall as they are wide and hidden behind the thumb.
    float volH = s.vol * h;
    if (volH >= 1) Round(x, bottom - std::max(volH, w), w, std::max(volH, w), rad, s.mute ? T().muted : T().fill, clip);
    if (!s.mute && s.drawnLevelPx > 0) {
        float in = (float)S(3), lw = w - 2 * in;
        float lh = std::max((float)s.drawnLevelPx - in, lw);
        Round(x + in, bottom - in - lh, lw, lh, lw / 2, T().level, clip);
    }
    float tw = (float)S(kThumbW), th = (float)S(kThumbH);
    Round(std::floor(cx - tw / 2), bottom - volH - th / 2, tw, th, th / 2, s.mute ? T().dim : T().thumb, clip);
}

static void DrawStrip(int i) {
    Strip& s = g_strips[i];
    RECT r = StripRect(i);
    int clip = i ? StripsLeft() : 0;
    if (r.right <= clip || r.left >= g_w) return;
    int save = SaveDC(g_mem);
    if (i) IntersectClipRect(g_mem, clip, 0, g_w, g_h);

    bool hover = s.uid == g_hoverUid && g_dragUid < 0;
    if (i == 0) {
        Round((float)r.left, (float)r.top, (float)(r.right - r.left), (float)(r.bottom - r.top), (float)S(8), T().panel, 0);
        if ((hover && g_hoverPart == PartHead) || g_menuOpen)
            Round((float)r.left + S(4), (float)r.top + S(2), (float)(r.right - r.left) - S(8), (float)S(kChanY - kPad - 14), (float)S(6), T().hover, 0);
    } else {
        RECT all = { std::max<LONG>(r.left, clip), r.top, r.right, r.bottom };
        Fill(all, T().bg);
    }

    int cx = (r.left + r.right) / 2, y = RowTop(i), low = y + Stretch(i);
    COLORREF text = s.dead ? T().muted : T().text;
    RECT ico = { cx - S(kIcon) / 2, y + S(kIconY), cx - S(kIcon) / 2 + S(kIcon), y + S(kIconY + kIcon) };
    if (s.master || s.system) {
        const wchar_t* glyph = s.master ? L"\uE7F5" : L"\uEA8F";
        Text(g_fontGlyphBig, glyph, ico, text, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP);
        if (s.master) {
            RECT chev = { ico.right + S(4), ico.top, ico.right + S(20), ico.bottom };
            Text(g_fontTiny, L"\uE70D", chev, T().dim, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP);
        }
    } else if (s.icon) {
        BITMAP b;
        GetObject(s.icon, sizeof b, &b);
        HDC dc = CreateCompatibleDC(g_mem);
        HGDIOBJ old = SelectObject(dc, s.icon);
        BLENDFUNCTION bf = { AC_SRC_OVER, 0, (BYTE)(s.dead ? 80 : 255), AC_SRC_ALPHA };
        AlphaBlend(g_mem, ico.left, ico.top, S(kIcon), S(kIcon), dc, 0, 0, b.bmWidth, std::abs(b.bmHeight), bf);
        SelectObject(dc, old);
        DeleteDC(dc);
    }
    RECT name = { r.left + S(5), y + S(kNameY), r.right - S(5), y + S(kNameY + kNameH) };
    DrawName(s.name, name, text);

    DrawChannel(i);

    RECT num = { r.left, low + S(kNumY), r.right, low + S(kNumY + kNumH) };
    wchar_t buf[16];
    wsprintfW(buf, L"%d", (int)(s.vol * 100 + 0.5f));
    if (!s.dead) Text(g_fontNum, buf, num, s.mute ? T().dim : T().text, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

    RECT mute = { cx - S(kMuteW) / 2, low + S(kMuteY), cx + S(kMuteW) / 2, low + S(kMuteY + kMuteH) };
    if (hover && g_hoverPart == PartMute && !s.dead)
        Round((float)mute.left, (float)mute.top, (float)(mute.right - mute.left), (float)(mute.bottom - mute.top), (float)S(5), T().hover, clip);
    if (!s.dead)
        Text(g_fontGlyph, s.mute ? L"\uE74F" : L"\uE767", mute, s.mute ? T().level : T().dim, DT_CENTER | DT_VCENTER | DT_SINGLELINE);

    if (g_showKeys && s.uid == g_keyUid)
        Round((float)r.left + S(16), (float)(y + S(kNameY + kNameH + 2)), (float)(r.right - r.left) - S(32), (float)S(3), (float)S(2), T().level, clip);
    RestoreDC(g_mem, save);
}

static void DrawBar() {
    if (!g_px || !HasBar()) return;
    RECT t = BarTrack(), b = BarThumb();
    Fill({ 0, t.top, g_w, g_h }, T().bg);
    Round((float)t.left, (float)t.top, (float)(t.right - t.left), (float)(t.bottom - t.top), (float)S(8), T().panel, 0);
    Round((float)b.left, (float)b.top, (float)(b.right - b.left), (float)(b.bottom - b.top), (float)S(8), T().muted, 0);
    RECT dirty = { 0, t.top, g_w, g_h };
    InvalidateRect(g_wnd, &dirty, FALSE);
}
static void DrawAll() {
    if (!g_px) return;
    Fill({ 0, 0, g_w, g_h }, T().bg);
    for (int i = 0; i < (int)g_strips.size(); i++) DrawStrip(i);
    DrawBar();
    InvalidateRect(g_wnd, nullptr, FALSE);
}
static void Redraw(int i) {
    if (i < 0 || !g_px) return;
    DrawStrip(i);
    RECT r = StripRect(i);
    r.top = 0; r.bottom = g_h;
    InvalidateRect(g_wnd, &r, FALSE);
}
static void RedrawChannel(int i) {
    if (!g_px) return;
    DrawChannel(i);
    RECT r = ChannelRect(i);
    if (i) r.left = std::max<LONG>(r.left, StripsLeft());
    InvalidateRect(g_wnd, &r, FALSE);
}

static void ResizeBuffer(int w, int h) {
    if (w <= 0 || h <= 0 || (w == g_w && h == g_h && g_px)) return;
    BITMAPINFO bi = {};
    bi.bmiHeader = { sizeof(BITMAPINFOHEADER), w, -h, 1, 32, BI_RGB };
    HBITMAP bmp = CreateDIBSection(nullptr, &bi, DIB_RGB_COLORS, (void**)&g_px, nullptr, 0);
    if (!g_mem) { g_mem = CreateCompatibleDC(nullptr); SetBkMode(g_mem, TRANSPARENT); }
    SelectObject(g_mem, bmp);
    if (g_memBmp) DeleteObject(g_memBmp);
    g_memBmp = bmp;
    g_w = w; g_h = h;
    g_scroll = std::min(g_scroll, MaxScroll());
}

static HFONT MakeFont(int px, int weight, const wchar_t* face) {
    return CreateFontW(-S(px), 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, face);
}
static void MakeFonts() {
    for (HFONT f : { g_fontName, g_fontNum, g_fontGlyph, g_fontGlyphBig, g_fontTiny }) if (f) DeleteObject(f);
    // Windows 11 ships Segoe Fluent Icons; Windows 10 has the same symbols in MDL2 Assets.
    static const wchar_t* icons = [] {
        bool found = false;
        LOGFONTW lf = {};
        lf.lfCharSet = DEFAULT_CHARSET;
        wcscpy_s(lf.lfFaceName, L"Segoe Fluent Icons");
        HDC dc = GetDC(nullptr);
        EnumFontFamiliesExW(dc, &lf, [](const LOGFONTW*, const TEXTMETRICW*, DWORD, LPARAM p) { *(bool*)p = true; return 0; }, (LPARAM)&found, 0);
        ReleaseDC(nullptr, dc);
        return found ? L"Segoe Fluent Icons" : L"Segoe MDL2 Assets";
    }();
    g_fontName = MakeFont(12, FW_NORMAL, L"Segoe UI");
    g_fontNum = MakeFont(13, FW_SEMIBOLD, L"Segoe UI");
    g_fontGlyph = MakeFont(16, FW_NORMAL, icons);
    g_fontGlyphBig = MakeFont(28, FW_NORMAL, icons);
    g_fontTiny = MakeFont(10, FW_NORMAL, icons);
}

static void ReadTheme() {
    DWORD light = 1, size = sizeof light;
    RegGetValueW(HKEY_CURRENT_USER, L"Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize",
                 L"AppsUseLightTheme", RRF_RT_REG_DWORD, nullptr, &light, &size);
    g_dark = !light;
    if (g_wnd) {
        BOOL d = g_dark;
        DwmSetWindowAttribute(g_wnd, 20 /*DWMWA_USE_IMMERSIVE_DARK_MODE*/, &d, sizeof d);
    }
}

// ---------------------------------------------------------------- app names and icons (worker thread)

static wstring ProcessPath(HANDLE h) {
    wchar_t buf[1024];
    DWORD n = _countof(buf);
    return QueryFullProcessImageNameW(h, 0, buf, &n) ? wstring(buf, n) : L"";
}
static wstring FileName(const wstring& path) {
    size_t p = path.find_last_of(L'\\');
    return p == wstring::npos ? path : path.substr(p + 1);
}
static wstring Stem(const wstring& path) {
    wstring f = FileName(path);
    size_t p = f.find_last_of(L'.');
    return p == wstring::npos ? f : f.substr(0, p);
}
static wstring PathOfPid(DWORD pid) {
    HANDLE h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid);
    if (!h) return L"";
    wstring p = ProcessPath(h);
    CloseHandle(h);
    return p;
}
static wstring FileDescription(const wstring& path) {
    DWORD dummy, n = GetFileVersionInfoSizeW(path.c_str(), &dummy);
    if (!n) return L"";
    vector<BYTE> data(n);
    if (!GetFileVersionInfoW(path.c_str(), 0, n, data.data())) return L"";
    struct { WORD lang, cp; }* tr;
    UINT len;
    if (!VerQueryValueW(data.data(), L"\\VarFileInfo\\Translation", (void**)&tr, &len) || len < sizeof *tr) return L"";
    wchar_t key[64];
    wsprintfW(key, L"\\StringFileInfo\\%04x%04x\\FileDescription", tr->lang, tr->cp);
    wchar_t* text;
    if (!VerQueryValueW(data.data(), key, (void**)&text, &len) || !len) return L"";
    wstring s = text;
    while (!s.empty() && iswspace(s.back())) s.pop_back();
    return s;
}

// The shell hands back some icons with plain alpha, but AlphaBlend wants it premultiplied.
static void Premultiply(HBITMAP bmp) {
    DIBSECTION d;
    if (GetObject(bmp, sizeof d, &d) != sizeof d || d.dsBm.bmBitsPixel != 32) return;
    BYTE* px = (BYTE*)d.dsBm.bmBits;
    size_t n = (size_t)d.dsBm.bmWidth * std::abs(d.dsBm.bmHeight);
    bool plain = false;
    for (size_t i = 0; i < n && !plain; i++) plain = std::max({ px[i * 4], px[i * 4 + 1], px[i * 4 + 2] }) > px[i * 4 + 3];
    if (!plain) return;
    for (size_t i = 0; i < n; i++)
        for (int c = 0; c < 3; c++) px[i * 4 + c] = (BYTE)(px[i * 4 + c] * px[i * 4 + 3] / 255);
}

static LookResult* Look(const LookJob& job) {
    auto* res = new LookResult{ job.uid, job.size, L"", nullptr };
    DWORD pid = job.pid;
    wstring path = PathOfPid(pid);
    // Apps built on WebView2 play sound from a helper; walk up to the app that owns it.
    if (_wcsicmp(FileName(path).c_str(), L"msedgewebview2.exe") == 0) {
        HANDLE snap = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if (snap != INVALID_HANDLE_VALUE) {
            for (int hop = 0; hop < 4 && _wcsicmp(FileName(path).c_str(), L"msedgewebview2.exe") == 0; hop++) {
                PROCESSENTRY32W pe = { sizeof pe };
                DWORD parent = 0;
                for (BOOL ok = Process32FirstW(snap, &pe); ok; ok = Process32NextW(snap, &pe))
                    if (pe.th32ProcessID == pid) { parent = pe.th32ParentProcessID; break; }
                wstring up = parent ? PathOfPid(parent) : L"";
                if (up.empty()) break;
                pid = parent;
                path = up;
            }
            CloseHandle(snap);
        }
    }

    ComPtr<IShellItem> item;
    if (HANDLE h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, FALSE, pid)) {   // Store apps
        wchar_t aumid[256];
        UINT32 n = _countof(aumid);
        if (GetApplicationUserModelId(h, &n, aumid) == ERROR_SUCCESS &&
            SUCCEEDED(SHCreateItemFromParsingName((wstring(L"shell:AppsFolder\\") + aumid).c_str(), nullptr, IID_PPV_ARGS(&item)))) {
            PWSTR name;
            if (SUCCEEDED(item->GetDisplayName(SIGDN_NORMALDISPLAY, &name))) { res->name = name; CoTaskMemFree(name); }
        }
        CloseHandle(h);
    }
    if (res->name.empty() && !path.empty()) res->name = FileDescription(path);
    if (res->name.empty()) res->name = Stem(path);
    if (!item && !path.empty()) SHCreateItemFromParsingName(path.c_str(), nullptr, IID_PPV_ARGS(&item));
    ComPtr<IShellItemImageFactory> img;
    if (item && SUCCEEDED(item.As(&img)) && SUCCEEDED(img->GetImage({ job.size, job.size }, SIIGBF_ICONONLY, &res->icon)))
        Premultiply(res->icon);
    return res;
}
static void LookThread() {
    CoInitializeEx(nullptr, COINIT_APARTMENTTHREADED);
    for (;;) {
        LookJob job;
        {
            std::unique_lock<std::mutex> l(g_jobLock);
            g_jobReady.wait(l, [] { return !g_jobs.empty(); });
            job = g_jobs.front();
            g_jobs.pop_front();
        }
        LookResult* r = Look(job);
        if (!PostMessageW(g_wnd, WM_APP_LOOK, 0, (LPARAM)r)) delete r;
    }
}
static void RequestLook(const Strip& s) {
    if (s.master || s.system) return;
    { std::lock_guard<std::mutex> l(g_jobLock); g_jobs.push_back({ s.uid, s.pid, S(kIcon) }); }
    g_jobReady.notify_one();
}

// ---------------------------------------------------------------- audio

// Windows calls these on its own threads, so they only raise a flag for the next tick.
class DeviceEvents : public Microsoft::WRL::RuntimeClass<Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>, IMMNotificationClient> {
public:
    STDMETHODIMP OnDeviceStateChanged(LPCWSTR, DWORD) override { g_devicesDirty = true; return S_OK; }
    STDMETHODIMP OnDeviceAdded(LPCWSTR) override { g_devicesDirty = true; return S_OK; }
    STDMETHODIMP OnDeviceRemoved(LPCWSTR) override { g_devicesDirty = true; return S_OK; }
    STDMETHODIMP OnDefaultDeviceChanged(EDataFlow, ERole, LPCWSTR) override { g_devicesDirty = true; return S_OK; }
    STDMETHODIMP OnPropertyValueChanged(LPCWSTR, const PROPERTYKEY) override { return S_OK; }
};
class SessionEvents : public Microsoft::WRL::RuntimeClass<Microsoft::WRL::RuntimeClassFlags<Microsoft::WRL::ClassicCom>, IAudioSessionNotification> {
public:
    STDMETHODIMP OnSessionCreated(IAudioSessionControl*) override { g_sessionsDirty = true; return S_OK; }
};
static ComPtr<DeviceEvents> g_deviceEvents;
static ComPtr<SessionEvents> g_sessionEvents;

static wstring DeviceText(IMMDevice* d, const PROPERTYKEY& key) {
    ComPtr<IPropertyStore> store;
    wstring out;
    if (d && SUCCEEDED(d->OpenPropertyStore(STGM_READ, &store))) {
        PROPVARIANT v;
        PropVariantInit(&v);
        if (SUCCEEDED(store->GetValue(key, &v)) && v.vt == VT_LPWSTR) out = v.pwszVal;
        PropVariantClear(&v);
    }
    return out;
}
static wstring DeviceName(IMMDevice* d) { return DeviceText(d, PKEY_Device_FriendlyName); }
static wstring DeviceId(IMMDevice* d) {
    PWSTR id;
    if (!d || FAILED(d->GetId(&id))) return L"";
    wstring s = id;
    CoTaskMemFree(id);
    return s;
}

static void LoadSessions() {
    struct Found { DWORD pid; bool system; Session s; wstring label; };
    vector<Found> found;
    for (Device& d : g_devices) {
        ComPtr<IAudioSessionEnumerator> list;
        int n = 0;
        if (!d.manager || FAILED(d.manager->GetSessionEnumerator(&list)) || FAILED(list->GetCount(&n))) continue;
        for (int i = 0; i < n; i++) {
            ComPtr<IAudioSessionControl> c;
            Found f = {};
            if (FAILED(list->GetSession(i, &c)) || FAILED(c.As(&f.s.control)) || FAILED(c.As(&f.s.volume)) || FAILED(c.As(&f.s.meter))) continue;
            if (FAILED(c->GetState(&f.s.state)) || f.s.state == AudioSessionStateExpired) continue;
            f.system = f.s.control->IsSystemSoundsSession() == S_OK;
            if (!f.system) f.s.control->GetProcessId(&f.pid);
            if (!f.system && f.pid == GetCurrentProcessId()) continue;
            found.push_back(std::move(f));
        }
    }
    for (size_t i = 1; i < g_strips.size(); i++) g_strips[i].sessions.clear();
    for (Found& f : found) {
        Strip* s = nullptr;
        for (size_t i = 1; i < g_strips.size(); i++)
            if (g_strips[i].system == f.system && g_strips[i].pid == f.pid) { s = &g_strips[i]; break; }
        if (!s) {
            Strip n;
            n.uid = g_nextUid++;
            n.pid = f.pid;
            n.system = f.system;
            n.name = f.system ? L"System sounds" : Stem(PathOfPid(f.pid));
            g_strips.push_back(std::move(n));
            s = &g_strips.back();
            RequestLook(*s);
        }
        // The one that is playing speaks for the app when it has several.
        if (f.s.state == AudioSessionStateActive) s->sessions.insert(s->sessions.begin(), std::move(f.s));
        else s->sessions.push_back(std::move(f.s));
    }
    for (size_t i = 1; i < g_strips.size(); i++) {
        Strip& s = g_strips[i];
        s.dead = s.sessions.empty();
        if (s.dead) { s.level = 0; s.live = false; s.heardFor = 0; continue; }
        BOOL m = FALSE;
        s.sessions[0].volume->GetMasterVolume(&s.vol);
        s.sessions[0].volume->GetMute(&m);
        s.mute = m;
    }
    g_needFit = true;
}

static void LoadDevices() {
    for (Device& d : g_devices) if (d.manager) d.manager->UnregisterSessionNotification(g_sessionEvents.Get());
    g_devices.clear();
    g_masterVol.Reset();
    g_masterMeter.Reset();

    ComPtr<IMMDevice> def;
    g_enum->GetDefaultAudioEndpoint(eRender, eMultimedia, &def);
    Strip& m = g_strips[0];
    if (def) {
        def->Activate(__uuidof(IAudioEndpointVolume), CLSCTX_ALL, nullptr, (void**)g_masterVol.GetAddressOf());
        def->Activate(__uuidof(IAudioMeterInformation), CLSCTX_ALL, nullptr, (void**)g_masterMeter.GetAddressOf());
        m.name = DeviceName(def.Get());
    } else m.name = L"No output device";
    if (g_masterVol) {
        BOOL mu = FALSE;
        g_masterVol->GetMasterVolumeLevelScalar(&m.vol);
        g_masterVol->GetMute(&mu);
        m.mute = mu;
    }

    // Every connected output, not just the default, so apps sent elsewhere still show up.
    ComPtr<IMMDeviceCollection> all;
    UINT n = 0;
    if (SUCCEEDED(g_enum->EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE, &all))) all->GetCount(&n);
    for (UINT i = 0; i < n; i++) {
        Device d;
        if (FAILED(all->Item(i, &d.device))) continue;
        if (FAILED(d.device->Activate(__uuidof(IAudioSessionManager2), CLSCTX_ALL, nullptr, (void**)d.manager.GetAddressOf()))) continue;
        d.manager->RegisterSessionNotification(g_sessionEvents.Get());
        g_devices.push_back(std::move(d));
    }
    LoadSessions();
}

static void SetVolume(int i, float v) {
    Strip& s = g_strips[i];
    if (s.dead) return;
    v = std::min(1.0f, std::max(0.0f, v));
    s.vol = v;
    if (s.master) {
        if (g_masterVol) {
            g_masterVol->SetMasterVolumeLevelScalar(v, nullptr);
            if (s.mute) g_masterVol->SetMute(FALSE, nullptr);
        }
    } else for (Session& x : s.sessions) {
        x.volume->SetMasterVolume(v, nullptr);
        if (s.mute) x.volume->SetMute(FALSE, nullptr);
    }
    s.mute = false;
    Redraw(i);
}
static void ToggleMute(int i) {
    Strip& s = g_strips[i];
    if (s.dead) return;
    s.mute = !s.mute;
    if (s.master) { if (g_masterVol) g_masterVol->SetMute(s.mute, nullptr); }
    else for (Session& x : s.sessions) x.volume->SetMute(s.mute, nullptr);
    Redraw(i);
}

// ---------------------------------------------------------------- order and size

static bool MouseOver() {
    POINT p;
    return GetCursorPos(&p) && WindowFromPoint(p) == g_wnd;
}
static bool LayoutFrozen() { return g_sizing || g_menuOpen || g_dragUid >= 0 || g_barDrag || MouseOver(); }
static bool OrderFrozen() { return GetForegroundWindow() == g_wnd || LayoutFrozen(); }

// Live apps go first; everyone keeps their place relative to the rest.
static bool SortLiveFirst() {
    auto live = [](const Strip& s) { return s.live && !s.system; };
    auto begin = g_strips.begin() + 1;
    if (std::is_partitioned(begin, g_strips.end(), live)) return false;
    std::stable_partition(begin, g_strips.end(), live);
    return true;
}
// Used once, before the window is shown: heard now, then playing, then the rest.
static void SortAtOpen() {
    for (size_t i = 1; i < g_strips.size(); i++) {
        Strip& s = g_strips[i];
        for (Session& x : s.sessions) {
            float p = 0;
            if (x.state == AudioSessionStateActive && SUCCEEDED(x.meter->GetPeakValue(&p)) && p > kAudible) s.live = true;
        }
        if (s.live) { s.lastHeard = Now(); s.heardFor = kBumpAfterMs; }
    }
    auto rank = [](const Strip& s) {
        return s.system ? 3 : s.live ? 0 : !s.sessions.empty() && s.sessions[0].state == AudioSessionStateActive ? 1 : 2;
    };
    std::stable_sort(g_strips.begin() + 1, g_strips.end(), [&](const Strip& a, const Strip& b) { return rank(a) < rank(b); });
}

static void SetUnit() { g_unit = std::max(1, (int)(g_dpi * g_zoom + 0.5)); }

// The space a window's contents can use on this monitor.
static SIZE Room(MONITORINFO& mi, RECT& frame) {
    mi = { sizeof mi };
    GetMonitorInfoW(MonitorFromWindow(g_wnd, MONITOR_DEFAULTTONEAREST), &mi);
    frame = {};
    AdjustWindowRectExForDpi(&frame, (DWORD)GetWindowLongPtrW(g_wnd, GWL_STYLE), FALSE, 0, g_dpi);
    // The bottom frame is mostly invisible, so it may hang over the edge.
    return { mi.rcWork.right - mi.rcWork.left - (frame.right - frame.left) - MulDiv(24, g_dpi, 96), mi.rcWork.bottom - mi.rcWork.top + frame.top };
}
struct Layout { int rows, cols, stripW, need, h; };
// Columns get narrower before anything has to scroll.
static Layout Arrange(int rows, int width) {
    int n = std::max(1, (int)g_strips.size() - 1), fixed = StripsLeft() + S(kPad);
    Layout l;
    l.rows = std::max(1, std::min(rows, n));
    l.cols = (n + l.rows - 1) / l.rows;
    l.stripW = std::max(kStripMin, std::min(kStripMax, MulDiv(std::max(0, width - fixed) / l.cols, 96, g_unit)));
    if (l.stripW > kStripMin && fixed + l.cols * S(l.stripW) > width) l.stripW--;
    l.need = fixed + l.cols * S(l.stripW);
    l.h = S(kHeight + (l.rows - 1) * kRowH + (l.need > width ? kBarSpace : 0));
    return l;
}
// The most rows, up to the number asked for, that the screen has the height for.
static Layout ArrangeToFit(int rows, int width, int height) {
    Layout l = Arrange(rows, width);
    while (l.rows > 1 && l.h > height) l = Arrange(l.rows - 1, width);
    return l;
}
static void Use(const Layout& l) { g_rows = l.rows; g_cols = l.cols; g_stripW = l.stripW; }

// Stretch the window to the number of apps, staying on screen and within what the user chose.
static void FitWindow(bool force = false) {
    if (g_sizing || (!force && IsIconic(g_wnd))) return;
    bool frozen = !force && LayoutFrozen();
    if (!frozen) {
        for (size_t i = g_strips.size(); i-- > 1;)
            if (g_strips[i].dead) {
                if (g_strips[i].icon) DeleteObject(g_strips[i].icon);
                g_strips.erase(g_strips.begin() + i);
            }
    }
    MONITORINFO mi;
    RECT frame, win;
    SIZE room = Room(mi, frame);
    GetWindowRect(g_wnd, &win);
    int cap = g_maxW ? std::min<int>(room.cx, S(g_maxW)) : room.cx;
    Layout l = ArrangeToFit(g_wantRows, cap, room.cy);
    int w = std::min(cap, std::max(S(g_minW), l.need)) + frame.right - frame.left, h = l.h + frame.bottom - frame.top;

    int x = g_dockRight ? win.right - w : win.left, y = win.top;
    x = std::max<int>(mi.rcWork.left, std::min<int>(x, mi.rcWork.right - w));
    y = std::max<int>(mi.rcWork.top, std::min<int>(y, mi.rcWork.bottom + frame.bottom - h));
    // Never slide things out from under the mouse; finish when it leaves.
    if (frozen && (x != win.left || y != win.top || l.stripW != g_stripW || l.rows != g_rows || (l.rows > 1 && l.cols != g_cols) || w < win.right - win.left)) { DrawAll(); return; }
    g_needFit = std::any_of(g_strips.begin(), g_strips.end(), [](const Strip& s) { return s.dead; });
    Use(l);
    SetWindowPos(g_wnd, nullptr, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    g_scroll = std::min(g_scroll, MaxScroll());
    DrawAll();
}

// ---------------------------------------------------------------- resizing by hand

static void StartSizing() {
    g_from = { g_unit, g_w, g_h, g_zoom, HasBar(), HasBar() || g_stripW < kStripMax };
}
// Sides set the width, top and bottom snap to whole rows, corners scale everything.
static void Sizing(WPARAM edge, RECT& r) {
    g_sizing = true;
    MONITORINFO mi;
    RECT frame;
    SIZE room = Room(mi, frame);
    int fw = frame.right - frame.left, fh = frame.bottom - frame.top;
    int w = r.right - r.left - fw, h = r.bottom - r.top - fh;
    bool left = edge == WMSZ_LEFT || edge == WMSZ_TOPLEFT || edge == WMSZ_BOTTOMLEFT;
    bool top = edge == WMSZ_TOP || edge == WMSZ_TOPLEFT || edge == WMSZ_TOPRIGHT;
    if (edge == WMSZ_LEFT || edge == WMSZ_RIGHT) {
        int fixed = StripsLeft() + S(kPad);
        w = std::max(fixed + S(kStripMin), std::min<int>(w, room.cx));
        int full = fixed + Arrange(g_rows, room.cx).cols * S(kStripMax);
        if (std::abs(w - full) <= S(10)) w = full;   // a small catch where everything just fits
        g_minW = MulDiv(w, 96, g_unit);
        g_maxW = w < full ? g_minW : 0;              // roomier than needed still stretches for new apps
        Layout l = ArrangeToFit(g_rows, w, room.cy);
        Use(l);
        h = l.h;
    } else if (edge == WMSZ_TOP || edge == WMSZ_BOTTOM) {
        w = g_w;
        int rows = 1 + (int)std::floor((h - S(kHeight)) / (double)S(kRowH) + 0.5);
        Layout l = ArrangeToFit(std::max(1, rows), w, room.cy);
        g_wantRows = l.rows;
        Use(l);
        h = l.h;
    } else {
        double w0 = g_from.w, h0 = g_from.h, k = (w * w0 + h * h0) / (w0 * w0 + h0 * h0);
        k = std::min(k, std::max(1.0, std::min(room.cx / w0, room.cy / h0)));
        g_zoom = std::max(kZoomMin, std::min(kZoomMax, g_from.zoom * k));
        int before = g_unit;
        SetUnit();
        if (g_unit != before) MakeFonts();
        w = MulDiv(g_from.w, g_unit, g_from.unit);
        h = BodyH() + (g_from.bar ? S(kBarSpace) : 0);
        if (g_from.tight && !g_maxW) g_minW = g_maxW = MulDiv(g_from.w, 96, g_from.unit);   // keep showing the same part
    }
    if (left) r.left = r.right - w - fw; else r.right = r.left + w + fw;
    if (top) r.top = r.bottom - h - fh; else r.bottom = r.top + h + fh;
    g_scroll = std::min(g_scroll, MaxScroll());
}
static void EndSizing() {
    if (!g_sizing) return;
    g_sizing = false;
    if (g_unit != g_from.unit) for (Strip& s : g_strips) RequestLook(s);   // sharp icons for the new size
    FitWindow(true);
}
// Double-clicking an edge puts back what dragging it changed.
static bool ResetEdge(WPARAM hit) {
    if (hit == HTLEFT || hit == HTRIGHT) { g_minW = kMinW; g_maxW = 0; }
    else if (hit == HTTOP || hit == HTBOTTOM) g_wantRows = 1;
    else if (hit == HTTOPLEFT || hit == HTTOPRIGHT || hit == HTBOTTOMLEFT || hit == HTBOTTOMRIGHT) {
        g_zoom = 1;
        SetUnit();
        MakeFonts();
        for (Strip& s : g_strips) RequestLook(s);
    } else return false;
    FitWindow(true);
    return true;
}

// ---------------------------------------------------------------- the tick: meters, changes, order

static void FlyReload();
static void FlyTick(double dt);
static void Tick() {
    double now = Now(), dt = std::min(now - g_lastTick, 300.0);
    g_lastTick = now;
    if (g_devicesDirty.exchange(false)) { g_sessionsDirty = false; LoadDevices(); FlyReload(); }
    if (g_sessionsDirty.exchange(false)) LoadSessions();

    // Volume keys should feel instant, so the master is read every tick. Apps rarely change
    // their own volume, so those are read a few times a second.
    Strip& m = g_strips[0];
    if (g_masterVol) {
        float v = m.vol;
        BOOL mu = m.mute;
        if (FAILED(g_masterVol->GetMasterVolumeLevelScalar(&v))) {
            if (now > g_nextRetry) { g_devicesDirty = true; g_nextRetry = now + 1000; }
        } else {
            g_masterVol->GetMute(&mu);
            if ((std::fabs(v - m.vol) > 0.001f && g_dragUid != m.uid) || !!mu != m.mute) { m.vol = v; m.mute = mu; Redraw(0); }
        }
    } else if (now > g_nextRetry) { g_devicesDirty = true; g_nextRetry = now + 2000; }

    if (now > g_nextSlowPoll) {
        g_nextSlowPoll = now + 150;
        for (int i = 1; i < (int)g_strips.size(); i++) {
            Strip& s = g_strips[i];
            for (Session& x : s.sessions) {
                AudioSessionState st;
                if (FAILED(x.control->GetState(&st)) || st == AudioSessionStateExpired) { g_sessionsDirty = true; st = AudioSessionStateInactive; }
                x.state = st;
            }
            // An app that moved to another output has a new session doing the playing.
            for (size_t k = 1; k < s.sessions.size(); k++)
                if (s.sessions[0].state != AudioSessionStateActive && s.sessions[k].state == AudioSessionStateActive) std::swap(s.sessions[0], s.sessions[k]);
            if (s.sessions.empty() || s.uid == g_dragUid) continue;
            float v = s.vol;
            BOOL mu = s.mute;
            s.sessions[0].volume->GetMasterVolume(&v);
            s.sessions[0].volume->GetMute(&mu);
            if (std::fabs(v - s.vol) > 0.001f || !!mu != s.mute) { s.vol = v; s.mute = mu; Redraw(i); }
        }
    }

    bool visible = !IsIconic(g_wnd);
    for (int i = 0; i < (int)g_strips.size(); i++) {
        Strip& s = g_strips[i];
        float peak = 0;
        if (s.master) { if (g_masterMeter) g_masterMeter->GetPeakValue(&peak); }
        else for (Session& x : s.sessions) {
            float p = 0;
            if (x.state == AudioSessionStateActive && SUCCEEDED(x.meter->GetPeakValue(&p))) peak = std::max(peak, p);
        }
        if (peak > kAudible) {
            s.heardFor += dt;
            s.lastHeard = now;
            if (s.heardFor >= kBumpAfterMs) s.live = true;
        } else {
            if (now - s.lastHeard > kGapMs) s.heardFor = 0;
            if (now - s.lastHeard > kQuietAfterMs) s.live = false;
        }
        float target = s.mute ? 0 : std::min(1.0f, peak) * s.vol;
        s.level = std::max(target, s.level - (float)(dt / 600));
        if (visible && LevelPx(i) != s.drawnLevelPx) RedrawChannel(i);
    }

    if (!OrderFrozen() && SortLiveFirst()) DrawAll();
    if (g_needFit) FitWindow();
    FlyTick(dt);
}

static void StartTimer() { SetTimer(g_wnd, TIMER_TICK, IsIconic(g_wnd) ? 250 : 15, nullptr); }

// ---------------------------------------------------------------- device menu

struct MenuDevice { wstring id, name; bool active; };

static ComPtr<IPolicyConfig> Policy() {
    ComPtr<IPolicyConfig> p;
    CoCreateInstance(CLSID_PolicyConfigClient, nullptr, CLSCTX_ALL, __uuidof(IPolicyConfig), (void**)p.GetAddressOf());
    return p;
}
static void Complain(const wchar_t* what) { MessageBoxW(g_wnd, what, kTitle, MB_ICONWARNING); }

static bool TurnOn(const MenuDevice& d) {
    auto policy = Policy();
    if (policy && SUCCEEDED(policy->SetEndpointVisibility(d.id.c_str(), TRUE))) return true;
    Complain(L"Windows wouldn't turn that device on.");
    return false;
}
static void SetDefaultDevice(const MenuDevice& d) {
    if (!d.active) {   // picking a device that's off turns it on first; that takes Windows a moment
        if (!TurnOn(d)) return;
        for (int i = 0; i < 20; i++) {
            ComPtr<IMMDevice> dev;
            DWORD state = 0;
            if (SUCCEEDED(g_enum->GetDevice(d.id.c_str(), &dev)) && SUCCEEDED(dev->GetState(&state)) && state == DEVICE_STATE_ACTIVE) break;
            Sleep(50);
        }
    }
    auto policy = Policy();
    bool ok = policy != nullptr;
    for (ERole r : { eConsole, eMultimedia, eCommunications })
        if (ok) ok = SUCCEEDED(policy->SetDefaultEndpoint(d.id.c_str(), r));
    if (!ok) Complain(L"Windows wouldn't switch to that device.");
}
// The device panel: outputs on the left, inputs on the right, in the style of the classic
// Sound window. Click a row and it's the default.

struct FlyDevice : MenuDevice {
    wstring maker;
    HICON icon = nullptr;
    bool input = false, isDefault = false, isCalls = false;
    ComPtr<IAudioMeterInformation> meter;
    float level = 0;
    int drawn = 0;
    RECT row = {};
};
static const int kFlyPad = 8, kFlyCol = 316, kFlyHead = 34, kFlyRow = 68, kFlyRowMin = 44, kFlyMeterH = 40;

static HWND g_fly;
static vector<FlyDevice> g_flyDevs;
static int g_flyHot = -1;
static double g_flyClosed = -1e12;

// The drawing helpers paint on the main window's buffer; this points them at the panel's.
static struct { HDC mem; HBITMAP bmp; uint32_t* px; int w, h; } g_flyCanvas;
struct OnFlyCanvas {
    int scroll = g_scroll;
    OnFlyCanvas() { Swap(); }
    ~OnFlyCanvas() { Swap(); g_scroll = scroll; }
    static void Swap() {
        std::swap(g_mem, g_flyCanvas.mem); std::swap(g_memBmp, g_flyCanvas.bmp); std::swap(g_px, g_flyCanvas.px);
        std::swap(g_w, g_flyCanvas.w); std::swap(g_h, g_flyCanvas.h);
    }
};

static RECT FlyMeter(const RECT& r) {
    int cy = (r.top + r.bottom) / 2;
    return { r.right - S(20), cy - S(kFlyMeterH) / 2, r.right - S(14), cy + S(kFlyMeterH) / 2 };
}
static void RoundRect(const RECT& r, int rad, COLORREF c) {
    Round((float)r.left, (float)r.top, (float)(r.right - r.left), (float)(r.bottom - r.top), (float)S(rad), c, 0);
}
static void FlyDrawMeter(FlyDevice& d, COLORREF back) {
    RECT m = FlyMeter(d.row);
    Fill(m, back);
    if (!d.active) return;
    RoundRect(m, 3, T().groove);
    d.drawn = (int)(d.level * S(kFlyMeterH));
    if (d.drawn > 0) { m.top = m.bottom - std::max(d.drawn, S(6)); RoundRect(m, 3, T().level); }
}
static COLORREF FlyRowColor(int i) { return i == g_flyHot ? T().hover : T().panel; }

static void FlyDrawRow(int i) {
    FlyDevice& d = g_flyDevs[i];
    const RECT& r = d.row;
    COLORREF back = FlyRowColor(i);
    if (i == g_flyHot) RoundRect(r, 6, back);
    int cy = (r.top + r.bottom) / 2, size = S(40);
    RECT ico = { r.left + S(10), cy - size / 2, r.left + S(10) + size, cy - size / 2 + size };
    if (d.icon) DrawIconEx(g_mem, ico.left, ico.top, d.icon, size, size, 0, nullptr, DI_NORMAL);
    if (!d.active) {   // greyed out, like Windows does it
        GdiFlush();
        for (int y = std::max<int>(0, ico.top); y < std::min<int>(g_h, ico.bottom); y++)
            for (int x = ico.left; x < ico.right; x++) {
                uint32_t& p = g_px[(size_t)y * g_w + x];
                int grey = (((p >> 16) & 255) * 3 + ((p >> 8) & 255) * 6 + (p & 255)) / 10;
                grey = (grey + GetRValue(back)) / 2;
                p = (grey << 16) | (grey << 8) | grey;
            }
    }
    if (d.isDefault || d.isCalls) {
        RECT b = { ico.right - S(14), ico.bottom - S(15), ico.right + S(4), ico.bottom + S(3) };
        RoundRect(b, 9, d.isDefault ? RGB(16, 137, 62) : RGB(0, 103, 192));
        Text(g_fontTiny, d.isDefault ? L"\uE73E" : L"\uE717", b, RGB(255, 255, 255), DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOCLIP);
    }
    const wchar_t* status = !d.active ? L"Off (click to turn on and use)" : d.isDefault && d.isCalls ? L"Default device"
        : d.isDefault ? L"Default device (not for calls)" : d.isCalls ? L"Default for calls" : L"Ready";
    bool tall = r.bottom - r.top >= S(58);
    int lineH = S(17), y = cy - lineH * (tall ? 3 : 2) / 2;
    auto line = [&](HFONT f, const wchar_t* s, COLORREF c) {
        RECT t = { ico.right + S(14), y, r.right - S(30), y + lineH };
        Text(f, s, t, c, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
        y += lineH;
    };
    line(g_fontNum, d.name.c_str(), d.active ? T().text : T().dim);
    if (tall) line(g_fontName, d.maker.c_str(), T().dim);
    line(g_fontName, status, d.isDefault ? T().text : T().dim);
    FlyDrawMeter(d, back);
}

static void FlyDraw() {
    if (!g_fly) return;
    OnFlyCanvas use;
    if (!g_px) return;
    Fill({ 0, 0, g_w, g_h }, T().bg);
    for (int col = 0; col < 2; col++) {
        int x = S(kFlyPad) + col * S(kFlyCol + kFlyPad);
        RECT card = { x, S(kFlyPad), x + S(kFlyCol), g_h - S(kFlyPad) };
        RoundRect(card, 8, T().panel);
        RECT head = { x + S(14), card.top + S(4), card.right, card.top + S(kFlyHead) };
        Text(g_fontNum, col ? L"Input" : L"Output", head, T().text, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        if (std::none_of(g_flyDevs.begin(), g_flyDevs.end(), [&](const FlyDevice& d) { return d.input == (col == 1); })) {
            head.top = head.bottom; head.bottom += S(40);
            Text(g_fontName, L"None connected", head, T().dim, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        }
    }
    for (int i = 0; i < (int)g_flyDevs.size(); i++) FlyDrawRow(i);
    InvalidateRect(g_fly, nullptr, FALSE);
}

static HICON DeviceIcon(IMMDevice* d) {   // e.g. "%windir%\system32\mmres.dll,-3010"
    wstring where = DeviceText(d, PKEY_DeviceClass_IconPath);
    size_t comma = where.rfind(L',');
    if (comma == wstring::npos) return nullptr;
    wchar_t path[MAX_PATH];
    ExpandEnvironmentStringsW(where.substr(0, comma).c_str(), path, MAX_PATH);
    HICON icon = nullptr;
    SHDefExtractIconW(path, _wtoi(where.c_str() + comma + 1), 0, &icon, nullptr, S(40));
    return icon;
}
static void FlyFree() {
    for (FlyDevice& d : g_flyDevs) if (d.icon) DestroyIcon(d.icon);
    g_flyDevs.clear();
}
static void FlyLoad() {
    FlyFree();
    for (EDataFlow flow : { eRender, eCapture }) {
        wstring def[2];
        ERole roles[2] = { eMultimedia, eCommunications };
        for (int i = 0; i < 2; i++) {
            ComPtr<IMMDevice> d;
            g_enum->GetDefaultAudioEndpoint(flow, roles[i], &d);
            def[i] = DeviceId(d.Get());
        }
        for (DWORD state : { DEVICE_STATE_ACTIVE, DEVICE_STATE_DISABLED }) {   // the ones that are off go last
            ComPtr<IMMDeviceCollection> all;
            UINT n = 0;
            if (SUCCEEDED(g_enum->EnumAudioEndpoints(flow, state, &all))) all->GetCount(&n);
            for (UINT i = 0; i < n; i++) {
                ComPtr<IMMDevice> d;
                if (FAILED(all->Item(i, &d))) continue;
                FlyDevice f;
                f.id = DeviceId(d.Get());
                f.name = DeviceText(d.Get(), PKEY_Device_DeviceDesc);
                f.maker = DeviceText(d.Get(), PKEY_DeviceInterface_FriendlyName);
                f.icon = DeviceIcon(d.Get());
                f.active = state == DEVICE_STATE_ACTIVE;
                f.input = flow == eCapture;
                f.isDefault = f.id == def[0];
                f.isCalls = f.id == def[1];
                if (f.active) d->Activate(__uuidof(IAudioMeterInformation), CLSCTX_ALL, nullptr, (void**)f.meter.GetAddressOf());
                g_flyDevs.push_back(std::move(f));
            }
        }
    }
    if (g_flyHot >= (int)g_flyDevs.size()) g_flyHot = -1;
}
// Sizes the panel to its devices and opens it just under the master's icon.
static void FlyPlace() {
    int outs = (int)std::count_if(g_flyDevs.begin(), g_flyDevs.end(), [](const FlyDevice& d) { return !d.input; });
    int most = std::max({ outs, (int)g_flyDevs.size() - outs, 1 });
    MONITORINFO mi = { sizeof mi };
    GetMonitorInfoW(MonitorFromWindow(g_wnd, MONITOR_DEFAULTTONEAREST), &mi);
    int chrome = S(kFlyPad + kFlyHead + 6 + kFlyPad);
    int rowH = std::max(S(kFlyRowMin), std::min<int>(S(kFlyRow), (mi.rcWork.bottom - mi.rcWork.top - chrome - S(16)) / most));
    int w = S(kFlyPad * 3 + kFlyCol * 2), h = chrome + most * rowH;
    int at[2] = { 0, 0 };
    for (FlyDevice& d : g_flyDevs) {
        int x = S(kFlyPad) + d.input * S(kFlyCol + kFlyPad), y = S(kFlyPad + kFlyHead) + at[d.input]++ * rowH;
        d.row = { x + S(4), y, x + S(kFlyCol - 4), y + rowH };
    }
    { OnFlyCanvas use; ResizeBuffer(w, h); }
    POINT p = { S(kPad), S(kChanY - 10) };
    ClientToScreen(g_wnd, &p);
    int x = std::max<int>(mi.rcWork.left + S(8), std::min<int>(p.x, mi.rcWork.right - w - S(8)));
    int y = std::max<int>(mi.rcWork.top + S(8), std::min<int>(p.y, mi.rcWork.bottom - h - S(8)));
    SetWindowPos(g_fly, nullptr, x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
}
static void FlyReload() {
    if (!g_fly) return;
    FlyLoad();
    FlyPlace();
    FlyDraw();
}
static void FlyTick(double dt) {
    if (!g_fly) return;
    OnFlyCanvas use;
    for (int i = 0; i < (int)g_flyDevs.size(); i++) {
        FlyDevice& d = g_flyDevs[i];
        float p = 0;
        if (d.meter) d.meter->GetPeakValue(&p);
        d.level = std::max(std::min(p, 1.0f), d.level - (float)(dt / 600));
        if ((int)(d.level * S(kFlyMeterH)) == d.drawn) continue;
        FlyDrawMeter(d, FlyRowColor(i));
        RECT m = FlyMeter(d.row);
        InvalidateRect(g_fly, &m, FALSE);
    }
}

static void FlyClick(int i) {
    if (i < 0 || i >= (int)g_flyDevs.size()) return;
    MenuDevice d = g_flyDevs[i];
    SetDefaultDevice(d);
    FlyReload();   // stays open so you can see it move, and pick a mic too
}
static int FlyHit(POINT p) {
    for (int i = 0; i < (int)g_flyDevs.size(); i++) if (PtInRect(&g_flyDevs[i].row, p)) return i;
    return -1;
}
static void FlyKey(WPARAM k) {
    int n = (int)g_flyDevs.size();
    if (k == VK_ESCAPE) { DestroyWindow(g_fly); return; }
    if (!n) return;
    if (k == VK_RETURN || k == VK_SPACE) { FlyClick(g_flyHot); return; }
    if (k == VK_DOWN || k == VK_RIGHT) g_flyHot = (g_flyHot + 1) % n;
    else if (k == VK_UP || k == VK_LEFT) g_flyHot = (std::max(g_flyHot, 0) + n - 1) % n;
    else return;
    FlyDraw();
}
static LRESULT CALLBACK FlyProc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    POINT p = { GET_X_LPARAM(lp), GET_Y_LPARAM(lp) };
    switch (msg) {
    case WM_ERASEBKGND:
        return 1;
    case WM_PAINT: {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(h, &ps);
        RECT r = ps.rcPaint;
        BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, g_flyCanvas.mem, r.left, r.top, SRCCOPY);
        EndPaint(h, &ps);
        return 0;
    }
    case WM_ACTIVATE:
        if (LOWORD(wp) == WA_INACTIVE) PostMessageW(h, WM_CLOSE, 0, 0);
        return 0;
    case WM_MOUSEMOVE: {
        int i = FlyHit(p);
        if (i != g_flyHot) { g_flyHot = i; FlyDraw(); }
        TRACKMOUSEEVENT t = { sizeof t, TME_LEAVE, h, 0 };
        TrackMouseEvent(&t);
        return 0;
    }
    case WM_MOUSELEAVE:
        g_flyHot = -1;
        FlyDraw();
        return 0;
    case WM_LBUTTONUP:
        FlyClick(FlyHit(p));
        return 0;
    case WM_KEYDOWN:
        FlyKey(wp);
        return 0;
    case WM_DESTROY:
        g_fly = nullptr;
        g_menuOpen = false;
        g_flyClosed = Now();
        FlyFree();
        Redraw(0);
        return 0;
    }
    return DefWindowProcW(h, msg, wp, lp);
}
static void DeviceMenu() {
    if (g_fly || Now() - g_flyClosed < 200) return;   // the click that closed it shouldn't reopen it
    static bool registered = [] {
        WNDCLASSEXW wc = { sizeof wc };
        wc.style = CS_DROPSHADOW;
        wc.lpfnWndProc = FlyProc;
        wc.hInstance = GetModuleHandleW(nullptr);
        wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
        wc.lpszClassName = L"BetterVolumeDevices";
        return RegisterClassExW(&wc) != 0;
    }();
    if (!registered) return;
    g_fly = CreateWindowExW(WS_EX_TOOLWINDOW, L"BetterVolumeDevices", L"Sound devices", WS_POPUP, 0, 0, 10, 10, g_wnd, nullptr, GetModuleHandleW(nullptr), nullptr);
    if (!g_fly) return;
    int corners = 2;
    DwmSetWindowAttribute(g_fly, 33 /*DWMWA_WINDOW_CORNER_PREFERENCE*/, &corners, sizeof corners);
    g_menuOpen = true;
    g_flyHot = -1;
    FlyReload();
    ShowWindow(g_fly, SW_SHOW);
    Redraw(0);
}

// ---------------------------------------------------------------- settings

static DWORD ReadSetting(const wchar_t* name, DWORD fallback) {
    DWORD v = 0, size = sizeof v;
    return RegGetValueW(HKEY_CURRENT_USER, kRegKey, name, RRF_RT_REG_DWORD, nullptr, &v, &size) == ERROR_SUCCESS ? v : fallback;
}
static void WriteSetting(const wchar_t* name, DWORD v) {
    RegSetKeyValueW(HKEY_CURRENT_USER, kRegKey, name, REG_DWORD, &v, sizeof v);
}
static void SaveSettings() {
    RECT r;
    GetWindowRect(g_wnd, &r);
    if (!IsIconic(g_wnd)) {
        WriteSetting(L"X", (DWORD)(g_dockRight ? r.right : r.left));
        WriteSetting(L"Y", (DWORD)r.top);
        WriteSetting(L"DockRight", g_dockRight);
    }
    WriteSetting(L"Rows", g_wantRows);
    WriteSetting(L"MinWidth", g_minW);
    WriteSetting(L"MaxWidth", g_maxW);
    WriteSetting(L"Scale", (DWORD)(g_zoom * 1000 + 0.5));
}

// ---------------------------------------------------------------- window

static void SetHover(int uid, int part) {
    if (uid == g_hoverUid && part == g_hoverPart) return;
    int old = IndexOf(g_hoverUid);
    g_hoverUid = uid;
    g_hoverPart = part;
    Redraw(old);
    Redraw(IndexOf(uid));
}
static void DragTo(int y) {
    int i = IndexOf(g_dragUid);
    if (i >= 0) SetVolume(i, 1.0f - (float)(y - g_dragOffset - ChanTop(i)) / ChanLen(i));
}
static void ScrollBy(int px) {
    int s = std::max(0, std::min(MaxScroll(), g_scroll + px));
    if (s != g_scroll) { g_scroll = s; DrawAll(); }
}
static void BarTo(int x) {
    RECT t = BarTrack(), b = BarThumb();
    int travel = (t.right - t.left) - (b.right - b.left);
    if (travel > 0) ScrollBy(MulDiv(x - g_barGrab - t.left, MaxScroll(), travel) - g_scroll);
}
static void OnKey(WPARAM k) {
    int i = std::max(0, IndexOf(g_keyUid)), last = (int)g_strips.size() - 1;
    switch (k) {
    case VK_ESCAPE: DestroyWindow(g_wnd); return;
    case VK_LEFT: if (g_showKeys) i = std::max(0, i - 1); break;
    case VK_RIGHT: if (g_showKeys) i = std::min(last, i + 1); break;
    case VK_HOME: i = 0; break;
    case VK_END: i = last; break;
    case VK_UP: SetVolume(i, g_strips[i].vol + 0.02f); break;
    case VK_DOWN: SetVolume(i, g_strips[i].vol - 0.02f); break;
    case 'M': case VK_SPACE: ToggleMute(i); break;
    case VK_RETURN: case VK_APPS: DeviceMenu(); return;
    default: return;
    }
    g_keyUid = g_strips[i].uid;
    g_showKeys = true;
    if (i) {
        RECT r = StripRect(i);
        if (r.right > g_w) g_scroll += r.right - g_w;
        if (r.left < StripsLeft()) g_scroll -= StripsLeft() - r.left;
        g_scroll = std::max(0, std::min(MaxScroll(), g_scroll));
    }
    DrawAll();
}

static LRESULT CALLBACK WndProc(HWND h, UINT msg, WPARAM wp, LPARAM lp) {
    switch (msg) {
    case WM_TIMER:
        Tick();
        return 0;
    case WM_ERASEBKGND:
        return 1;
    case WM_PAINT: {
        PAINTSTRUCT ps;
        HDC dc = BeginPaint(h, &ps);
        RECT r = ps.rcPaint;
        BitBlt(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, g_mem, r.left, r.top, SRCCOPY);
        EndPaint(h, &ps);
        return 0;
    }
    case WM_SIZE:
        if (wp != SIZE_MINIMIZED) { ResizeBuffer(LOWORD(lp), HIWORD(lp)); DrawAll(); }
        if (IsWindowVisible(h)) StartTimer();
        return 0;
    case WM_ACTIVATE:
        // Alt-tabbing here: settle the order now, and it stays put until you leave.
        if (LOWORD(wp) == WA_ACTIVE && g_strips.size() > 1 && !LayoutFrozen()) {
            double now = Now();
            for (Strip& s : g_strips) s.live = now - s.lastHeard < kGapMs && s.heardFor >= kBumpAfterMs / 2;
            if (SortLiveFirst()) DrawAll();
        }
        return 0;
    case WM_ENTERSIZEMOVE:
        StartSizing();
        return 0;
    case WM_SIZING:
        Sizing(wp, *(RECT*)lp);
        return TRUE;
    case WM_GETMINMAXINFO:
        ((MINMAXINFO*)lp)->ptMinTrackSize = { 80, 80 };   // Sizing() has the real limits
        return 0;
    case WM_NCLBUTTONDBLCLK:
        if (ResetEdge(wp)) return 0;
        break;
    case WM_EXITSIZEMOVE: {
        MONITORINFO mi = { sizeof mi };
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mi);
        RECT r;
        GetWindowRect(h, &r);
        g_dockRight = mi.rcWork.right - r.right < S(40);   // parked at the right edge: grow leftwards
        EndSizing();
        return 0;
    }
    case WM_MOUSEMOVE: {
        POINT p = { GET_X_LPARAM(lp), GET_Y_LPARAM(lp) };
        // Paint right away: a fast mouse would otherwise keep putting it off, which looks jumpy.
        if (g_dragUid >= 0) { DragTo(p.y); UpdateWindow(h); return 0; }
        if (g_barDrag) { BarTo(p.x); UpdateWindow(h); return 0; }
        Part part;
        int i = HitTest(p, part);
        SetHover(i < 0 ? -1 : g_strips[i].uid, part);
        TRACKMOUSEEVENT t = { sizeof t, TME_LEAVE, h, 0 };
        TrackMouseEvent(&t);
        return 0;
    }
    case WM_MOUSELEAVE:
        SetHover(-1, 0);
        return 0;
    case WM_LBUTTONDOWN:
    case WM_LBUTTONDBLCLK: {
        POINT p = { GET_X_LPARAM(lp), GET_Y_LPARAM(lp) };
        if (HasBar() && p.y >= BodyH()) {   // moves with the mouse from wherever it was, never jumps to it
            g_barGrab = p.x - BarThumb().left;
            g_barDrag = true;
            SetCapture(h);
            return 0;
        }
        Part part;
        int i = HitTest(p, part);
        if (i < 0) return 0;
        if (g_showKeys) { g_showKeys = false; DrawAll(); }
        g_keyUid = g_strips[i].uid;
        if (part == PartHead && i == 0) DeviceMenu();
        else if (part == PartMute) ToggleMute(i);
        else if (part == PartChannel && !g_strips[i].dead) {
            int thumb = ChanTop(i) + (int)((1 - g_strips[i].vol) * ChanLen(i));
            g_dragOffset = std::abs(p.y - thumb) <= S(kThumbH) ? p.y - thumb : 0;   // grabbing the thumb doesn't nudge it
            g_dragUid = g_strips[i].uid;
            SetCapture(h);
            if (!g_dragOffset) DragTo(p.y);
        }
        return 0;
    }
    case WM_LBUTTONUP:
        if (g_dragUid >= 0 || g_barDrag) ReleaseCapture();
        return 0;
    case WM_CAPTURECHANGED:
        g_dragUid = -1;
        g_barDrag = false;
        return 0;
    case WM_CONTEXTMENU:
        DeviceMenu();
        return 0;
    case WM_MOUSEWHEEL: {
        float notches = GET_WHEEL_DELTA_WPARAM(wp) / (float)WHEEL_DELTA;
        if (GET_KEYSTATE_WPARAM(wp) & MK_SHIFT) { ScrollBy((int)(-notches * S(g_stripW))); return 0; }
        POINT p = { GET_X_LPARAM(lp), GET_Y_LPARAM(lp) };
        ScreenToClient(h, &p);
        Part part;
        int i = HitTest(p, part);
        if (i >= 0) SetVolume(i, g_strips[i].vol + notches * 0.02f);
        else ScrollBy((int)(-notches * S(g_stripW)));   // over the scroll bar
        return 0;
    }
    case WM_MOUSEHWHEEL:
        ScrollBy(GET_WHEEL_DELTA_WPARAM(wp) * S(g_stripW) / WHEEL_DELTA);
        return 0;
    case WM_KEYDOWN:
        OnKey(wp);
        return 0;
    case WM_APP_LOOK: {
        LookResult* r = (LookResult*)lp;
        int i = IndexOf(r->uid);
        if (i >= 0 && r->size == S(kIcon)) {
            Strip& s = g_strips[i];
            if (!r->name.empty()) s.name = r->name;
            if (s.icon) DeleteObject(s.icon);
            s.icon = r->icon;
            Redraw(i);
        } else if (r->icon) DeleteObject(r->icon);
        delete r;
        return 0;
    }
    case WM_DPICHANGED: {
        g_dpi = HIWORD(wp);
        SetUnit();
        MakeFonts();
        RECT* r = (RECT*)lp;
        SetWindowPos(h, nullptr, r->left, r->top, r->right - r->left, r->bottom - r->top, SWP_NOZORDER | SWP_NOACTIVATE);
        for (Strip& s : g_strips) RequestLook(s);
        g_needFit = true;
        DrawAll();
        return 0;
    }
    case WM_DISPLAYCHANGE:
        g_needFit = true;
        return 0;
    case WM_SETTINGCHANGE:
        if (lp && wcscmp((const wchar_t*)lp, L"ImmersiveColorSet") == 0) { ReadTheme(); DrawAll(); FlyDraw(); }
        return 0;
    case WM_DESTROY:
        SaveSettings();
        PostQuitMessage(0);
        return 0;
    }
    return DefWindowProcW(h, msg, wp, lp);
}

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE, PWSTR, int) {
    // Opening it again just brings up the one that's already running.
    CreateMutexW(nullptr, FALSE, L"Local\\BetterVolume");
    if (GetLastError() == ERROR_ALREADY_EXISTS) {
        if (HWND w = FindWindowW(kClass, nullptr)) {
            if (IsIconic(w)) ShowWindow(w, SW_RESTORE);
            SetForegroundWindow(w);
            return 0;
        }
    }
    if (FAILED(CoInitializeEx(nullptr, COINIT_MULTITHREADED))) return 1;
    if (FAILED(CoCreateInstance(__uuidof(MMDeviceEnumerator), nullptr, CLSCTX_ALL, IID_PPV_ARGS(&g_enum)))) {
        MessageBoxW(nullptr, L"Windows audio isn't available.", kTitle, MB_ICONERROR);
        return 1;
    }
    ReadTheme();
    // Dark popup menus: undocumented uxtheme export (SetPreferredAppMode), harmless if missing.
    if (HMODULE ux = LoadLibraryExW(L"uxtheme.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32))
        if (auto fn = (int(WINAPI*)(int))GetProcAddress(ux, MAKEINTRESOURCEA(135))) fn(1 /*follow the system*/);

    WNDCLASSEXW wc = { sizeof wc };
    wc.lpfnWndProc = WndProc;
    wc.hInstance = inst;
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    wc.hIcon = LoadIconW(inst, MAKEINTRESOURCEW(1));
    wc.lpszClassName = kClass;
    RegisterClassExW(&wc);

    Strip master;
    master.master = true;
    master.uid = g_nextUid++;
    g_strips.push_back(master);
    g_keyUid = master.uid;

    g_dockRight = ReadSetting(L"DockRight", 1) != 0;
    g_wantRows = std::max(1, std::min(20, (int)ReadSetting(L"Rows", 1)));
    g_minW = std::max(0, std::min(20000, (int)ReadSetting(L"MinWidth", kMinW)));
    g_maxW = std::max(0, std::min(20000, (int)ReadSetting(L"MaxWidth", 0)));
    g_zoom = std::max(kZoomMin, std::min(kZoomMax, ReadSetting(L"Scale", 1000) / 1000.0));
    RECT work;
    SystemParametersInfoW(SPI_GETWORKAREA, 0, &work, 0);
    int x = (int)ReadSetting(L"X", (DWORD)(work.right - 12)), y = (int)ReadSetting(L"Y", (DWORD)work.bottom);
    if (g_dockRight) x -= 300;
    g_wnd = CreateWindowExW(0, kClass, kTitle, WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_THICKFRAME,
                            x, y, 300, 300, nullptr, nullptr, inst, nullptr);
    if (!g_wnd) return 1;
    g_dpi = GetDpiForWindow(g_wnd);
    SetUnit();
    ReadTheme();
    MakeFonts();

    std::thread(LookThread).detach();
    g_deviceEvents = Microsoft::WRL::Make<DeviceEvents>();
    g_sessionEvents = Microsoft::WRL::Make<SessionEvents>();
    LoadDevices();
    g_enum->RegisterEndpointNotificationCallback(g_deviceEvents.Get());
    SortAtOpen();
    FitWindow(true);

    ShowWindow(g_wnd, SW_SHOWNORMAL);
    UpdateWindow(g_wnd);
    g_lastTick = Now();
    StartTimer();

    MSG m;
    while (GetMessageW(&m, nullptr, 0, 0) > 0) DispatchMessageW(&m);
    g_enum->UnregisterEndpointNotificationCallback(g_deviceEvents.Get());
    for (Device& d : g_devices) d.manager->UnregisterSessionNotification(g_sessionEvents.Get());
    ExitProcess(0);
}
