// BetterPaint: Paint with an endless dark canvas and only the tools worth having.
// One file, plain Win32 + GDI+ for the toolbar + our own pixels. Build with build.ps1.

#define UNICODE
#define _UNICODE
#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <windowsx.h>
#include <algorithm>
namespace Gdiplus { using std::max; using std::min; }
#undef min
#undef max
#include <commctrl.h>
#include <commdlg.h>
#include <dwmapi.h>
#include <ole2.h>
#include <gdiplus.h>
#include <ppl.h>
#include <shellapi.h>
#include <shlobj.h>
#include <shobjidl.h>
#include <wincodec.h>
#include <wrl/client.h>
#include <cmath>
#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <unordered_map>
#include <vector>

using Microsoft::WRL::ComPtr;
using std::string;
using std::vector;
using std::wstring;
typedef uint32_t u32;

static const wchar_t* kClass = L"BetterPaintWindow";
static const wchar_t* kTitle = L"Better Paint";
static const wchar_t* kBoxClass = L"BetterPaintRecent";
static const u32 kPaper = 0xFF333333;

enum { TIMER_SAVE = 1, TIMER_TOAST, TIMER_SESSION };

// tests/test.py sends the C_ ones as WM_COMMAND, so keep the numbers.
enum Id {
    NONE = 0,
    T_SELECT = 100, T_PENCIL, T_FILL, T_TEXT, T_ERASER, T_PICK, T_BRUSH, T_SHAPE,
    C_CROP = 120, C_ROTATE, C_ROTATELEFT, C_ROTATE180, C_FLIPH, C_FLIPV, C_UNDO, C_REDO, C_NEW, C_OPEN, C_SAVE,
    C_COPY, C_CUT, C_PASTE, C_DELETE, C_SELALL, C_ESC, C_ZOOMIN, C_ZOOMOUT, C_ZOOM100, C_FIT,
    C_SAVENOW, C_CLOSETAB, C_NEXTTAB, C_PREVTAB,
    B_ROTATEMENU = 160, B_FLIPMENU, B_COLOR1, B_COLOR2, B_WHEEL, B_ZOOMMENU, B_ZOOMBAR, B_SIZEBAR, B_NEWTAB, B_RIBBON,
    SHAPE0 = 200, PALETTE0 = 300, SETSIZE0 = 1000 /* + size, for tests */,
    TAB0 = 2000, TABX0 = 6000, TABEND = 10000,
};
enum Shape {
    S_LINE, S_CURVE, S_OVAL, S_RECT, S_ROUND, S_POLYGON, S_TRIANGLE, S_RTRIANGLE, S_DIAMOND, S_PENTAGON, S_HEXAGON,
    S_RIGHT, S_LEFT, S_UP, S_DOWN, S_STAR4, S_STAR5, S_STAR6, S_SAYROUND, S_SAYOVAL, S_SAYCLOUD, S_HEART, S_BOLT, SHAPES
};

// ---------------------------------------------------------------- the canvas

// The drawing is a set of 256-pixel tiles that exist only where something was drawn, so it can
// go on in every direction. Pixels are premultiplied BGRA; empty is fully transparent and the
// paper colour is only added on screen. After the pixels come 8 half-size copies for zooming out.
static const int TS = 256;
struct Tile {
    u32 px[TS * TS + 21845 + 3] = {};
    bool mipsOld = true, boundsOld = true;
    RECT bounds{};                       // of the drawn pixels, inside the tile
};
typedef int64_t Key;
static Key keyOf(int tx, int ty) { return ((Key)tx << 32) | (uint32_t)ty; }
static int keyX(Key k) { return (int)(k >> 32); }
static int keyY(Key k) { return (int)(uint32_t)k; }
typedef std::unordered_map<Key, std::unique_ptr<Tile>> Tiles;
static Tiles g_tiles;

// One undo step: what the touched tiles looked like on the other side of it. There's no limit on
// how many are kept, so they're stored packed: (repeat, pixel) pairs, or plain pixels if that's smaller.
typedef vector<u32> Packed;              // empty: there was no tile
typedef vector<std::pair<Key, Packed>> Step;
static vector<Step> g_undo, g_redo;
static bool g_opOpen = false;
static Tiles g_op;                       // while a change is being made: the touched tiles as they were
static std::unordered_map<Key, vector<uint8_t>> g_mask;   // how much the current stroke covers each pixel

static HWND g_wnd;
static int g_dpi = 96;
static double g_zoom = 1, g_ox = 0, g_oy = 0;     // canvas position of the top left corner of the view
static RECT g_view;                      // where the canvas is in the window
static bool g_unsaved = false;
static bool g_veiled = true;             // blurred until the canvas is clicked; only ever set at launch
static wstring g_home, g_toast;
static wstring g_folder, g_folderHome;   // where new drawings go, and where they go by default

// A tab. The one on screen has its contents in g_tiles, g_undo and so on; the others keep theirs here.
struct Doc {
    wstring path;                        // empty until it's first saved
    wstring suggest;                     // what to call the file then, if not "Drawing 1"
    bool loaded = false;
    Tiles tiles;
    vector<Step> undo, redo;
    bool unsaved = false;
    double zoom = 1, ox = 0, oy = 0;
    uint64_t id = 0;                     // names its history file
    vector<uint64_t> ends;               // where each undo step that's already on disk ends in that file
};
static vector<std::unique_ptr<Doc>> g_docs;
static int g_active = 0;
static Doc* cur() { return g_active >= 0 && g_active < (int)g_docs.size() ? g_docs[g_active].get() : nullptr; }

static int S(int v) { return MulDiv(v, g_dpi, 96); }
static u32 bgra(COLORREF c) { return 0xFF000000 | GetRValue(c) << 16 | GetGValue(c) << 8 | GetBValue(c); }

static Tile* tileAt(int tx, int ty) { auto it = g_tiles.find(keyOf(tx, ty)); return it == g_tiles.end() ? nullptr : it->second.get(); }

static void invalidateCanvas(const RECT* docRect = nullptr, int pad = 2) {
    RECT r = g_view;
    if (docRect) {
        auto cx = [&](double v) { return (LONG)std::clamp(v, -30000.0, 30000.0); };
        RECT d{ cx((docRect->left - g_ox) * g_zoom) + g_view.left - pad, cx((docRect->top - g_oy) * g_zoom) + g_view.top - pad,
                cx((docRect->right - g_ox) * g_zoom) + g_view.left + pad, cx((docRect->bottom - g_oy) * g_zoom) + g_view.top + pad };
        if (!IntersectRect(&r, &r, &d)) return;
    }
    InvalidateRect(g_wnd, &r, FALSE);
}
static void invalidateBars() {
    RECT rc;
    GetClientRect(g_wnd, &rc);
    RECT a{ 0, 0, rc.right, g_view.top }, b{ 0, g_view.bottom, rc.right, rc.bottom };
    InvalidateRect(g_wnd, &a, FALSE);
    InvalidateRect(g_wnd, &b, FALSE);
}
static void toast(const wstring& s) { g_toast = s; SetTimer(g_wnd, TIMER_TOAST, 6000, nullptr); invalidateBars(); }

// The tile to change, remembered for undo first.
static Tile* touch(int tx, int ty) {
    Key k = keyOf(tx, ty);
    auto& t = g_tiles[k];
    if (!g_op.count(k)) g_op[k] = t ? std::make_unique<Tile>(*t) : nullptr;
    if (!t) t = std::make_unique<Tile>();
    t->mipsOld = t->boundsOld = true;
    return t.get();
}

static const RECT& tileBounds(Tile& t) {
    if (!t.boundsOld) return t.bounds;
    t.boundsOld = false;
    RECT b{ TS, TS, 0, 0 };
    for (int y = 0; y < TS; y++) {
        const u32* p = t.px + y * TS;
        int a = 0, z = TS;
        while (a < TS && !p[a]) a++;
        if (a == TS) continue;
        while (!p[z - 1]) z--;
        b.left = std::min<LONG>(b.left, a); b.right = std::max<LONG>(b.right, z);
        b.top = std::min<LONG>(b.top, y); b.bottom = y + 1;
    }
    if (b.right <= b.left) b = {};
    return t.bounds = b;
}

static RECT contentBounds() {
    RECT all{};
    for (auto& kv : g_tiles) {
        RECT b = tileBounds(*kv.second);
        if (IsRectEmpty(&b)) continue;
        OffsetRect(&b, keyX(kv.first) * TS, keyY(kv.first) * TS);
        UnionRect(&all, &all, &b);
    }
    return all;
}

static void beginOp() { g_op.clear(); g_mask.clear(); g_opOpen = true; }

static Packed pack(const Tile* t) {
    Packed o;
    if (!t) return o;
    const u32* p = t->px;
    for (int i = 0; i < TS * TS;) {
        int j = i + 1;
        while (j < TS * TS && p[j] == p[i]) j++;
        o.push_back(j - i);
        o.push_back(p[i]);
        i = j;
        if (o.size() >= TS * TS) { o.assign(p, p + TS * TS); break; }
    }
    o.shrink_to_fit();
    return o;
}
static std::unique_ptr<Tile> unpack(const Packed& o) {
    if (o.empty()) return nullptr;
    auto t = std::make_unique<Tile>();
    if (o.size() == TS * TS) memcpy(t->px, o.data(), TS * TS * 4);
    else { u32* p = t->px; for (size_t i = 0; i < o.size(); i += 2) p = std::fill_n(p, o[i], o[i + 1]); }
    return t;
}

static void swapStep(Step& s) {
    vector<std::unique_ptr<Tile>> then(s.size());
    vector<const Tile*> now(s.size());
    for (size_t i = 0; i < s.size(); i++) now[i] = tileAt(keyX(s[i].first), keyY(s[i].first));
    concurrency::parallel_for(size_t(0), s.size(), [&](size_t i) { then[i] = unpack(s[i].second); s[i].second = pack(now[i]); });
    for (size_t i = 0; i < s.size(); i++) {
        if (then[i]) g_tiles[s[i].first] = std::move(then[i]);
        else g_tiles.erase(s[i].first);
    }
}
static ULONGLONG g_firstChange = 0, g_lastChange = 0, g_saveCost = 0;
static void changed() {
    g_lastChange = GetTickCount64();
    if (!g_unsaved || !g_firstChange) g_firstChange = g_lastChange;
    g_unsaved = true;
    SetTimer(g_wnd, TIMER_SAVE, 250, nullptr);
    invalidateBars();
}

static void endOp() {
    if (!g_opOpen) return;
    g_opOpen = false;
    g_mask.clear();
    for (auto& kv : g_op) {        // don't keep tiles that ended up blank
        auto it = g_tiles.find(kv.first);
        if (it != g_tiles.end() && IsRectEmpty(&tileBounds(*it->second))) g_tiles.erase(it);
    }
    if (g_op.empty()) return;
    vector<std::pair<Key, const Tile*>> was;
    for (auto& kv : g_op) was.push_back({ kv.first, kv.second.get() });
    Step step(was.size());
    concurrency::parallel_for(size_t(0), was.size(), [&](size_t i) { step[i] = { was[i].first, pack(was[i].second) }; });
    g_undo.push_back(std::move(step));
    g_op.clear();
    g_redo.clear();
    changed();
}
// Puts everything back to how it was when the change began, but keeps the change open. For previews.
static void rewindOp() {
    for (auto& kv : g_op) {
        if (kv.second) *g_tiles[kv.first] = *kv.second;
        else g_tiles.erase(kv.first);
    }
    g_op.clear();
    g_mask.clear();
}

static u32 over(u32 s, u32 d) {          // premultiplied s on top of d
    u32 a = 255 - (s >> 24);
    if (!a) return s;
    if (a == 255) return d;
    u32 rb = (d & 0xFF00FF) * a + 0x800080, ag = ((d >> 8) & 0xFF00FF) * a + 0x800080;
    rb = ((rb + ((rb >> 8) & 0xFF00FF)) >> 8) & 0xFF00FF;
    ag = (ag + ((ag >> 8) & 0xFF00FF)) & 0xFF00FF00;
    return s + (rb | ag);
}
static u32 mix(u32 a, u32 b, u32 t) {    // t 0..255, from a to b
    u32 i = 255 - t;
    u32 rb = (a & 0xFF00FF) * i + (b & 0xFF00FF) * t + 0x800080;
    u32 ag = ((a >> 8) & 0xFF00FF) * i + ((b >> 8) & 0xFF00FF) * t + 0x800080;
    rb = ((rb + ((rb >> 8) & 0xFF00FF)) >> 8) & 0xFF00FF;
    ag = (ag + ((ag >> 8) & 0xFF00FF)) & 0xFF00FF00;
    return rb | ag;
}

// Runs f(pixels, x, y, count) over every row of every tile in the rectangle.
template <class F> static void eachRow(const RECT& r, bool create, F f) {
    if (IsRectEmpty(&r)) return;
    for (int ty = r.top >> 8; ty <= (r.bottom - 1) >> 8; ty++)
        for (int tx = r.left >> 8; tx <= (r.right - 1) >> 8; tx++) {
            if (!create && !tileAt(tx, ty)) continue;
            Tile* t = touch(tx, ty);
            int x0 = std::max<int>(r.left, tx * TS), x1 = std::min<int>(r.right, (tx + 1) * TS);
            int y0 = std::max<int>(r.top, ty * TS), y1 = std::min<int>(r.bottom, (ty + 1) * TS);
            for (int y = y0; y < y1; y++) f(t->px + (y - ty * TS) * TS + (x0 - tx * TS), x0, y, x1 - x0);
        }
}

static u32 getPixel(int x, int y) { Tile* t = tileAt(x >> 8, y >> 8); return t ? t->px[(y & 255) * TS + (x & 255)] : 0; }

struct Pt { double x, y; };

// One round-ended piece of a stroke. Each pixel remembers the most the stroke has covered it and
// is always mixed from its original, so overlaps don't build up and edges stay smooth.
static void capsule(Pt a, Pt b, double radius, u32 color) {
    double len = std::hypot(b.x - a.x, b.y - a.y), step = std::max(64.0, radius * 2);
    if (len > step * 1.5) {              // a long diagonal in one box would mostly be empty pixels
        int n = (int)std::ceil(len / step);
        for (int i = 0; i < n; i++)
            capsule({ a.x + (b.x - a.x) * i / n, a.y + (b.y - a.y) * i / n }, { a.x + (b.x - a.x) * (i + 1) / n, a.y + (b.y - a.y) * (i + 1) / n }, radius, color);
        return;
    }
    double R = radius + 0.5;
    RECT box{ (LONG)std::floor(std::min(a.x, b.x) - R), (LONG)std::floor(std::min(a.y, b.y) - R),
              (LONG)std::ceil(std::max(a.x, b.x) + R) + 1, (LONG)std::ceil(std::max(a.y, b.y) + R) + 1 };
    double dx = b.x - a.x, dy = b.y - a.y, dd = dx * dx + dy * dy, in2 = std::max(0.0, radius - 0.5);
    in2 *= in2;
    for (int ty = box.top >> 8; ty <= (box.bottom - 1) >> 8; ty++)
        for (int tx = box.left >> 8; tx <= (box.right - 1) >> 8; tx++) {
            Tile* t = nullptr;
            const u32* was = nullptr;
            uint8_t* mask = nullptr;
            int x0 = std::max<int>(box.left, tx * TS), x1 = std::min<int>(box.right, (tx + 1) * TS);
            int y0 = std::max<int>(box.top, ty * TS), y1 = std::min<int>(box.bottom, (ty + 1) * TS);
            for (int y = y0; y < y1; y++) for (int x = x0; x < x1; x++) {
                double px = x + 0.5 - a.x, py = y + 0.5 - a.y;
                double k = dd > 0 ? std::clamp((px * dx + py * dy) / dd, 0.0, 1.0) : 0;
                double ex = px - k * dx, ey = py - k * dy, d2 = ex * ex + ey * ey;
                if (d2 >= R * R) continue;
                int c = d2 <= in2 ? 255 : (int)((R - std::sqrt(d2)) * std::min(1.0, radius * 2) * 255 + 0.5);
                c = std::clamp(c, 0, 255);
                if (!c) continue;
                if (!t) {
                    t = touch(tx, ty);
                    was = g_op[keyOf(tx, ty)] ? g_op[keyOf(tx, ty)]->px : nullptr;
                    auto& m = g_mask[keyOf(tx, ty)];
                    if (m.empty()) m.resize(TS * TS);
                    mask = m.data();
                }
                int i = (y & 255) * TS + (x & 255);
                if (c <= mask[i]) continue;
                mask[i] = (uint8_t)c;
                t->px[i] = mix(was ? was[i] : 0, color, c);     // the eraser's colour is 0: nothing
            }
        }
    invalidateCanvas(&box);
}

static void fillBlock(int l, int t, int r, int b, u32 color) {
    for (int ty = t >> 8; ty <= (b - 1) >> 8; ty++) for (int tx = l >> 8; tx <= (r - 1) >> 8; tx++) {
        u32* px = touch(tx, ty)->px;
        int x0 = std::max(l - tx * TS, 0), x1 = std::min(r - tx * TS, TS);
        for (int y = std::max(t - ty * TS, 0); y < std::min(b - ty * TS, TS); y++) std::fill(px + y * TS + x0, px + y * TS + x1, color);
    }
}
// A hard-edged square, size pixels wide, dragged along the line.
static void pixelLine(int x0, int y0, int x1, int y1, int size, u32 color) {
    x0 -= size / 2; x1 -= size / 2; y0 -= size / 2; y1 -= size / 2;
    RECT box{ std::min(x0, x1), std::min(y0, y1), std::max(x0, x1) + size, std::max(y0, y1) + size };
    int dx = abs(x1 - x0), dy = -abs(y1 - y0), sx = x0 < x1 ? 1 : -1, sy = y0 < y1 ? 1 : -1, e = dx + dy;
    fillBlock(x0, y0, x0 + size, y0 + size, color);
    while (x0 != x1 || y0 != y1) {       // each step only adds the edge the square moved onto
        int e2 = 2 * e;
        bool h = e2 >= dy, v = e2 <= dx;
        if (h) { e += dy; x0 += sx; }
        if (v) { e += dx; y0 += sy; }
        if (h) { int x = sx > 0 ? x0 + size - 1 : x0; fillBlock(x, y0, x + 1, y0 + size, color); }
        if (v) { int y = sy > 0 ? y0 + size - 1 : y0; fillBlock(x0, y, x0 + size, y + 1, color); }
    }
    invalidateCanvas(&box);
}

static RECT viewDoc() {                  // the part of the canvas that's on screen
    return { (LONG)std::floor(g_ox), (LONG)std::floor(g_oy),
             (LONG)std::ceil(g_ox + (g_view.right - g_view.left) / g_zoom), (LONG)std::ceil(g_oy + (g_view.bottom - g_view.top) / g_zoom) };
}

// Flood fill. A closed shape fills completely, on screen or not. Empty space that runs off into
// the endless canvas can't, so there only the visible part is filled.
static void floodFill(int sx, int sy, u32 color) {
    u32 seed = getPixel(sx, sy);
    bool empty = (seed >> 24) < 128;
    if (seed == color) return;
    RECT area = contentBounds();
    InflateRect(&area, 1, 1);
    bool open = empty && !PtInRect(&area, { sx, sy });
    struct Span { int y, a, b; };
    vector<Span> spans, todo;
    vector<uint64_t> seen;
    for (;; open = true) {
        if (open) area = viewDoc();
        int64_t w = area.right - area.left, h = area.bottom - area.top;
        if (w * h > (open ? 100'000'000ll : 1'000'000'000ll)) { toast(L"That area is too big to fill. Zoom in and try again."); return; }
        seen.assign(size_t((w * h + 63) / 64), 0);
        spans.clear();
        todo.clear();
        auto mark = [&](int x, int y) -> bool {      // true the first time
            int64_t i = (y - area.top) * w + (x - area.left);
            uint64_t b = 1ull << (i & 63);
            if (seen[size_t(i >> 6)] & b) return false;
            seen[size_t(i >> 6)] |= b;
            return true;
        };
        Tile* tile = nullptr; Key at = 0; bool have = false;
        auto fits = [&](int x, int y) {
            Key k = keyOf(x >> 8, y >> 8);
            if (!have || k != at) { tile = tileAt(x >> 8, y >> 8); at = k; have = true; }
            u32 p = tile ? tile->px[(y & 255) * TS + (x & 255)] : 0;
            if (empty) return (p >> 24) < 128;
            for (int s = 0; s < 32; s += 8) if (abs(int((p >> s) & 255) - int((seed >> s) & 255)) > 40) return false;
            return true;
        };
        bool escaped = false;
        todo.push_back({ sy, sx, sx + 1 });
        while (!todo.empty() && !escaped) {
            Span s = todo.back();
            todo.pop_back();
            for (int x = s.a; x < s.b; x++) {
                if (!fits(x, s.y) || !mark(x, s.y)) continue;
                int a = x, b = x + 1;
                while (a > area.left && fits(a - 1, s.y) && mark(a - 1, s.y)) a--;
                while (b < area.right && fits(b, s.y) && mark(b, s.y)) b++;
                spans.push_back({ s.y, a, b });
                if (empty && !open && (a == area.left || b == area.right || s.y == area.top || s.y == area.bottom - 1)) { escaped = true; break; }
                if (s.y > area.top) todo.push_back({ s.y - 1, a, b });
                if (s.y < area.bottom - 1) todo.push_back({ s.y + 1, a, b });
                x = b - 1;
            }
        }
        if (!escaped) break;
    }
    beginOp();
    for (auto& s : spans)
        eachRow({ s.a, s.y, s.b, s.y + 1 }, true, [&](u32* p, int, int, int n) { for (int i = 0; i < n; i++) p[i] = empty ? over(p[i], color) : color; });
    if (empty) {     // slide the colour under the smooth edges around it, so no dark rim is left
        auto under = [&](int x, int y) {
            u32 p = getPixel(x, y);
            if ((p >> 24) >= 128 && (p >> 24) < 255) touch(x >> 8, y >> 8)->px[(y & 255) * TS + (x & 255)] = over(p, color);
        };
        for (auto& s : spans) {
            under(s.a - 1, s.y); under(s.b, s.y);
            for (int x = s.a - 1; x <= s.b; x++) { under(x, s.y - 1); under(x, s.y + 1); }
        }
    }
    endOp();
    if (open) toast(L"That area is open, so only the part on screen was filled");
    invalidateCanvas();
}

// ---------------------------------------------------------------- state

static int g_tool = T_BRUSH, g_lastTool = T_BRUSH, g_shape = S_LINE;
static u32 g_color[2] = { 0xFFFFFFFF, 0xFF000000 };
static int g_slot = 0;                   // which of the two the palette changes
static int g_sizePencil = 1, g_sizeBrush = 5, g_sizeEraser = 24, g_sizeShape = 4, g_sizeText = 32;
static const COLORREF kPalette[20] = {
    RGB(0,0,0), RGB(127,127,127), RGB(136,0,21), RGB(237,28,36), RGB(255,127,39), RGB(255,242,0), RGB(34,177,76), RGB(0,162,232), RGB(63,72,204), RGB(163,73,164),
    RGB(255,255,255), RGB(195,195,195), RGB(185,122,87), RGB(255,174,201), RGB(255,201,14), RGB(239,228,176), RGB(181,230,29), RGB(153,217,234), RGB(112,146,190), RGB(200,191,231) };
static vector<COLORREF> g_custom;        // the third row

// Something lifted off the canvas: a moved selection, a pasted picture, or text being typed.
struct Float { bool on = false; int x = 0, y = 0, w = 0, h = 0; vector<u32> px; };
static Float g_float;
static RECT g_sel{};                     // empty: nothing selected
static bool g_texting = false;
static wstring g_text;
static u32 g_textColor;

enum Drag { D_NONE, D_DRAW, D_SHAPE, D_SELECT, D_MOVE, D_PAN, D_ZOOMBAR, D_SIZEBAR };
static Drag g_drag = D_NONE;
static int g_dragSlot = 0;
static POINT g_dragFrom{}, g_mouse{ -1, -1 };
static Pt g_p0{}, g_p1{};                // stroke smoothing: the last middle point and the last point
static double g_panX, g_panY;
static vector<Pt> g_poly;                // points placed so far, for the curve and the polygon
static bool g_polyOpen = false;
static int g_hover = 0, g_press = 0;
static bool g_space = false;
static bool g_ribbon = true;             // the tools are showing, not just a strip to bring them back
static int g_capHot = 0, g_capPress = 0;       // minimize, maximize, close

static int* toolSize() {
    switch (g_tool) {
    case T_PENCIL: return &g_sizePencil;
    case T_BRUSH: return &g_sizeBrush;
    case T_ERASER: return &g_sizeEraser;
    case T_SHAPE: return &g_sizeShape;
    case T_TEXT: return &g_sizeText;
    }
    return nullptr;
}
static Pt toDoc(POINT p) { return { g_ox + (p.x - g_view.left) / g_zoom, g_oy + (p.y - g_view.top) / g_zoom }; }
static POINT toDocPx(POINT p) { Pt d = toDoc(p); return { (LONG)std::floor(d.x), (LONG)std::floor(d.y) }; }
static RECT floatRect() { return { g_float.x, g_float.y, g_float.x + g_float.w, g_float.y + g_float.h }; }

// ---------------------------------------------------------------- shapes

static vector<vector<Pt>> shapeLines(int kind, Pt a, Pt b) {
    double x0 = std::min(a.x, b.x), y0 = std::min(a.y, b.y), w = fabs(b.x - a.x), h = fabs(b.y - a.y);
    const double pi = 3.14159265358979;
    vector<vector<Pt>> out(1);
    auto& p = out[0];
    auto put = [&](double x, double y) { p.push_back({ x0 + x * w, y0 + y * h }); };
    auto poly = [&](std::initializer_list<Pt> pts) { for (auto& q : pts) put(q.x, q.y); };
    auto close = [&] { if (!p.empty()) p.push_back(p[0]); };
    auto stretch = [&] {                 // make the points so far exactly fill the box
        double l = 1e9, t = 1e9, r = -1e9, d = -1e9;
        for (auto& q : p) { l = std::min(l, q.x); r = std::max(r, q.x); t = std::min(t, q.y); d = std::max(d, q.y); }
        for (auto& q : p) q = { x0 + (q.x - l) / (r - l) * w, y0 + (q.y - t) / (d - t) * h };
    };
    int n = std::clamp((int)(std::max(w, h) * 1.5), 48, 720);      // points in a full turn
    auto arc = [&](double cx, double cy, double rx, double ry, double from, double to) {
        int k = std::max(2, (int)(n * fabs(to - from) / (2 * pi)));
        for (int i = 0; i <= k; i++) { double t = from + (to - from) * i / k; put(cx + rx * cos(t), cy + ry * sin(t)); }
    };
    auto roundBox = [&](double bottom, bool tail) {
        double r = std::min(w, h * bottom) * 0.18, rx = w > 0 ? r / w : 0, ry = h > 0 ? r / h : 0;
        arc(rx, ry, rx, ry, pi, pi * 1.5);
        arc(1 - rx, ry, rx, ry, pi * 1.5, pi * 2);
        arc(1 - rx, bottom - ry, rx, ry, 0, pi / 2);
        if (tail) poly({ { .45, bottom }, { .22, 1 }, { .25, bottom } });
        arc(rx, bottom - ry, rx, ry, pi / 2, pi);
        close();
    };
    auto star = [&](int k, double inner) {
        for (int i = 0; i < k * 2; i++) { double t = -pi / 2 + pi * i / k, r = i & 1 ? inner : 1; p.push_back({ r * cos(t), r * sin(t) }); }
        stretch(); close();
    };
    switch (kind) {
    case S_LINE: case S_CURVE: case S_POLYGON: p = { a, b }; break;
    case S_OVAL: arc(.5, .5, .5, .5, 0, 2 * pi); break;
    case S_RECT: poly({ { 0, 0 }, { 1, 0 }, { 1, 1 }, { 0, 1 }, { 0, 0 } }); break;
    case S_ROUND: roundBox(1, false); break;
    case S_TRIANGLE: poly({ { .5, 0 }, { 1, 1 }, { 0, 1 }, { .5, 0 } }); break;
    case S_RTRIANGLE: poly({ { 0, 0 }, { 1, 1 }, { 0, 1 }, { 0, 0 } }); break;
    case S_DIAMOND: poly({ { .5, 0 }, { 1, .5 }, { .5, 1 }, { 0, .5 }, { .5, 0 } }); break;
    case S_PENTAGON: poly({ { .5, 0 }, { 1, .382 }, { .809, 1 }, { .191, 1 }, { 0, .382 }, { .5, 0 } }); break;
    case S_HEXAGON: poly({ { .5, 0 }, { 1, .25 }, { 1, .75 }, { .5, 1 }, { 0, .75 }, { 0, .25 }, { .5, 0 } }); break;
    case S_RIGHT: case S_LEFT: case S_UP: case S_DOWN:
        for (Pt q : { Pt{ 0, .25 }, Pt{ .5, .25 }, Pt{ .5, 0 }, Pt{ 1, .5 }, Pt{ .5, 1 }, Pt{ .5, .75 }, Pt{ 0, .75 }, Pt{ 0, .25 } }) {
            if (kind == S_RIGHT) put(q.x, q.y); else if (kind == S_LEFT) put(1 - q.x, q.y);
            else if (kind == S_UP) put(q.y, 1 - q.x); else put(q.y, q.x);
        }
        break;
    case S_STAR4: star(4, .35); break;
    case S_STAR5: star(5, .382); break;
    case S_STAR6: star(6, .577); break;
    case S_SAYROUND: roundBox(.76, true); break;
    case S_SAYOVAL:
        arc(.5, .4, .5, .4, pi * .62, pi * 2.45);
        put(.2, 1); close();
        break;
    case S_SAYCLOUD:
        for (int i = 0; i <= n; i++) { double t = 2 * pi * i / n, r = .84 + .16 * fabs(sin(t * 4.5)); put(.5 + .5 * r * cos(t), .4 + .4 * r * sin(t)); }
        for (auto q : { Pt{ .24, .86 }, Pt{ .14, .96 } }) {
            vector<Pt> dot;
            double r = q.y < .9 ? .06 : .035;
            for (int i = 0; i <= 24; i++) { double t = 2 * pi * i / 24; dot.push_back({ x0 + (q.x + r * cos(t)) * w, y0 + (q.y + r * sin(t)) * h }); }
            out.push_back(dot);
        }
        break;
    case S_HEART:
        for (int i = 0; i <= n; i++) { double t = 2 * pi * i / n; p.push_back({ 16 * pow(sin(t), 3), -(13 * cos(t) - 5 * cos(2 * t) - 2 * cos(3 * t) - cos(4 * t)) }); }
        stretch();
        break;
    case S_BOLT:
        poly({ { .39, 0 }, { .6, .28 }, { .52, .32 }, { .78, .56 }, { .7, .61 }, { 1, 1 }, { .46, .71 }, { .55, .65 }, { .23, .46 }, { .35, .39 }, { 0, .18 }, { .39, 0 } });
        break;
    }
    return out;
}

static vector<Pt> curveLine() {          // two ends and up to two bends
    if (g_poly.size() < 3) return g_poly;
    Pt a = g_poly[0], b = g_poly[1], c = g_poly[2], d = g_poly.size() > 3 ? g_poly[3] : c;
    vector<Pt> out;
    int n = 96;
    for (int i = 0; i <= n; i++) {
        double t = (double)i / n, s = 1 - t;
        out.push_back({ s * s * s * a.x + 3 * s * s * t * c.x + 3 * s * t * t * d.x + t * t * t * b.x,
                        s * s * s * a.y + 3 * s * s * t * c.y + 3 * s * t * t * d.y + t * t * t * b.y });
    }
    return out;
}

static void drawLines(const vector<vector<Pt>>& lines) {     // as the current change, replacing its last preview
    invalidateCanvas();
    rewindOp();
    double r = g_sizeShape / 2.0;
    for (auto& l : lines)
        for (size_t i = 0; i < l.size(); i++) if (i || l.size() == 1) capsule(l[i ? i - 1 : 0], l[i], r, g_color[g_dragSlot]);
}

static Pt constrain(Pt a, Pt b, int kind) {      // Shift: squares, circles and straight angles
    double dx = b.x - a.x, dy = b.y - a.y;
    if (kind == S_LINE || kind == S_POLYGON || kind == S_CURVE) {
        double t = std::round(atan2(dy, dx) / 0.785398163) * 0.785398163, l = std::hypot(dx, dy);
        return { a.x + l * cos(t), a.y + l * sin(t) };
    }
    double m = std::max(fabs(dx), fabs(dy));
    return { a.x + (dx < 0 ? -m : m), a.y + (dy < 0 ? -m : m) };
}

static void finishPoly(bool closeIt = false) {
    if (!g_polyOpen) return;
    if (closeIt && g_shape == S_POLYGON && g_poly.size() > 2) { g_poly.push_back(g_poly[0]); drawLines({ g_poly }); }
    g_polyOpen = false;
    g_poly.clear();
    endOp();
}

// ---------------------------------------------------------------- selection

static bool bigOk(const RECT& r) {
    if ((int64_t)(r.right - r.left) * (r.bottom - r.top) <= 300'000'000ll) return true;
    toast(L"That's too big to do in one go");
    return false;
}

static vector<u32> readArea(const RECT& r) {
    int w = r.right - r.left, h = r.bottom - r.top;
    vector<u32> px((size_t)w * h);
    for (int ty = r.top >> 8; ty <= (r.bottom - 1) >> 8; ty++) for (int tx = r.left >> 8; tx <= (r.right - 1) >> 8; tx++) {
        Tile* t = tileAt(tx, ty);
        if (!t) continue;
        int x0 = std::max<int>(r.left, tx * TS), x1 = std::min<int>(r.right, (tx + 1) * TS);
        for (int y = std::max<int>(r.top, ty * TS); y < std::min<int>(r.bottom, (ty + 1) * TS); y++)
            memcpy(&px[(size_t)(y - r.top) * w + (x0 - r.left)], t->px + (y - ty * TS) * TS + (x0 - tx * TS), (x1 - x0) * 4);
    }
    return px;
}

static void clearArea(const RECT& r) { eachRow(r, false, [](u32* p, int, int, int n) { memset(p, 0, n * 4); }); }

static bool lift() {                     // pick the selected pixels up so they can move
    if (g_float.on) return true;
    if (IsRectEmpty(&g_sel) || !bigOk(g_sel)) return false;
    beginOp();
    g_float = { true, g_sel.left, g_sel.top, g_sel.right - g_sel.left, g_sel.bottom - g_sel.top, readArea(g_sel) };
    clearArea(g_sel);
    return true;
}

static void drop() {                     // put whatever is floating down where it is
    if (!g_float.on) return;
    if (!g_opOpen) beginOp();
    auto& f = g_float;
    for (int y = 0; y < f.h; y++) {
        const u32* s = &f.px[(size_t)y * f.w];
        int a = 0, b = f.w;
        while (a < b && !s[a]) a++;
        while (b > a && !s[b - 1]) b--;
        if (a < b) eachRow({ f.x + a, f.y + y, f.x + b, f.y + y + 1 }, true, [&](u32* p, int x, int, int n) { for (int i = 0; i < n; i++) p[i] = over(s[x - f.x + i], p[i]); });
    }
    bool wasText = g_texting;
    g_sel = wasText ? RECT{} : floatRect();
    g_texting = false;
    g_text.clear();
    f = {};
    endOp();
    invalidateCanvas();
}

static void deselect() { drop(); g_sel = {}; invalidateCanvas(); invalidateBars(); }
static void settle() { finishPoly(); drop(); }     // finish anything half done

static void setFloat(int w, int h, vector<u32>&& px, int x, int y) {
    settle();
    beginOp();
    g_float = { true, x, y, w, h, std::move(px) };
    g_sel = floatRect();
    g_tool = T_SELECT;
    invalidateCanvas();
    invalidateBars();
}

static void crop() {
    settle();
    if (IsRectEmpty(&g_sel)) { toast(L"Select an area first, then crop to it"); return; }
    beginOp();
    vector<Key> keys;
    for (auto& kv : g_tiles) keys.push_back(kv.first);
    for (Key k : keys) {
        RECT t{ keyX(k) * TS, keyY(k) * TS, keyX(k) * TS + TS, keyY(k) * TS + TS }, in{};
        if (IntersectRect(&in, &t, &g_sel) && EqualRect(&in, &t)) continue;
        if (IsRectEmpty(&in)) { clearArea(t); continue; }
        clearArea({ t.left, t.top, t.right, in.top });
        clearArea({ t.left, in.bottom, t.right, t.bottom });
        clearArea({ t.left, in.top, in.left, in.bottom });
        clearArea({ in.right, in.top, t.right, in.bottom });
    }
    endOp();
    g_sel = {};
    invalidateCanvas();
    invalidateBars();
}

static void turn(int cmd) {              // the selection, or the whole drawing if nothing is selected
    if (g_texting || g_polyOpen) settle();
    bool all = IsRectEmpty(&g_sel);
    if (all) g_sel = contentBounds();
    if (!lift()) { if (all) g_sel = {}; return; }
    auto& f = g_float;
    int w = f.w, h = f.h;
    vector<u32> o(f.px.size());
    bool side = cmd == C_ROTATE || cmd == C_ROTATELEFT;
    for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) {
        int nx = x, ny = y;
        if (cmd == C_ROTATE) { nx = h - 1 - y; ny = x; }
        else if (cmd == C_ROTATELEFT) { nx = y; ny = w - 1 - x; }
        else { if (cmd != C_FLIPV) nx = w - 1 - x; if (cmd != C_FLIPH) ny = h - 1 - y; }
        o[(size_t)ny * (side ? h : w) + nx] = f.px[(size_t)y * w + x];
    }
    f.px = std::move(o);
    if (side) { f.x += (w - h) / 2; f.y += (h - w) / 2; std::swap(f.w, f.h); }
    g_sel = floatRect();
    if (all) deselect();
    invalidateCanvas();
    invalidateBars();
}

static void undo(bool redo) {
    if (g_drag != D_NONE) return;
    settle();
    auto& from = redo ? g_redo : g_undo;
    auto& to = redo ? g_undo : g_redo;
    if (from.empty()) return;
    Step s = std::move(from.back());
    from.pop_back();
    if (cur()->ends.size() > g_undo.size()) cur()->ends.resize(g_undo.size());    // no longer what's on disk
    swapStep(s);
    to.push_back(std::move(s));
    g_sel = {};
    changed();
    invalidateCanvas();
}

// ---------------------------------------------------------------- text

static int textPad() { return std::max(2, g_sizeText / 4); }

static HFONT textFont() { return CreateFontW(-g_sizeText, 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, L"Segoe UI"); }

static void layoutText() {               // draws g_text into the float
    HDC dc = CreateCompatibleDC(nullptr);
    HFONT font = textFont();
    HGDIOBJ of = SelectObject(dc, font);
    RECT r{ 0, 0, 0, 0 };
    wstring s = g_text + (g_text.empty() || g_text.back() == L'\n' ? L" " : L"");
    DrawTextW(dc, s.c_str(), (int)s.size(), &r, DT_CALCRECT | DT_NOPREFIX | DT_EXPANDTABS);
    int pad = textPad(), w = r.right + pad * 2, h = r.bottom;
    BITMAPINFO bi{};
    bi.bmiHeader = { sizeof(BITMAPINFOHEADER), w, -h, 1, 32, BI_RGB };
    u32* px = nullptr;
    HBITMAP bmp = CreateDIBSection(dc, &bi, 0, (void**)&px, nullptr, 0);
    if (bmp) {
        HGDIOBJ ob = SelectObject(dc, bmp);
        SetTextColor(dc, RGB(255, 255, 255));
        SetBkMode(dc, TRANSPARENT);
        RECT t{ pad, 0, w, h };
        DrawTextW(dc, s.c_str(), (int)s.size(), &t, DT_NOPREFIX | DT_EXPANDTABS);
        GdiFlush();
        g_float.w = w; g_float.h = h;
        g_float.px.assign((size_t)w * h, 0);
        for (size_t i = 0; i < g_float.px.size(); i++) if (u32 a = (px[i] >> 8) & 255) g_float.px[i] = mix(0, g_textColor, a);
        SelectObject(dc, ob);
        DeleteObject(bmp);
    }
    SelectObject(dc, of);
    DeleteObject(font);
    DeleteDC(dc);
    invalidateCanvas();
}

static void startText(POINT p) {
    settle();
    g_sel = {};
    g_texting = true;
    g_text.clear();
    g_textColor = g_color[g_dragSlot];
    g_float = { true, p.x - textPad(), p.y - g_sizeText * 2 / 3 };
    layoutText();
}

static void dropText() {
    if (!g_texting) return;
    if (g_text.find_first_not_of(L" \n\t") == wstring::npos) { g_float = {}; g_texting = false; g_text.clear(); invalidateCanvas(); }
    else drop();
}

// ---------------------------------------------------------------- pictures in and out

static void openPath(const wstring& path);

static ComPtr<IWICImagingFactory> wic() {
    static ComPtr<IWICImagingFactory> f;
    if (!f) CoCreateInstance(CLSID_WICImagingFactory, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&f));
    return f;
}

static u32 onPaper(u32 p) { return over(p, kPaper); }

// Writes the area as a PNG the way it looks on screen, paper included, a strip at a time.
static bool writePng(const wstring& path, const RECT& r) {
    UINT w = r.right - r.left, h = r.bottom - r.top;
    ComPtr<IWICStream> st;
    ComPtr<IWICBitmapEncoder> enc;
    ComPtr<IWICBitmapFrameEncode> fr;
    WICPixelFormatGUID pf = GUID_WICPixelFormat24bppBGR;
    if (!wic() || FAILED(wic()->CreateStream(&st)) || FAILED(st->InitializeFromFilename(path.c_str(), GENERIC_WRITE)) ||
        FAILED(wic()->CreateEncoder(GUID_ContainerFormatPng, nullptr, &enc)) || FAILED(enc->Initialize(st.Get(), WICBitmapEncoderNoCache)) ||
        FAILED(enc->CreateNewFrame(&fr, nullptr)) || FAILED(fr->Initialize(nullptr)) || FAILED(fr->SetSize(w, h)) || FAILED(fr->SetPixelFormat(&pf))) return false;
    UINT stride = (w * 3 + 3) & ~3u;
    for (UINT y = 0; y < h; y += 64) {
        UINT n = std::min(64u, h - y);
        auto px = readArea({ r.left, r.top + (LONG)y, r.right, r.top + (LONG)(y + n) });
        vector<BYTE> out((size_t)stride * n);
        for (UINT j = 0; j < n; j++) for (UINT i = 0; i < w; i++) { u32 c = onPaper(px[(size_t)j * w + i]); memcpy(&out[(size_t)j * stride + i * 3], &c, 3); }
        if (FAILED(fr->WritePixels(n, stride, (UINT)out.size(), out.data()))) return false;
    }
    return SUCCEEDED(fr->Commit()) && SUCCEEDED(enc->Commit());
}

static void fit();
static void placePicture(int w, int h, vector<u32>&& px) {   // in the middle of the view
    RECT v = viewDoc();
    setFloat(w, h, std::move(px), v.left + ((v.right - v.left) - w) / 2, v.top + ((v.bottom - v.top) - h) / 2);
}

static bool readPicture(const wstring& path, int& w, int& h, vector<u32>& px) {
    ComPtr<IWICBitmapDecoder> dec;
    ComPtr<IWICBitmapFrameDecode> fr;
    ComPtr<IWICBitmapSource> src;
    UINT uw = 0, uh = 0;
    if (!wic() || FAILED(wic()->CreateDecoderFromFilename(path.c_str(), nullptr, GENERIC_READ, WICDecodeMetadataCacheOnDemand, &dec)) ||
        FAILED(dec->GetFrame(0, &fr)) || FAILED(WICConvertBitmapSource(GUID_WICPixelFormat32bppPBGRA, fr.Get(), &src)) ||
        FAILED(src->GetSize(&uw, &uh)) || !uw || !uh) { toast(L"Can't open " + path); return false; }
    w = (int)uw; h = (int)uh;
    if (!bigOk({ 0, 0, w, h })) return false;
    px.resize((size_t)w * h);
    if (FAILED(src->CopyPixels(nullptr, uw * 4, uw * uh * 4, (BYTE*)px.data()))) { toast(L"Can't read " + path); return false; }
    return true;
}

// Our own copies keep their see-through parts; other programs get the paper colour behind them.
static struct { DWORD seq = 0; int w = 0, h = 0; vector<u32> px; } g_clip;

static void copy() {
    dropText();
    if (!g_float.on && (IsRectEmpty(&g_sel) || !bigOk(g_sel))) return;
    int w = g_float.on ? g_float.w : g_sel.right - g_sel.left, h = g_float.on ? g_float.h : g_sel.bottom - g_sel.top;
    vector<u32> px = g_float.on ? g_float.px : readArea(g_sel);
    HGLOBAL m = GlobalAlloc(GMEM_MOVEABLE, sizeof(BITMAPINFOHEADER) + px.size() * 4);
    if (!m || !OpenClipboard(g_wnd)) { if (m) GlobalFree(m); toast(L"Couldn't copy"); return; }
    BYTE* p = (BYTE*)GlobalLock(m);
    BITMAPINFOHEADER bh{ sizeof bh, w, h, 1, 32, BI_RGB };
    memcpy(p, &bh, sizeof bh);
    u32* o = (u32*)(p + sizeof bh);
    for (int y = 0; y < h; y++) for (int x = 0; x < w; x++) o[(size_t)(h - 1 - y) * w + x] = onPaper(px[(size_t)y * w + x]);
    GlobalUnlock(m);
    EmptyClipboard();
    if (!SetClipboardData(CF_DIB, m)) GlobalFree(m);
    CloseClipboard();
    g_clip = { GetClipboardSequenceNumber(), w, h, std::move(px) };
}

static void paste() {
    if (g_texting) {
        if (!IsClipboardFormatAvailable(CF_UNICODETEXT) || !OpenClipboard(g_wnd)) return;
        if (HANDLE h = GetClipboardData(CF_UNICODETEXT)) {
            if (auto* s = (const wchar_t*)GlobalLock(h)) { for (; *s; s++) if (*s != L'\r') g_text += *s; GlobalUnlock(h); }
        }
        CloseClipboard();
        layoutText();
        return;
    }
    if (g_clip.w && g_clip.seq == GetClipboardSequenceNumber()) { auto px = g_clip.px; placePicture(g_clip.w, g_clip.h, std::move(px)); return; }
    if (!OpenClipboard(g_wnd)) return;
    int w = 0, h = 0;
    vector<u32> px;
    wstring file;
    if (HBITMAP b = (HBITMAP)GetClipboardData(CF_BITMAP)) {
        BITMAP bm{};
        GetObjectW(b, sizeof bm, &bm);
        w = bm.bmWidth; h = bm.bmHeight;
        if (w > 0 && h > 0 && bigOk({ 0, 0, w, h })) {
            px.resize((size_t)w * h);
            BITMAPINFO bi{};
            bi.bmiHeader = { sizeof(BITMAPINFOHEADER), w, -h, 1, 32, BI_RGB };
            HDC dc = GetDC(nullptr);
            GetDIBits(dc, b, 0, h, px.data(), &bi, DIB_RGB_COLORS);
            ReleaseDC(nullptr, dc);
            for (auto& c : px) c |= 0xFF000000;
        }
    } else if (HDROP d = (HDROP)GetClipboardData(CF_HDROP)) {
        wchar_t p[MAX_PATH];
        if (DragQueryFileW(d, 0, p, MAX_PATH)) file = p;
    }
    CloseClipboard();
    if (!px.empty()) placePicture(w, h, std::move(px));
    else if (!file.empty() && readPicture(file, w, h, px)) placePicture(w, h, std::move(px));
}

static wstring dialog(bool save) {
    ComPtr<IFileDialog> d;
    CoCreateInstance(save ? CLSID_FileSaveDialog : CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&d));
    if (!d) return {};
    static const COMDLG_FILTERSPEC png[] = { { L"PNG picture", L"*.png" } };
    static const COMDLG_FILTERSPEC any[] = { { L"Pictures", L"*.png;*.jpg;*.jpeg;*.bmp;*.gif;*.webp;*.tif;*.tiff;*.ico;*.heic" }, { L"All files", L"*.*" } };
    d->SetFileTypes(save ? 1 : 2, save ? png : any);
    if (save) { d->SetDefaultExtension(L"png"); d->SetFileName(L"Drawing"); }
    ComPtr<IShellItem> it;
    PWSTR p = nullptr;
    if (d->Show(g_wnd) != S_OK || FAILED(d->GetResult(&it)) || FAILED(it->GetDisplayName(SIGDN_FILESYSPATH, &p))) return {};
    wstring s = p;
    CoTaskMemFree(p);
    return s;
}

static void savePicture() {
    settle();
    RECT r = IsRectEmpty(&g_sel) ? contentBounds() : g_sel;
    if (IsRectEmpty(&r)) { toast(L"There's nothing to save yet"); return; }
    if (!bigOk(r)) return;
    wstring p = dialog(true);
    if (!p.empty()) toast(writePng(p, r) ? L"Saved " + p : L"Couldn't save " + p);
}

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

static wstring fileName(const wstring& p) { size_t i = p.find_last_of(L"\\/"); return i == wstring::npos ? p : p.substr(i + 1); }
static wstring dirName(const wstring& p) { size_t i = p.find_last_of(L"\\/"); return i == wstring::npos ? L"" : p.substr(0, i); }
static bool samePath(const wstring& a, const wstring& b) { return CompareStringOrdinal(a.c_str(), -1, b.c_str(), -1, TRUE) == CSTR_EQUAL; }

static bool writeFile(const wstring& path, const string& data) {
    HANDLE f = CreateFileW(path.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, 0, nullptr);
    if (f == INVALID_HANDLE_VALUE) return false;
    DWORD put = 0;
    bool ok = data.empty() || (WriteFile(f, data.data(), (DWORD)data.size(), &put, nullptr) && put == data.size());
    return CloseHandle(f) && ok;
}
static wstring freeName(const wstring& dir, const wstring& base, const wstring& ext) {
    wstring p = dir + L"\\" + base + ext;
    for (int i = 2; GetFileAttributesW(p.c_str()) != INVALID_FILE_ATTRIBUTES; i++)
        p = dir + L"\\" + base + L" (" + std::to_wstring(i) + L")" + ext;
    return p;
}

static wstring docTitle(const Doc& d) {
    if (d.path.empty()) return L"Untitled";
    wstring n = fileName(d.path);
    size_t dot = n.rfind(L'.');
    return dot == wstring::npos ? n : n.substr(0, dot);
}

// ---------------------------------------------------------------- recent drawings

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

// ---------------------------------------------------------------- drawings on disk

// A drawing is a PNG any program can show. The canvas itself travels inside it, in "bpTS" chunks:
// "BPT2", id, generation, view, then per tile its x, y, a count and that many (repeat, pixel) pairs.
// "BPT1" is the same without id, generation and view.
static u32 crcOf(u32 c, const char* p, size_t n) {
    static u32 t[256];
    if (!t[1]) for (u32 i = 0; i < 256; i++) { u32 k = i; for (int j = 0; j < 8; j++) k = k & 1 ? 0xEDB88320 ^ k >> 1 : k >> 1; t[i] = k; }
    c = ~c;
    while (n--) c = t[(c ^ (BYTE)*p++) & 255] ^ c >> 8;
    return ~c;
}
static uint64_t newId() { GUID g; (void)CoCreateGuid(&g); uint64_t v; memcpy(&v, g.Data4, 8); return v ^ ((uint64_t)g.Data1 << 24); }

static void makeMips(Tile& t);
static int mipAt(int level);

// The picture part, on paper. Drawings too spread out for a normal picture get a smaller one.
static bool encodePreview(string& png) {
    RECT r = contentBounds();
    if (IsRectEmpty(&r)) r = { 0, 0, 1, 1 };
    int n = 0;
    auto side = [&](LONG a, LONG b) { return ((int64_t)(b - 1) >> n) - ((int64_t)a >> n) + 1; };
    while (side(r.left, r.right) * side(r.top, r.bottom) > 16'000'000) n++;
    int w = (int)side(r.left, r.right), h = (int)side(r.top, r.bottom), x0 = r.left >> n, y0 = r.top >> n;
    vector<u32> px((size_t)w * h, kPaper);
    for (auto& kv : g_tiles) {
        Tile& t = *kv.second;
        if (n) makeMips(t);
        int l = std::min(n, 8), sz = TS >> l;
        const u32* p = t.px + mipAt(l);
        int bx = (keyX(kv.first) * TS) >> n, by = (keyY(kv.first) * TS) >> n;
        for (int y = 0; y < sz; y++) for (int x = 0; x < sz; x++) {
            int ox = bx + x - x0, oy = by + y - y0;
            if (p[y * sz + x] && ox >= 0 && oy >= 0 && ox < w && oy < h) { u32& o = px[(size_t)oy * w + ox]; o = over(p[y * sz + x], o); }
        }
    }
    ComPtr<IStream> st;
    ComPtr<IWICBitmapEncoder> enc;
    ComPtr<IWICBitmapFrameEncode> fr;
    ComPtr<IPropertyBag2> bag;
    WICPixelFormatGUID pf = GUID_WICPixelFormat24bppBGR;
    if (!wic() || FAILED(CreateStreamOnHGlobal(nullptr, TRUE, &st)) || FAILED(wic()->CreateEncoder(GUID_ContainerFormatPng, nullptr, &enc)) ||
        FAILED(enc->Initialize(st.Get(), WICBitmapEncoderNoCache)) || FAILED(enc->CreateNewFrame(&fr, &bag)) || FAILED(fr->Initialize(bag.Get())) ||
        FAILED(fr->SetSize(w, h)) || FAILED(fr->SetPixelFormat(&pf))) return false;
    size_t stride = ((size_t)w * 3 + 3) & ~size_t(3);
    vector<BYTE> out(stride * h);
    for (int y = 0; y < h; y++) { BYTE* o = &out[stride * y]; const u32* p = &px[(size_t)y * w]; for (int x = 0; x < w; x++, o += 3) { o[0] = (BYTE)p[x]; o[1] = (BYTE)(p[x] >> 8); o[2] = (BYTE)(p[x] >> 16); } }
    if (FAILED(fr->WritePixels(h, (UINT)stride, (UINT)out.size(), out.data())) || FAILED(fr->Commit()) || FAILED(enc->Commit())) return false;
    STATSTG ss{};
    HGLOBAL m = nullptr;
    if (FAILED(st->Stat(&ss, STATFLAG_NONAME)) || FAILED(GetHGlobalFromStream(st.Get(), &m))) return false;
    if (void* d = GlobalLock(m)) { png.assign((const char*)d, (size_t)ss.cbSize.QuadPart); GlobalUnlock(m); }
    return png.size() > 20;
}

static vector<u32> packCanvas(const Doc& d, u32 gen) {
    vector<u32> out{ 0x32545042, (u32)d.id, (u32)(d.id >> 32), gen };
    double view[3] = { g_zoom, g_ox, g_oy };
    out.resize(10);
    memcpy(&out[4], view, 24);
    vector<std::pair<Key, const Tile*>> tiles;
    for (auto& kv : g_tiles) tiles.push_back({ kv.first, kv.second.get() });
    vector<Packed> packed(tiles.size());
    concurrency::parallel_for(size_t(0), tiles.size(), [&](size_t i) { packed[i] = pack(tiles[i].second); });
    for (size_t i = 0; i < tiles.size(); i++) {
        out.push_back((u32)keyX(tiles[i].first));
        out.push_back((u32)keyY(tiles[i].first));
        out.push_back((u32)packed[i].size());
        out.insert(out.end(), packed[i].begin(), packed[i].end());
    }
    return out;
}

static bool goodPack(const u32* p, size_t n) {      // adds up to exactly one tile
    if (n == TS * TS) return true;
    if (!n || n & 1) return false;
    uint64_t sum = 0;
    for (size_t i = 0; i < n; i += 2) sum += p[i];
    return sum == TS * TS;
}

static bool unpackCanvas(const vector<u32>& in, Doc& d, u32& gen, Tiles& tiles) {
    size_t i = 1;
    bool old = !in.empty() && in[0] == 0x31545042;
    if (!old) {
        if (in.size() < 10 || in[0] != 0x32545042) return false;
        d.id = in[1] | (uint64_t)in[2] << 32;
        gen = in[3];
        double v[3];
        memcpy(v, &in[4], 24);
        if (v[0] >= .02 && v[0] <= 64 && fabs(v[1]) < 2e9 && fabs(v[2]) < 2e9) { d.zoom = v[0]; d.ox = v[1]; d.oy = v[2]; }
        i = 10;
    }
    while (i < in.size()) {
        if (i + 3 > in.size()) return false;
        Key k = keyOf((int)in[i], (int)in[i + 1]);
        size_t n = (size_t)in[i + 2] * (old ? 2 : 1);
        i += 3;
        if (n > in.size() - i || !goodPack(&in[i], n)) return false;
        tiles[k] = unpack(Packed(in.begin() + i, in.begin() + i + n));
        i += n;
    }
    return true;
}

// The undo history sits next to the settings, one file per drawing: "BPH1", the generation of the
// drawing it belongs to, how many undo and redo steps, then the steps. Undo steps already in the
// file never change, so saving only writes the new ones.
static wstring historyPath(const Doc& d) { wchar_t b[32]; swprintf_s(b, L"\\%016llx.undo", d.id); return g_home + L"\\History" + b; }

static bool saveHistory(Doc& d, u32 gen) {
    SHCreateDirectoryExW(nullptr, (g_home + L"\\History").c_str(), nullptr);
    HANDLE f = CreateFileW(historyPath(d).c_str(), GENERIC_WRITE, 0, nullptr, OPEN_ALWAYS, 0, nullptr);
    if (f == INVALID_HANDLE_VALUE) return false;
    LARGE_INTEGER size{};
    GetFileSizeEx(f, &size);
    if (!d.ends.empty() && (uint64_t)size.QuadPart < d.ends.back()) d.ends.clear();
    bool ok = true;
    auto put = [&](const void* p, size_t n) {
        for (const char* c = (const char*)p; n && ok;) { DWORD k = (DWORD)std::min<size_t>(n, 64 << 20), got = 0; ok = WriteFile(f, c, k, &got, nullptr) && got == k; c += k; n -= k; }
    };
    auto seek = [&](uint64_t at) { LARGE_INTEGER l; l.QuadPart = (LONGLONG)at; ok = ok && SetFilePointerEx(f, l, nullptr, FILE_BEGIN); };
    u32 head[4] = { 0x31485042, 0, (u32)g_undo.size(), (u32)g_redo.size() };
    put(head, 16);                       // generation 0 fits nothing, in case we're cut off half way
    uint64_t at = d.ends.empty() ? 16 : d.ends.back();
    seek(at);
    vector<u32> buf;
    auto step = [&](const Step& st) {
        buf.push_back((u32)st.size());
        for (auto& t : st) {
            buf.push_back((u32)t.first); buf.push_back((u32)(t.first >> 32)); buf.push_back((u32)t.second.size());
            buf.insert(buf.end(), t.second.begin(), t.second.end());
        }
        put(buf.data(), buf.size() * 4);
        at += buf.size() * 4;
        buf.clear();
    };
    for (size_t i = d.ends.size(); i < g_undo.size() && ok; i++) { step(g_undo[i]); d.ends.push_back(at); }
    for (auto& st : g_redo) if (ok) step(st);
    ok = ok && SetEndOfFile(f);
    seek(0);
    head[1] = gen;
    put(head, 16);
    CloseHandle(f);
    if (!ok) d.ends.clear();
    return ok;
}

static void loadHistory(Doc& d, u32 gen) {
    HANDLE f = CreateFileW(historyPath(d).c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING, FILE_FLAG_SEQUENTIAL_SCAN, nullptr);
    bool ok = false;
    if (f != INVALID_HANDLE_VALUE) {
        LARGE_INTEGER size{};
        GetFileSizeEx(f, &size);
        vector<u32> in((size_t)size.QuadPart / 4);
        ok = in.size() >= 4;
        char* p = (char*)in.data();
        for (size_t left = in.size() * 4; left && ok;) { DWORD k = (DWORD)std::min<size_t>(left, 64 << 20), got = 0; ok = ReadFile(f, p, k, &got, nullptr) && got == k; p += k; left -= k; }
        CloseHandle(f);
        ok = ok && in[0] == 0x31485042 && gen && in[1] == gen;
        size_t i = 4;
        for (uint64_t s = 0; ok && s < (uint64_t)in[2] + in[3]; s++) {
            if (i >= in.size() || in[i] > (in.size() - i) / 3) { ok = false; break; }
            Step st(in[i++]);
            for (auto& t : st) {
                if (i + 3 > in.size() || in[i + 2] > in.size() - i - 3 || (in[i + 2] && !goodPack(&in[i + 3], in[i + 2]))) { ok = false; break; }
                t.first = (Key)(in[i] | (uint64_t)in[i + 1] << 32);
                t.second.assign(in.begin() + i + 3, in.begin() + i + 3 + in[i + 2]);
                i += 3 + in[i + 2];
            }
            if (s < in[2]) { d.undo.push_back(std::move(st)); d.ends.push_back(i * 4); }
            else d.redo.push_back(std::move(st));
        }
    }
    if (!ok) { d.undo.clear(); d.redo.clear(); d.ends.clear(); d.id = newId(); }    // not this drawing's
}

// Reads the canvas out of one of our PNGs. 1: done, 0: some other picture, -1: ours but unreadable.
static int loadCanvas(const wstring& path, Doc& d) {
    string raw;
    if (!readFile(path, raw)) return -1;
    vector<u32> in;
    string body;
    if (raw.size() < 8 || memcmp(raw.data(), "\x89PNG\r\n\x1a\n", 8)) return 0;
    for (size_t i = 8; i + 12 <= raw.size();) {
        auto be = [&](size_t a) { return _byteswap_ulong(*(const u32*)&raw[a]); };
        size_t n = be(i);
        if (n > raw.size() - i - 12) { if (!body.empty()) return -1; break; }
        if (!memcmp(&raw[i + 4], "bpTS", 4)) {
            if (crcOf(0, &raw[i + 4], n + 4) != be(i + 8 + n)) return -1;
            body.append(raw, i + 8, n);
        }
        i += n + 12;
    }
    if (body.empty()) return 0;
    raw = {};
    in.resize(body.size() / 4);
    memcpy(in.data(), body.data(), in.size() * 4);
    u32 gen = 0;
    Tiles tiles;
    if (!unpackCanvas(in, d, gen, tiles)) return -1;
    d.tiles = std::move(tiles);
    loadHistory(d, gen);
    return 1;
}

static bool writeDoc(Doc& d, const wstring& path, u32 gen) {
    string png;
    if (!encodePreview(png)) return false;
    vector<u32> c = packCanvas(d, gen);
    wstring tmp = path + L".tmp";
    HANDLE f = CreateFileW(tmp.c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, 0, nullptr);
    if (f == INVALID_HANDLE_VALUE) return false;
    bool ok = true;
    auto put = [&](const void* p, size_t n) { DWORD got = 0; ok = ok && WriteFile(f, p, (DWORD)n, &got, nullptr) && got == n; };
    put(png.data(), png.size() - 12);    // everything but the end marker
    const char* p = (const char*)c.data();
    for (size_t left = c.size() * 4; left && ok;) {
        size_t n = std::min<size_t>(left, 32 << 20);
        u32 len = _byteswap_ulong((u32)n), crc = _byteswap_ulong(crcOf(crcOf(0, "bpTS", 4), p, n));
        put(&len, 4); put("bpTS", 4); put(p, n); put(&crc, 4);
        p += n; left -= n;
    }
    put(png.data() + png.size() - 12, 12);
    ok = CloseHandle(f) && ok && MoveFileExW(tmp.c_str(), path.c_str(), MOVEFILE_REPLACE_EXISTING);
    if (!ok) DeleteFileW(tmp.c_str());
    return ok;
}

static void saveSession() {
    wstring s;
    if (!samePath(g_folder, g_folderHome)) s = L"folder\t" + g_folder + L"\n";
    for (int i = 0; i < (int)g_docs.size(); i++) {
        Doc& d = *g_docs[i];
        if (d.path.empty()) continue;
        bool on = i == g_active;
        wchar_t b[200];
        swprintf_s(b, L"tab\t%d\t%.17g\t%.17g\t%.17g\t", on, on ? g_zoom : d.zoom, on ? g_ox : d.ox, on ? g_oy : d.oy);
        s += b + d.path + L"\n";
    }
    wstring tmp = g_home + L"\\session.tmp";
    if (writeFile(tmp, narrow(s))) MoveFileExW(tmp.c_str(), (g_home + L"\\session.txt").c_str(), MOVEFILE_REPLACE_EXISTING);
}

// Saves the drawing on screen if it has changes. A new one gets the next free name in the folder.
static bool saveDrawing() {
    Doc* d = cur();
    if (!d || !g_unsaved) return true;
    RECT all = contentBounds();
    if (d->path.empty() && IsRectEmpty(&all)) { g_unsaved = false; return true; }
    ULONGLONG start = GetTickCount64();
    if (!d->id) d->id = newId();
    u32 gen = (u32)newId() | 1;
    bool isNew = d->path.empty(), ok = !isNew && writeDoc(*d, d->path, gen);
    if (!ok) for (const wstring& dir : { g_folder, g_folderHome }) {
        SHCreateDirectoryExW(nullptr, dir.c_str(), nullptr);
        DWORD a = GetFileAttributesW(dir.c_str());
        if (a == INVALID_FILE_ATTRIBUTES || !(a & FILE_ATTRIBUTE_DIRECTORY)) continue;
        wstring name = isNew ? d->suggest : docTitle(*d), p;
        if (name.empty()) { int i = 1; do p = dir + L"\\Drawing " + std::to_wstring(i++) + L".png"; while (GetFileAttributesW(p.c_str()) != INVALID_FILE_ATTRIBUTES); }
        else p = freeName(dir, name, L".png");
        if (!writeDoc(*d, p, gen)) continue;
        if (!isNew) toast(L"Couldn't write to " + d->path + L", so it's now in " + p);
        else if (!samePath(dir, g_folder)) toast(L"Couldn't save to " + g_folder + L", so this drawing is in " + dir);
        d->path = p;
        logRecent(L'O', p, docTitle(*d));
        ok = true;
        break;
    }
    if (!ok) return false;
    saveHistory(*d, gen);
    g_unsaved = false;
    g_firstChange = 0;
    saveSession();
    g_saveCost = GetTickCount64() - start;
    invalidateBars();
    return true;
}

// ---------------------------------------------------------------- tabs

static void updateTitle() { Doc* d = cur(); SetWindowTextW(g_wnd, g_veiled || !d ? kTitle : (docTitle(*d) + L" - " + kTitle).c_str()); }

static void swapDoc(Doc& d) {            // between the screen and the tab's own storage
    std::swap(g_tiles, d.tiles);
    std::swap(g_undo, d.undo);
    std::swap(g_redo, d.redo);
    std::swap(g_unsaved, d.unsaved);
    std::swap(g_zoom, d.zoom);
    std::swap(g_ox, d.ox);
    std::swap(g_oy, d.oy);
}

static void layout();
static bool g_shown = false;             // the active tab's contents are in g_tiles

static void leave() {                    // put the drawing on screen away, saved
    if (!g_shown) return;
    settle();
    g_sel = {};
    if (!saveDrawing()) toast(L"Couldn't save " + docTitle(*cur()) + L". It's still open; try again later");
    swapDoc(*cur());
    g_shown = false;
}

static void newTab();

static void enter(int i) {               // show a tab, reading its file the first time
    g_active = i;
    Doc* d = cur();
    if (!d->loaded) {
        double z = d->zoom, x = d->ox, y = d->oy;
        wstring name = docTitle(*d);
        if (loadCanvas(d->path, *d) != 1) {
            toast(L"Can't open " + d->path + L". It may have been moved, changed or damaged");
            g_docs.erase(g_docs.begin() + i);
            if (g_docs.empty()) newTab(); else enter(std::min(i, (int)g_docs.size() - 1));
            return;
        }
        d->loaded = true;
        if (z) { d->zoom = z; d->ox = x; d->oy = y; }     // where the last session left it
    }
    swapDoc(*d);
    g_shown = true;
    g_firstChange = 0;
    if (g_unsaved) changed();
    updateTitle();
    layout();
    InvalidateRect(g_wnd, nullptr, FALSE);
    SetTimer(g_wnd, TIMER_SESSION, 500, nullptr);
}

static void activate(int i) {
    if (i < 0 || i >= (int)g_docs.size() || (i == g_active && g_shown)) return;
    leave();
    enter(i);
}

static void newTab() {
    leave();
    auto d = std::make_unique<Doc>();
    d->loaded = true;
    g_docs.push_back(std::move(d));
    enter((int)g_docs.size() - 1);
}

static bool blank() { return g_shown && cur()->path.empty() && g_tiles.empty() && g_undo.empty() && g_redo.empty() && !g_float.on; }

static void addTab(std::unique_ptr<Doc> d) {     // an untouched empty tab makes way for it
    if (blank()) { g_shown = false; g_unsaved = false; g_docs[g_active] = std::move(d); enter(g_active); return; }
    leave();
    g_docs.push_back(std::move(d));
    enter((int)g_docs.size() - 1);
}

// One of our drawings opens as itself. Any other picture is copied into a new drawing, so
// drawing on it never touches the original.
static void openPath(const wstring& path) {
    for (size_t i = 0; i < g_docs.size(); i++) if (samePath(g_docs[i]->path, path)) { logRecent(L'O', path, docTitle(*g_docs[i])); activate((int)i); return; }
    auto d = std::make_unique<Doc>();
    int kind = loadCanvas(path, *d);
    if (kind < 0) { toast(L"Can't open " + path); return; }
    d->loaded = true;
    if (kind) {
        d->path = path;
        logRecent(L'O', path, docTitle(*d));
        addTab(std::move(d));
        return;
    }
    int w = 0, h = 0;
    vector<u32> px;
    if (!readPicture(path, w, h, px)) return;
    d->path = path;
    d->suggest = docTitle(*d);
    d->path.clear();
    addTab(std::move(d));
    for (int ty = 0; ty <= (h - 1) >> 8; ty++) for (int tx = 0; tx <= (w - 1) >> 8; tx++) {
        auto t = std::make_unique<Tile>();
        int n = std::min(TS, w - tx * TS);
        for (int y = 0; y < std::min(TS, h - ty * TS); y++) memcpy(t->px + y * TS, &px[(size_t)(ty * TS + y) * w + tx * TS], n * 4);
        g_tiles[keyOf(tx, ty)] = std::move(t);
    }
    fit();
    if (g_zoom > 1) { g_zoom = 1; g_ox = w / 2 - (g_view.right - g_view.left) / 2; g_oy = h / 2 - (g_view.bottom - g_view.top) / 2; }
    changed();
    if (!saveDrawing()) toast(L"Couldn't save the copy yet");
    updateTitle();
    InvalidateRect(g_wnd, nullptr, FALSE);
}

static void closeTab(int i) {
    if (i < 0 || i >= (int)g_docs.size()) return;
    bool on = i == g_active;
    if (on) {
        settle();
        if (!saveDrawing()) { toast(L"Couldn't save this drawing, so it's still open"); return; }
        if (g_docs.size() == 1) { PostMessageW(g_wnd, WM_CLOSE, 1, 0); return; }
        swapDoc(*cur());
        g_shown = false;
        g_sel = {};
    } else if (g_docs[i]->unsaved) { activate(i); closeTab(i); return; }
    g_docs.erase(g_docs.begin() + i);
    if (on) enter(std::min(i, (int)g_docs.size() - 1));
    else { if (i < g_active) g_active--; layout(); invalidateBars(); }
    saveSession();
}

static void loadSession() {
    string raw;
    if (readFile(g_home + L"\\session.txt", raw)) for (auto& line : split(widen(raw.data(), raw.size()), L'\n')) {
        auto f = split(line, L'\t');
        if (f[0] == L"folder" && f.size() >= 2 && !f[1].empty()) g_folder = f[1];
        else if (f[0] == L"tab" && f.size() >= 6) {
            auto d = std::make_unique<Doc>();
            d->path = f[5];
            double z = _wtof(f[2].c_str()), x = _wtof(f[3].c_str()), y = _wtof(f[4].c_str());
            if (z >= .02 && z <= 64 && fabs(x) < 2e9 && fabs(y) < 2e9) { d->zoom = z; d->ox = x; d->oy = y; }
            if (_wtoi(f[1].c_str())) g_active = (int)g_docs.size();
            g_docs.push_back(std::move(d));
        }
    }
    // The first version kept a single drawing here. Give it a tab like any other.
    wstring old = g_home + L"\\drawing.bp";
    if (readFile(old, raw)) {
        vector<u32> in(raw.size() / 4);
        memcpy(in.data(), raw.data(), in.size() * 4);
        auto d = std::make_unique<Doc>();
        u32 gen = 0;
        bool ok = unpackCanvas(in, *d, gen, d->tiles);
        if (ok && !d->tiles.empty()) { d->loaded = d->unsaved = true; g_active = (int)g_docs.size(); g_docs.push_back(std::move(d)); }
        MoveFileExW(old.c_str(), (old + (ok ? L".old" : L".damaged")).c_str(), MOVEFILE_REPLACE_EXISTING);
    }
}

static WINDOWPLACEMENT g_place{ sizeof(WINDOWPLACEMENT) };

static void saveSettings() {
    WINDOWPLACEMENT wp{ sizeof wp };
    GetWindowPlacement(g_wnd, &wp);
    RECT r = wp.rcNormalPosition;
    char b[2048];
    int n = sprintf_s(b, "window %ld %ld %ld %ld %d\ntool %d %d %d\ncolors %u %u\nsizes %d %d %d %d %d\nribbon %d\n", r.left, r.top, r.right, r.bottom,
        wp.showCmd == SW_SHOWMAXIMIZED || (wp.flags & WPF_RESTORETOMAXIMIZED) ? 1 : 0, g_tool, g_shape, g_slot, g_color[0], g_color[1], g_sizeBrush, g_sizeEraser, g_sizeShape, g_sizeText, g_sizePencil, g_ribbon);
    for (auto c : g_custom) n += sprintf_s(b + n, sizeof b - n, "custom %lu\n", c);
    HANDLE f = CreateFileW((g_home + L"\\settings.txt").c_str(), GENERIC_WRITE, 0, nullptr, CREATE_ALWAYS, 0, nullptr);
    DWORD put;
    if (f != INVALID_HANDLE_VALUE) { WriteFile(f, b, n, &put, nullptr); CloseHandle(f); }
}

static void loadSettings() {
    HANDLE f = CreateFileW((g_home + L"\\settings.txt").c_str(), GENERIC_READ, FILE_SHARE_READ, nullptr, OPEN_EXISTING, 0, nullptr);
    if (f == INVALID_HANDLE_VALUE) return;
    char b[4096]{};
    DWORD got = 0;
    ReadFile(f, b, sizeof b - 1, &got, nullptr);
    CloseHandle(f);
    char* ctx = nullptr;
    for (char* l = strtok_s(b, "\r\n", &ctx); l; l = strtok_s(nullptr, "\r\n", &ctx)) {
        RECT r; int a, c, d, e, f = 1; unsigned u, v; unsigned long cr;
        if (sscanf_s(l, "window %ld %ld %ld %ld %d", &r.left, &r.top, &r.right, &r.bottom, &a) == 5) { g_place.rcNormalPosition = r; g_place.showCmd = a ? SW_SHOWMAXIMIZED : SW_SHOWNORMAL; }
        else if (sscanf_s(l, "tool %d %d %d", &a, &c, &d) == 3) { if (a >= T_SELECT && a <= T_SHAPE) g_tool = a; g_shape = std::clamp(c, 0, SHAPES - 1); g_slot = d & 1; }
        else if (sscanf_s(l, "colors %u %u", &u, &v) == 2) { g_color[0] = u | 0xFF000000; g_color[1] = v | 0xFF000000; }
        else if (sscanf_s(l, "sizes %d %d %d %d %d", &a, &c, &d, &e, &f) >= 4) {
            g_sizeBrush = std::clamp(a, 1, 300); g_sizeEraser = std::clamp(c, 1, 300); g_sizeShape = std::clamp(d, 1, 300); g_sizeText = std::clamp(e, 8, 300); g_sizePencil = std::clamp(f, 1, 300);
        } else if (sscanf_s(l, "ribbon %d", &a) == 1) g_ribbon = a != 0;
        else if (sscanf_s(l, "custom %lu", &cr) == 1 && g_custom.size() < 10) g_custom.push_back(cr & 0xFFFFFF);
    }
}

// ---------------------------------------------------------------- toolbar

struct Button { RECT r; int id; };
static vector<Button> g_buttons;
static vector<int> g_lines;              // where the dividers are
static RECT g_zoomBar, g_sizeBar, g_newTab;
static const int TOP = 40;               // height of the tab bar
static int g_tabW, g_tabsLeft, g_tabsRight, g_tabScroll = 0;
static HWND g_recentWnd, g_recEdit;      // the box with recent drawings, and its search box
static void placeRecent();

static RECT tabRect(int i) { int x = g_tabsLeft + i * g_tabW - g_tabScroll; return { x, S(6), x + g_tabW, S(TOP) }; }
static RECT closeRect(int i) { RECT r = tabRect(i); int m = (r.top + r.bottom) / 2; return { r.right - S(30), m - S(11), r.right - S(8), m + S(11) }; }

static void layout() {
    RECT rc;
    GetClientRect(g_wnd, &rc);
    int below = S(TOP + (g_ribbon ? 104 : 24));
    g_view = { 0, below, rc.right, std::max<LONG>(below, rc.bottom - S(32)) };
    g_tabsLeft = S(44);                  // after the icon
    g_tabsRight = rc.right - S(46 * 3 + 44 + 20);
    int n = std::max(1, (int)g_docs.size()), room = std::max(1, g_tabsRight - g_tabsLeft);
    g_tabW = std::clamp(room / n, S(90), S(220));
    static int lastActive = -1, lastCount = 0;
    if (lastActive != g_active || lastCount != n) {     // keep the current tab in view
        g_tabScroll = std::max(std::min(g_tabScroll, g_active * g_tabW), (g_active + 1) * g_tabW - room);
        lastActive = g_active; lastCount = n;
    }
    g_tabScroll = std::clamp(g_tabScroll, 0, std::max(0, g_tabW * n - room));
    int nx = g_tabsLeft + std::min(g_tabW * n, room) + S(6);
    g_newTab = { nx, S(8), nx + S(32), S(36) };
    g_buttons.clear();
    auto add = [&](int x, int y, int w, int h, int id) { g_buttons.push_back({ { S(x), S(TOP + y), S(x + w), S(TOP + y + h) }, id }); };
    g_lines.clear();
    g_sizeBar = {};
    if (g_ribbon) {
        g_lines = { S(68), S(142), S(278), S(396), S(634) };
        add(12, 8, 46, 42, T_SELECT);
        add(12, 54, 46, 42, C_CROP);
        add(78, 10, 36, 38, C_ROTATE); add(114, 10, 18, 38, B_ROTATEMENU);
        add(78, 56, 36, 38, C_FLIPH);  add(114, 56, 18, 38, B_FLIPMENU);
        const int tools[] = { T_PENCIL, T_FILL, T_TEXT, T_ERASER, T_PICK, T_BRUSH };
        for (int i = 0; i < 6; i++) add(152 + i % 3 * 40, 10 + i / 3 * 46, 38, 38, tools[i]);
        for (int i = 0; i < SHAPES; i++) add(411 + i % 8 * 26, 12 + i / 8 * 27, 26, 26, SHAPE0 + i);
        add(646, 10, 38, 38, B_COLOR1);
        add(649, 52, 32, 32, B_COLOR2);
        for (int i = 0; i < 30; i++) add(692 + i % 10 * 24, 6 + i / 10 * 24, 24, 24, PALETTE0 + i);
        add(938, 24, 36, 36, B_WHEEL);
        g_sizeBar = { S(283), S(TOP + 10), S(392), S(TOP + 94) };
        g_buttons.push_back({ g_sizeBar, B_SIZEBAR });
    }
    g_buttons.push_back({ { rc.right - S(34), below - S(23), rc.right - S(6), below - S(3) }, B_RIBBON });
    int y = rc.bottom - S(32), x = rc.right;
    auto low = [&](int right, int w, int id) { RECT r{ x - S(right), y + S(3), x - S(right - w), rc.bottom - S(3) }; g_buttons.push_back({ r, id }); return r; };
    low(38, 30, C_ZOOMIN);
    g_zoomBar = low(168, 126, B_ZOOMBAR);
    low(202, 30, C_ZOOMOUT);
    low(282, 74, B_ZOOMMENU);
    low(320, 32, C_FIT);
    placeRecent();
}

static RECT buttonRect(int id) { for (auto& b : g_buttons) if (b.id == id) return b.r; return {}; }

static RECT sizeTrack() { return { g_sizeBar.left + S(10), g_sizeBar.top + S(34), g_sizeBar.right - S(10), g_sizeBar.top + S(62) }; }
static double sizePos(int v) { return log(v) / log(300.0); }
static double zoomPos(double z) { return log(z / 0.02) / log(64 / 0.02); }

static int hit(POINT p) {
    if (p.y < S(TOP)) {
        if (PtInRect(&g_newTab, p)) return B_NEWTAB;
        if (p.x >= g_tabsLeft && p.x < g_tabsRight) for (int i = 0; i < (int)g_docs.size(); i++) {
            RECT r = tabRect(i), x = closeRect(i);
            if (PtInRect(&r, p)) return (!g_veiled && PtInRect(&x, p) ? TABX0 : TAB0) + i;
        }
        return 0;
    }
    for (auto& b : g_buttons) if (PtInRect(&b.r, p)) return b.id;
    return 0;
}

static Gdiplus::Color gc(u32 c) { return Gdiplus::Color(c); }

static void drawIcon(Gdiplus::Graphics& g, int id, const RECT& r, bool dim) {
    using namespace Gdiplus;
    float k = g_dpi / 96.f, cx = (r.left + r.right) / 2.f, cy = (r.top + r.bottom) / 2.f;
    u32 ink = dim ? 0xFF707070 : 0xFFF0F0F0;
    Pen pen(gc(ink), 1.4f * k);
    pen.SetLineJoin(LineJoinRound);
    SolidBrush br(gc(ink)), blue(gc(0xFF4CC2FF));
    auto P = [&](float x, float y) { return PointF(cx + x * k, cy + y * k); };
    auto glyph = [&](const wchar_t* s, float size, const wchar_t* face = L"Segoe MDL2 Assets") {
        Font f(face, size * k, FontStyleRegular, UnitPixel);
        StringFormat sf;
        sf.SetAlignment(StringAlignmentCenter);
        sf.SetLineAlignment(StringAlignmentCenter);
        g.DrawString(s, -1, &f, RectF((float)r.left, (float)r.top + k, (float)(r.right - r.left), (float)(r.bottom - r.top)), &sf, &br);
    };
    if (id >= SHAPE0 && id < SHAPE0 + SHAPES) {
        int s = id - SHAPE0;
        float e = 7 * k;
        Pt a{ cx - e, cy - e }, b{ cx + e, cy + e };
        if (s == S_OVAL || s == S_HEART) { a.y += k * .5; b.y -= k * .5; }
        if (s == S_RECT || s == S_ROUND) { a.y += 2 * k; b.y -= 2 * k; }
        vector<vector<Pt>> lines;
        if (s == S_CURVE) {
            lines.emplace_back();
            for (int i = 0; i <= 24; i++) lines[0].push_back({ a.x + (b.x - a.x) * i / 24, cy - sin(i / 24. * 6.2832) * 5 * k });
        } else if (s == S_POLYGON) lines = { { { cx - 7. * k, cy + 7. * k }, { cx - 3. * k, cy - 6. * k }, { cx + 6. * k, cy - 6. * k }, { cx + 1. * k, cy + 1. * k }, { cx + 6. * k, cy + 7. * k }, { cx - 7. * k, cy + 7. * k } } };
        else lines = shapeLines(s, a, b);
        Pen thin(gc(ink), 1.2f * k);
        thin.SetLineJoin(LineJoinRound);
        for (auto& l : lines) {
            vector<PointF> q;
            for (auto& p : l) q.push_back({ (float)p.x, (float)p.y });
            g.DrawLines(&thin, q.data(), (INT)q.size());
        }
        return;
    }
    switch (id) {
    case T_SELECT: { REAL dash[] = { 2.4f, 1.8f }; pen.SetDashPattern(dash, 2); g.DrawRectangle(&pen, cx - 11 * k, cy - 9 * k, 22 * k, 18 * k); break; }
    case C_CROP: glyph(L"\xE7A8", 19); break;
    case C_ROTATE: glyph(L"\xE7AD", 17); break;
    case B_ROTATEMENU: case B_FLIPMENU: glyph(L"\xE70D", 8); break;
    case B_RIBBON: glyph(g_ribbon ? L"\xE70E" : L"\xE70D", 10); break;
    case C_FLIPH: {
        PointF a[] = { P(-2, -8), P(-2, 8), P(-10, 8) }, b[] = { P(2, -8), P(2, 8), P(10, 8) };
        g.FillPolygon(&blue, a, 3);
        g.DrawPolygon(&pen, b, 3);
        break;
    }
    case T_PENCIL: glyph(L"\xE70F", 18); break;
    case T_TEXT: glyph(L"A", 22, L"Segoe UI"); break;
    case T_PICK: glyph(L"\xEF3C", 18); break;
    case T_ERASER: {
        PointF a[] = { P(-9, 2), P(1, -8), P(9, 0), P(-1, 10) }, b[] = { P(-9, 2), P(-4, -3), P(4, 5), P(-1, 10) };
        SolidBrush pink(gc(0xFFF1948A));
        g.FillPolygon(&pink, b, 4);
        g.DrawPolygon(&pen, a, 4);
        g.DrawLine(&pen, P(-4, -3), P(4, 5));
        break;
    }
    case T_FILL: {
        PointF body[] = { P(-9, 1), P(-1, -7), P(7, 1), P(-1, 9) }, low[] = { P(-9, 1), P(7, 1), P(-1, 9) };
        g.FillPolygon(&blue, low, 3);
        g.DrawPolygon(&pen, body, 4);
        g.DrawLine(&pen, P(-1, -7), P(-5, -11));
        g.FillEllipse(&blue, cx + 7 * k, cy + 4 * k, 4 * k, 6 * k);
        break;
    }
    case T_BRUSH: {
        Pen handle(gc(ink), 3 * k);
        handle.SetStartCap(LineCapRound);
        g.DrawLine(&handle, P(8, -10), P(0, 0));
        GraphicsPath tip;
        tip.AddBezier(P(-3, -1), P(-9, 0), P(-6, 8), P(-11, 9));
        tip.AddBezier(P(-11, 9), P(-4, 12), P(4, 9), P(2, 3));
        tip.CloseFigure();
        g.FillPath(&blue, &tip);
        break;
    }
    case C_ZOOMIN: glyph(L"\xE710", 11); break;
    case C_ZOOMOUT: glyph(L"\xE738", 11); break;
    case C_FIT: glyph(L"\xE9A6", 14); break;
    }
}

static HFONT g_ui, g_uiSmall, g_glyph;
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
static void label(HDC dc, const wstring& s, RECT r, COLORREF c, UINT fmt) {
    SelectObject(dc, g_ui);
    SetTextColor(dc, c);
    SetBkMode(dc, TRANSPARENT);
    DrawTextW(dc, s.c_str(), (int)s.size(), &r, fmt | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
}
static void fill(HDC dc, const RECT& r, COLORREF c) { SetDCBrushColor(dc, c); FillRect(dc, &r, (HBRUSH)GetStockObject(DC_BRUSH)); }

static void roundRect(Gdiplus::Graphics& g, const RECT& r, float rad, u32 fillC, u32 lineC = 0) {
    using namespace Gdiplus;
    float x = (float)r.left, y = (float)r.top, w = (float)(r.right - r.left) - 1, h = (float)(r.bottom - r.top) - 1, d = rad * 2;
    GraphicsPath p;
    p.AddArc(x, y, d, d, 180, 90); p.AddArc(x + w - d, y, d, d, 270, 90); p.AddArc(x + w - d, y + h - d, d, d, 0, 90); p.AddArc(x, y + h - d, d, d, 90, 90);
    p.CloseFigure();
    SolidBrush b(gc(fillC));
    if (fillC) g.FillPath(&b, &p);
    Pen l(gc(lineC));
    if (lineC) g.DrawPath(&l, &p);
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

// What's behind the blur is always this, never the real drawing.
static const wchar_t* kFakeTabs[] = { L"Garden sketch", L"Drawing 4", L"Floor plan", L"Birthday card", L"Drawing 12" };

static void drawVeil(HDC dc, const RECT& r) {
    using namespace Gdiplus;
    static Canvas big;
    int w = r.right - r.left, h = r.bottom - r.top;
    if (w <= 0 || h <= 0) return;
    if (big.w != w || big.h != h || !big.dc) {
        big.size(w, h);
        const int k = 4;                 // blurring a quarter-size picture looks the same and costs far less
        Canvas c;
        c.size(w / k + 1, h / k + 1);
        fill(c.dc, { 0, 0, c.w, c.h }, RGB(51, 51, 51));
        {
            Graphics g(c.dc);
            g.SetSmoothingMode(SmoothingModeAntiAlias);
            const u32 cols[] = { 0xFFFFFFFF, 0xFF00A2E8, 0xFFFFC90E, 0xFF22B14C, 0xFFED1C24, 0xFFC8BFE7 };
            for (int i = 0; i < 6; i++) {
                Pen pen(gc(cols[i]), S(12 + i * 3 % 11) / (float)k);
                pen.SetStartCap(LineCapRound); pen.SetEndCap(LineCapRound); pen.SetLineJoin(LineJoinRound);
                vector<PointF> q;
                float cx = c.w * (.14f + .145f * i), cy = c.h * (i % 2 ? .66f : .32f), a = c.w * (.07f + .012f * (i % 3)), b = c.h * .17f;
                for (int t = 0; t < 60; t++) q.push_back({ cx + a * (float)sin(t * (.11 + i * .02) + i), cy + b * (float)cos(t * (.17 - i * .015) + i * 2) });
                g.DrawCurve(&pen, q.data(), (INT)q.size());
            }
        }
        GdiFlush();
        boxBlur(c, std::max(1, S(16) / k));
        stretchSmooth(c, big);
    }
    BitBlt(dc, r.left, r.top, w, h, big.dc, 0, 0, SRCCOPY);
    int pw = S(130), ph = S(36);
    if (h < ph * 2) return;
    RECT p{ (r.left + r.right - pw) / 2, (r.top + r.bottom - ph) / 2, 0, 0 };
    p.right = p.left + pw; p.bottom = p.top + ph;
    roundFill(dc, p, RGB(44, 44, 44), S(12));
    text(dc, g_ui, L"Click to show", p, RGB(255, 255, 255), DT_CENTER);
}

static void drawVeiledLabel(HDC dc, const RECT& r, int i, COLORREF bg) {
    int w = r.right - r.left, h = r.bottom - r.top;
    if (w <= 0 || h <= 0) return;
    Canvas tiny, big;
    tiny.size(w / 2 + 1, h / 2 + 1);
    big.size(w, h);
    fill(tiny.dc, { 0, 0, tiny.w, tiny.h }, bg);
    HFONT f = CreateFontW(-S(14) / 2, 0, 0, 0, 700, 0, 0, 0, DEFAULT_CHARSET, 0, 0, ANTIALIASED_QUALITY, 0, L"Segoe UI");
    text(tiny.dc, f, kFakeTabs[i % _countof(kFakeTabs)], { S(4) / 2, 0, tiny.w, tiny.h }, RGB(255, 255, 255));
    SelectObject(tiny.dc, GetStockObject(SYSTEM_FONT));
    DeleteObject(f);
    GdiFlush();
    boxBlur(tiny, std::max(1, S(4) / 2));
    stretchSmooth(tiny, big);
    BitBlt(dc, r.left, r.top, w, h, big.dc, 0, 0, SRCCOPY);
}

static void paintTabs(HDC dc) {
    const COLORREF title = RGB(28, 28, 28), panel = RGB(43, 43, 43), hover = RGB(62, 62, 62), line = RGB(70, 70, 70), ink = RGB(255, 255, 255), dimInk = RGB(165, 165, 165);
    RECT rc;
    GetClientRect(g_wnd, &rc);
    fill(dc, { 0, 0, rc.right, S(TOP) }, title);
    static HICON icon = (HICON)LoadImageW(GetModuleHandleW(nullptr), MAKEINTRESOURCEW(1), IMAGE_ICON, S(20), S(20), 0);
    DrawIconEx(dc, S(13), S(11), icon, S(20), S(20), 0, nullptr, DI_NORMAL);
    int saved = SaveDC(dc);
    IntersectClipRect(dc, g_tabsLeft - S(4), 0, g_tabsRight + S(4), S(TOP));
    for (int i = 0; i < (int)g_docs.size(); i++) {
        RECT r = tabRect(i);
        bool on = i == g_active, overX = g_hover == TABX0 + i, hot = overX || g_hover == TAB0 + i;
        COLORREF bg = on ? panel : hot ? hover : title;
        if (on || hot) roundFill(dc, { r.left, r.top, r.right, r.bottom + (on ? S(10) : -S(2)) }, bg, S(14));
        RECT lb{ r.left + S(12), r.top, r.right - S(on || hot ? 32 : 10), r.bottom - S(2) };
        if (g_veiled) { lb.right = r.right - S(14); drawVeiledLabel(dc, lb, i, bg); continue; }
        text(dc, g_ui, docTitle(*g_docs[i]), lb, on ? ink : dimInk);
        if (on || hot) {
            RECT x = closeRect(i);
            if (overX) roundFill(dc, x, on ? hover : line, S(6));
            text(dc, g_glyph, L"\xE711", x, ink, DT_CENTER);
        }
    }
    RestoreDC(dc, saved);
    if (g_hover == B_NEWTAB || g_recentWnd) roundFill(dc, g_newTab, hover, S(8));
    text(dc, g_glyph, L"\xE710", g_newTab, ink, DT_CENTER);
    const wchar_t* glyphs[] = { L"\xE921", IsZoomed(g_wnd) ? L"\xE923" : L"\xE922", L"\xE8BB" };
    const int codes[] = { HTMINBUTTON, HTMAXBUTTON, HTCLOSE };
    for (int i = 0; i < 3; i++) {
        RECT r{ rc.right - S(46) * (3 - i), 0, rc.right - S(46) * (2 - i), S(36) };
        if (g_capHot == codes[i]) fill(dc, r, i == 2 ? RGB(196, 43, 28) : hover);
        text(dc, g_glyph, glyphs[i], r, ink, DT_CENTER);
    }
}

static void paintBars(HDC dc) {
    paintTabs(dc);
    using namespace Gdiplus;
    RECT rc;
    GetClientRect(g_wnd, &rc);
    float k = g_dpi / 96.f;
    fill(dc, { 0, S(TOP), rc.right, g_view.top }, RGB(43, 43, 43));
    fill(dc, { 0, g_view.bottom, rc.right, rc.bottom }, RGB(32, 32, 32));
    fill(dc, { 0, g_view.top - 1, rc.right, g_view.top }, RGB(28, 28, 28));
    for (int x : g_lines) fill(dc, { x, S(TOP + 8), x + 1, S(TOP + 96) }, RGB(64, 64, 64));
    Graphics g(dc);
    g.SetSmoothingMode(SmoothingModeAntiAlias);
    g.SetTextRenderingHint(TextRenderingHintAntiAlias);
    if (g_ribbon) roundRect(g, { S(406), S(TOP + 8), S(624), S(TOP + 97) }, 5 * k, 0, 0xFF505050);
    bool sel = !IsRectEmpty(&g_sel);
    for (auto& b : g_buttons) {
        bool on = b.id == g_tool && g_tool != T_SHAPE, hot = b.id == g_hover;
        if (b.id == SHAPE0 + g_shape && g_tool == T_SHAPE) on = true;
        if (b.id >= PALETTE0 && b.id < PALETTE0 + 30) {
            int i = b.id - PALETTE0;
            bool has = i < 20 || i - 20 < (int)g_custom.size();
            float d = (hot && has ? 20 : 17) * k, x = (b.r.left + b.r.right - d) / 2, y = (b.r.top + b.r.bottom - d) / 2;
            SolidBrush f(gc(has ? bgra(i < 20 ? kPalette[i] : g_custom[i - 20]) : 0));
            Pen l(gc(0xFF808080));
            if (has) g.FillEllipse(&f, x, y, d, d);
            g.DrawEllipse(&l, x, y, d, d);
        } else if (b.id == B_COLOR1 || b.id == B_COLOR2) {
            int s = b.id - B_COLOR1;
            float w = (float)(b.r.right - b.r.left), in = 4 * k;
            SolidBrush f(gc(g_color[s]));
            Pen ring(gc(g_slot == s ? 0xFFE0E0E0 : 0xFF6A6A6A), (g_slot == s ? 1.8f : 1.f) * k);
            g.FillEllipse(&f, b.r.left + in, b.r.top + in, w - in * 2, w - in * 2);
            g.DrawEllipse(&ring, b.r.left + k, b.r.top + k, w - k * 2, w - k * 2);
        } else if (b.id == B_WHEEL) {
            float d = (hot ? 28 : 25) * k, x = (b.r.left + b.r.right - d) / 2, y = (b.r.top + b.r.bottom - d) / 2;
            for (int i = 0; i < 36; i++) {
                double h = i / 6.0, f = h - floor(h);
                int up = (int)(255 * f), dn = 255 - up, c[6][3] = { { 255, up, 0 }, { dn, 255, 0 }, { 0, 255, up }, { 0, dn, 255 }, { up, 0, 255 }, { 255, 0, dn } }, *q = c[(int)h % 6];
                SolidBrush s(Color((BYTE)q[0], (BYTE)q[1], (BYTE)q[2]));
                g.FillPie(&s, x, y, d, d, i * 10.f, 11.f);
            }
            GraphicsPath p;
            p.AddEllipse(x, y, d, d);
            PathGradientBrush w(&p);
            Color out(0, 255, 255, 255);
            int n = 1;
            w.SetCenterColor(Color(255, 255, 255, 255));
            w.SetSurroundColors(&out, &n);
            g.FillPath(&w, &p);
        } else if (b.id == B_SIZEBAR) {  // thin to thick, for whichever tool is on
            int* s = toolSize();
            RECT t = sizeTrack();
            float mid = (t.top + t.bottom) / 2.f, half = (t.bottom - t.top) / 2.f, x = t.left + (s ? (float)sizePos(*s) : 0) * (t.right - t.left);
            PointF wedge[] = { { (float)t.left, mid }, { (float)t.right, mid - half }, { (float)t.right, mid + half } };
            SolidBrush gray(gc(s ? 0xFF6E6E6E : 0xFF444444)), knob(gc(0xFF4CC2FF)), rim(gc(0xFF454545));
            g.FillPolygon(&gray, wedge, 3);
            if (s) {
                GraphicsState st = g.Save();
                g.SetClip(RectF((float)t.left - 1, (float)t.top, x - t.left + 1, (float)(t.bottom - t.top)));
                g.FillPolygon(&knob, wedge, 3);
                g.Restore(st);
                g.FillEllipse(&rim, x - 9 * k, mid - 9 * k, 18 * k, 18 * k);
                g.FillEllipse(&knob, x - 5 * k, mid - 5 * k, 10 * k, 10 * k);
                g.Flush();
                label(dc, std::to_wstring(*s) + L" px", { b.r.left, b.r.top + S(6), b.r.right, b.r.top + S(28) }, RGB(230, 230, 230), DT_CENTER);
            }
        } else if (b.id == B_ZOOMBAR) {
            float y = (b.r.top + b.r.bottom) / 2.f, x0 = b.r.left + 8 * k, x1 = b.r.right - 8 * k, x = x0 + (x1 - x0) * (float)zoomPos(g_zoom);
            Pen l(gc(0xFF8A8A8A), 3 * k);
            l.SetStartCap(LineCapRound); l.SetEndCap(LineCapRound);
            g.DrawLine(&l, x0, y, x1, y);
            SolidBrush o(gc(0xFF454545)), in(gc(0xFF4CC2FF));
            g.FillEllipse(&o, x - 8 * k, y - 8 * k, 16 * k, 16 * k);
            g.FillEllipse(&in, x - 4.5f * k, y - 4.5f * k, 9 * k, 9 * k);
        } else {
            bool dim = b.id == C_CROP && !sel;
            if (on) roundRect(g, b.r, 5 * k, 0xFF4A4A4A, 0xFF4CC2FF);
            else if (hot && !dim) roundRect(g, b.r, 5 * k, 0xFF3D3D3D);
            if (b.id == B_ZOOMMENU) {
                if (!hot) roundRect(g, b.r, 5 * k, 0xFF2D2D2D);
                g.Flush();
                wchar_t s[32];
                double z = g_zoom * 100;
                swprintf_s(s, z < 10 ? L"%.1f%%" : L"%.0f%%", z);
                label(dc, s, b.r, RGB(230, 230, 230), DT_CENTER);
            } else drawIcon(g, b.id, b.r, dim);
        }
    }
    g.Flush();
    if (g_ribbon) label(dc, L"Colors", { S(692), S(TOP + 80), S(932), S(TOP + 100) }, RGB(200, 200, 200), DT_CENTER);

    if (g_veiled) return;
    // status bar
    RECT s{ S(14), g_view.bottom, rc.right - S(330), rc.bottom };
    if (!g_toast.empty()) { label(dc, g_toast, s, RGB(255, 255, 255), DT_LEFT); return; }
    wstring a, b, c;
    if (PtInRect(&g_view, g_mouse)) { POINT p = toDocPx(g_mouse); a = std::to_wstring(p.x) + L", " + std::to_wstring(p.y) + L"px"; }
    if (sel) b = std::to_wstring(g_sel.right - g_sel.left) + L" \u00D7 " + std::to_wstring(g_sel.bottom - g_sel.top) + L"px";
    RECT all = contentBounds();
    c = std::to_wstring(all.right - all.left) + L" \u00D7 " + std::to_wstring(all.bottom - all.top) + L"px";
    const COLORREF ink = RGB(205, 205, 205);
    SelectObject(dc, g_ui);
    int x = S(14);
    const wchar_t* names[] = { L"", L"Selected ", L"Drawing " };
    const wstring* vals[] = { &a, &b, &c };
    for (int i = 0; i < 3; i++) {
        if (i) fill(dc, { x - S(10), s.top + S(8), x - S(9), s.bottom - S(8) }, RGB(64, 64, 64));
        if (!vals[i]->empty()) label(dc, names[i] + *vals[i], { x, s.top, std::min<LONG>(x + S(190), s.right), s.bottom }, ink, DT_LEFT);
        x += i ? S(170) : S(120);
    }
}

// ---------------------------------------------------------------- drawing the canvas

static struct { HDC dc = nullptr; HBITMAP bmp = nullptr; u32* px = nullptr; int w = 0, h = 0; } g_back;

static void backSize(int w, int h) {
    if (w == g_back.w && h == g_back.h) return;
    if (!g_back.dc) g_back.dc = CreateCompatibleDC(nullptr);
    BITMAPINFO bi{};
    bi.bmiHeader = { sizeof(BITMAPINFOHEADER), w, -h, 1, 32, BI_RGB };
    HBITMAP b = CreateDIBSection(g_back.dc, &bi, DIB_RGB_COLORS, (void**)&g_back.px, nullptr, 0);
    SelectObject(g_back.dc, b);
    if (g_back.bmp) DeleteObject(g_back.bmp);
    g_back.bmp = b; g_back.w = w; g_back.h = h;
}

static u32 avg4(u32 a, u32 b, u32 c, u32 d) {
    u32 rb = ((a & 0xFF00FF) + (b & 0xFF00FF) + (c & 0xFF00FF) + (d & 0xFF00FF) + 0x20002) >> 2 & 0xFF00FF;
    u32 ag = (((a >> 8) & 0xFF00FF) + ((b >> 8) & 0xFF00FF) + ((c >> 8) & 0xFF00FF) + ((d >> 8) & 0xFF00FF) + 0x20002) >> 2 & 0xFF00FF;
    return rb | ag << 8;
}
static int mipAt(int level) { int at = 0; for (int l = 0, n = TS; l < level; l++, n /= 2) at += n * n; return at; }

static void makeMips(Tile& t) {
    if (!t.mipsOld) return;
    t.mipsOld = false;
    u32* s = t.px;
    for (int n = TS; n > 1; n /= 2) {
        u32* d = s + n * n;
        for (int y = 0; y < n / 2; y++) for (int x = 0; x < n / 2; x++) {
            const u32* p = s + y * 2 * n + x * 2;
            d[y * n / 2 + x] = avg4(p[0], p[1], p[n], p[n + 1]);
        }
        s = d;
    }
}

static void renderCanvas(RECT r) {       // r is in window pixels, inside g_view
    if (!IntersectRect(&r, &r, &g_view)) return;
    int level = 0;
    while (level < 8 && g_zoom * (1 << (level + 1)) <= 1.0001) level++;
    bool small_ = g_zoom < 0.9999;
    int side = TS >> level, shift = 8 - level, at = mipAt(level);
    double step = 1 / g_zoom / (1 << level);         // one screen pixel, in pixels of this level
    double ox = g_ox / (1 << level), oy = g_oy / (1 << level);
    int w = r.right - r.left;
    // Where every screen column and row samples from. Zoomed out, each takes two to stay smooth.
    int per = small_ ? 2 : 1;
    vector<int> cols((size_t)w * per), rows((size_t)(r.bottom - r.top) * per);
    for (int i = 0; i < (int)cols.size(); i++) cols[i] = (int)std::floor(ox + (r.left - g_view.left + (i + .5) / per) * step);
    for (int i = 0; i < (int)rows.size(); i++) rows[i] = (int)std::floor(oy + (r.top - g_view.top + (i + .5) / per) * step);
    int tx0 = cols.front() >> shift, tx1 = cols.back() >> shift, ty0 = rows.front() >> shift, ty1 = rows.back() >> shift, tw = tx1 - tx0 + 1;
    vector<Tile*> grid((size_t)tw * (ty1 - ty0 + 1));
    vector<Tile*> stale;
    auto use = [&](int tx, int ty, Tile* t) { grid[(size_t)(ty - ty0) * tw + (tx - tx0)] = t; if (level && t && t->mipsOld) stale.push_back(t); };
    if (grid.size() < g_tiles.size()) { for (int y = ty0; y <= ty1; y++) for (int x = tx0; x <= tx1; x++) use(x, y, tileAt(x, y)); }
    else for (auto& kv : g_tiles) { int x = keyX(kv.first), y = keyY(kv.first); if (x >= tx0 && x <= tx1 && y >= ty0 && y <= ty1) use(x, y, kv.second.get()); }
    concurrency::parallel_for(size_t(0), stale.size(), [&](size_t i) { makeMips(*stale[i]); });

    const Float& f = g_float;
    int bands = std::max(1, int(r.bottom - r.top) / 48);
    concurrency::parallel_for(0, bands, [&](int band) {
        int y0 = r.top + (r.bottom - r.top) * band / bands, y1 = r.top + (r.bottom - r.top) * (band + 1) / bands;
        vector<u32> two(small_ ? cols.size() * 2 : 0);
        int last = INT_MIN;
        auto sample = [&](u32* o, int docY) {        // one row, straight from the tiles
            Tile** g = &grid[(size_t)((docY >> shift) - ty0) * tw];
            int row = (docY & (side - 1)) * side + at, n = (int)cols.size();
            for (int i = 0; i < n;) {
                int tx = cols[i] >> shift, end = i + 1;
                Tile* t = g[tx - tx0];
                if (!t) { while (end < n && cols[end] >> shift == tx) end++; std::fill(o + i, o + end, 0); i = end; continue; }
                const u32* s = t->px + row;
                for (; i < n && cols[i] >> shift == tx; i++) o[i] = s[cols[i] & (side - 1)];
            }
        };
        for (int y = y0; y < y1; y++) {
            u32* o = g_back.px + (size_t)y * g_back.w + r.left;
            int iy = y - r.top;
            if (small_) {
                u32 *a = two.data(), *b = a + cols.size();
                sample(a, rows[(size_t)iy * 2]);
                sample(b, rows[(size_t)iy * 2 + 1]);
                for (int x = 0; x < w; x++) o[x] = avg4(a[x * 2], a[x * 2 + 1], b[x * 2], b[x * 2 + 1]);
            } else if (rows[iy] == last) { memcpy(o, o - g_back.w, w * 4); continue; }   // same canvas row as above
            else sample(o, last = rows[iy]);
            if (f.on) {
                int fy = (int)std::floor(g_oy + (y - g_view.top + .5) / g_zoom) - f.y;
                if (fy >= 0 && fy < f.h) for (int x = 0; x < w; x++) {
                    int fx = (int)std::floor(g_ox + (r.left - g_view.left + x + .5) / g_zoom) - f.x;
                    if (fx >= 0 && fx < f.w) o[x] = over(f.px[(size_t)fy * f.w + fx], o[x]);
                }
            }
            for (int x = 0; x < w; x++) o[x] = o[x] ? over(o[x], kPaper) : kPaper;
        }
    });

    if (g_zoom >= 8) {                   // a faint grid between the pixels
        auto edge = [&](u32& p) { p = mix(p, ((p >> 8) & 255) > 140 ? 0xFF000000 : 0xFFFFFFFF, 26); };
        for (int dx = (int)std::floor(g_ox); ; dx++) {
            int x = g_view.left + (int)std::ceil((dx - g_ox) * g_zoom - .5);
            if (x >= r.right) break;
            if (x >= r.left) for (int y = r.top; y < r.bottom; y++) edge(g_back.px[(size_t)y * g_back.w + x]);
        }
        for (int dy = (int)std::floor(g_oy); ; dy++) {
            int y = g_view.top + (int)std::ceil((dy - g_oy) * g_zoom - .5);
            if (y >= r.bottom) break;
            if (y >= r.top) for (int x = r.left; x < r.right; x++) edge(g_back.px[(size_t)y * g_back.w + x]);
        }
    }
}

static double brushRing() { int* s = toolSize(); return s && (g_tool == T_BRUSH || g_tool == T_ERASER || g_tool == T_SHAPE) ? *s * g_zoom : 0; }

static void paintOverlays(HDC dc) {
    using namespace Gdiplus;
    int saved = SaveDC(dc);
    IntersectClipRect(dc, g_view.left, g_view.top, g_view.right, g_view.bottom);
    float k = g_dpi / 96.f;
    {
        Graphics g(dc);
        auto box = [&](const RECT& d) {
            float x = (float)std::clamp((d.left - g_ox) * g_zoom + g_view.left, -20000., 20000.), y = (float)std::clamp((d.top - g_oy) * g_zoom + g_view.top, -20000., 20000.);
            float x1 = (float)std::clamp((d.right - g_ox) * g_zoom + g_view.left, -20000., 20000.), y1 = (float)std::clamp((d.bottom - g_oy) * g_zoom + g_view.top, -20000., 20000.);
            Pen black(gc(0xFF000000), k), white(gc(0xFFFFFFFF), k);
            REAL dash[] = { 4, 4 };
            white.SetDashPattern(dash, 2);
            g.DrawRectangle(&black, x, y, x1 - x, y1 - y);
            g.DrawRectangle(&white, x, y, x1 - x, y1 - y);
        };
        if (g_texting) {
            box(floatRect());
            size_t nl = g_text.rfind(L'\n');
            wstring line = nl == wstring::npos ? g_text : g_text.substr(nl + 1);
            HFONT font = textFont();
            HDC m = CreateCompatibleDC(nullptr);
            HGDIOBJ o = SelectObject(m, font);
            SIZE sz{};
            GetTextExtentPoint32W(m, line.c_str(), (int)line.size(), &sz);
            TEXTMETRICW tm;
            GetTextMetricsW(m, &tm);
            SelectObject(m, o);
            DeleteObject(font);
            DeleteDC(m);
            float x = (float)((g_float.x + textPad() + sz.cx - g_ox) * g_zoom + g_view.left), y1 = (float)((g_float.y + g_float.h - g_oy) * g_zoom + g_view.top);
            Pen caret(gc(0xFFFFFFFF), 1.5f * k);
            g.DrawLine(&caret, x, y1 - (float)(tm.tmHeight * g_zoom), x, y1);
        } else if (!IsRectEmpty(&g_sel)) box(g_sel);
        g.SetSmoothingMode(SmoothingModeAntiAlias);
        if (g_tool == T_PENCIL && g_sizePencil * g_zoom > 5 && PtInRect(&g_view, g_mouse) && g_drag != D_PAN && !g_space) {
            POINT c = toDocPx(g_mouse);
            float x = (float)((c.x - g_sizePencil / 2 - g_ox) * g_zoom + g_view.left), y = (float)((c.y - g_sizePencil / 2 - g_oy) * g_zoom + g_view.top), d = (float)(g_sizePencil * g_zoom);
            Pen a(gc(0xA0000000), 1), b(gc(0xD0FFFFFF), 1);
            g.DrawRectangle(&a, x - 1, y - 1, d + 2, d + 2);
            g.DrawRectangle(&b, x, y, d, d);
        }
        double ring = brushRing();
        if (ring > 5 && PtInRect(&g_view, g_mouse) && g_drag != D_PAN && !g_space) {
            float d = (float)ring;
            Pen a(gc(0xA0000000), 1), b(gc(0xD0FFFFFF), 1);
            g.DrawEllipse(&a, g_mouse.x - d / 2 - 1, g_mouse.y - d / 2 - 1, d + 2, d + 2);
            g.DrawEllipse(&b, g_mouse.x - d / 2, g_mouse.y - d / 2, d, d);
        }
    }
    RestoreDC(dc, saved);
}

static void paint(HDC dc, const RECT& dirty) {
    RECT rc, c;
    GetClientRect(g_wnd, &rc);
    if (rc.right <= 0 || rc.bottom <= 0) return;
    backSize(rc.right, rc.bottom);
    SelectClipRgn(g_back.dc, nullptr);
    IntersectClipRect(g_back.dc, dirty.left, dirty.top, dirty.right, dirty.bottom);
    if (IntersectRect(&c, &dirty, &g_view)) { GdiFlush(); if (g_veiled) drawVeil(g_back.dc, g_view); else { renderCanvas(c); paintOverlays(g_back.dc); } }
    if (dirty.top < g_view.top || dirty.bottom > g_view.bottom) paintBars(g_back.dc);
    BitBlt(dc, dirty.left, dirty.top, dirty.right - dirty.left, dirty.bottom - dirty.top, g_back.dc, dirty.left, dirty.top, SRCCOPY);
}

// ---------------------------------------------------------------- recent box

static HBRUSH g_editBrush;
static wstring boxText(HWND e) {
    wstring s(GetWindowTextLengthW(e) + 1, 0);
    s.resize(GetWindowTextW(e, s.data(), (int)s.size()));
    return s;
}

// Opened by +. It sits in the middle of the canvas and stays until you pick something, click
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
    const RECT& t = g_view;
    int tw = t.right - t.left, th = t.bottom - t.top;
    int w = std::min(S(520), tw - S(24)), rows = std::max(1, std::min(std::clamp((int)g_recent.size(), 1, 12), (th - S(kRecTop + 24)) / S(kRecRow)));
    int h = S(kRecTop + 8) + rows * S(kRecRow);
    SetWindowPos(g_recentWnd, HWND_TOP, t.left + (tw - w) / 2, t.top + (th - h) / 2, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    SetWindowRgn(g_recentWnd, CreateRoundRectRgn(0, 0, w + 1, h + 1, S(14), S(14)), TRUE);
    SetWindowPos(g_recEdit, nullptr, S(20), S(60), w - S(28 + 100), S(20), SWP_NOZORDER | SWP_NOACTIVATE);
    scrollRecent(0);
}

static void closeRecent() {
    HWND w = g_recentWnd;
    if (!w) return;
    g_recentWnd = nullptr;
    g_recDrag = false;
    if (GetFocus() == g_recEdit) SetFocus(g_wnd);
    g_recEdit = nullptr;
    DestroyWindow(w);
    invalidateBars();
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
    invalidateBars();
}

static void pickRecent(int row) {
    if (row < -1 || row >= (int)g_recShown.size()) return;
    wstring p = row < 0 ? L"" : g_recent[g_recShown[row]].path;
    closeRecent();
    if (p.empty()) newTab(); else openPath(p);
}

static void paintRecent(HDC dc, const RECT& rc) {
    fill(dc, rc, RGB(44, 44, 44));
    SelectObject(dc, GetStockObject(NULL_BRUSH));
    SelectObject(dc, GetStockObject(DC_PEN));
    SetDCPenColor(dc, RGB(90, 90, 90));
    RoundRect(dc, 0, 0, rc.right, rc.bottom, S(14), S(14));

    RECT nt{ S(8), S(8), rc.right - S(8), S(46) };
    if (g_recSel < 0) roundFill(dc, nt, RGB(62, 62, 62), S(8));
    text(dc, g_glyph, L"\xE710", { nt.left + S(8), nt.top, nt.left + S(32), nt.bottom }, RGB(255, 255, 255), DT_CENTER);
    text(dc, g_ui, L"New drawing", { nt.left + S(38), nt.top, nt.right, nt.bottom }, RGB(255, 255, 255));
    RECT box{ S(8), S(52), rc.right - S(8), S(88) };
    roundFill(dc, box, GetFocus() == g_recEdit ? RGB(76, 194, 255) : RGB(60, 60, 60), S(8));
    RECT in = box;
    InflateRect(&in, -S(1), -S(1));
    roundFill(dc, in, RGB(39, 39, 39), S(7));
    text(dc, g_uiSmall, std::to_wstring(g_recShown.size()) + (g_recShown.size() == 1 ? L" drawing" : L" drawings"), { box.right - S(100), box.top, box.right - S(12), box.bottom }, RGB(165, 165, 165), DT_RIGHT);

    int vis = recVisible(), n = (int)g_recShown.size();
    if (!n) text(dc, g_ui, g_recent.empty() ? L"Nothing opened yet" : L"No matches", { S(20), S(kRecTop), rc.right, S(kRecTop + kRecRow) }, RGB(165, 165, 165));
    bool bar = n > vis;
    for (int k = 0; k < vis && k + g_recScroll < n; k++) {
        int i = k + g_recScroll;
        auto& e = g_recent[g_recShown[i]];
        RECT r{ S(8), S(kRecTop) + k * S(kRecRow), rc.right - S(bar ? 22 : 8), S(kRecTop) + (k + 1) * S(kRecRow) };
        if (i == g_recSel) roundFill(dc, r, RGB(62, 62, 62), S(8));
        text(dc, g_ui, e.title, { r.left + S(12), r.top + S(4), r.right - S(8), r.top + S(24) }, RGB(255, 255, 255));
        RECT pr{ r.left + S(12), r.top + S(22), r.right - S(8), r.bottom - S(4) };
        SelectObject(dc, g_uiSmall);
        SetTextColor(dc, RGB(165, 165, 165));
        wstring d = dirName(e.path);
        DrawTextW(dc, d.c_str(), -1, &pr, DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_PATH_ELLIPSIS);
    }
    if (bar) {
        int track = vis * S(kRecRow), th = std::max(S(28), track * vis / n), y = S(kRecTop) + int((long long)(track - th) * g_recScroll / (n - vis));
        roundFill(dc, { rc.right - S(17), y, rc.right - S(8), y + th }, RGB(165, 165, 165), S(8));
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
        SetTextColor((HDC)w, RGB(255, 255, 255));
        SetBkColor((HDC)w, RGB(39, 39, 39));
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
        return m.hwnd == g_wnd && hit({ GET_X_LPARAM(m.lParam), GET_Y_LPARAM(m.lParam) }) == B_NEWTAB;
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

static wstring itemPath(IShellItem* it) {
    wstring s;
    PWSTR p = nullptr;
    if (it && SUCCEEDED(it->GetDisplayName(SIGDN_FILESYSPATH, &p))) { s = p; CoTaskMemFree(p); }
    return s;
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
    if (i == g_active) { settle(); saveDrawing(); }      // a new drawing has no folder until it's saved
    wstring path = g_docs[i]->path;
    if (rightClickMenu(L"Open folder containing file", !path.empty())) showInFolder(path);
}

// Where new drawings are saved from now on. Drawings that already exist stay where they are.
static void changeFolder() {
    ComPtr<IFileOpenDialog> d;
    CoCreateInstance(CLSID_FileOpenDialog, nullptr, CLSCTX_INPROC_SERVER, IID_PPV_ARGS(&d));
    if (!d) return;
    FILEOPENDIALOGOPTIONS o;
    d->GetOptions(&o);
    d->SetOptions(o | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM | FOS_DONTADDTORECENT);
    d->SetTitle(L"Save new drawings in");
    ComPtr<IShellItem> it;
    if (SUCCEEDED(SHCreateItemFromParsingName(g_folder.c_str(), nullptr, IID_PPV_ARGS(&it)))) d->SetFolder(it.Get());
    it.Reset();
    if (d->Show(g_wnd) != S_OK || FAILED(d->GetResult(&it))) return;
    wstring path = itemPath(it.Get());
    if (path.empty()) return;
    g_folder = path;
    saveSession();
    toast(L"New drawings will be saved in " + path);
}

// ---------------------------------------------------------------- commands

static void setZoom(double z, POINT about) {
    Pt d = toDoc(about);
    g_zoom = std::clamp(z, 0.02, 64.0);
    if (fabs(g_zoom - 1) < 0.02) g_zoom = 1;
    g_ox = d.x - (about.x - g_view.left) / g_zoom;
    g_oy = d.y - (about.y - g_view.top) / g_zoom;
    if (g_zoom >= 1) { g_ox = std::round(g_ox * g_zoom) / g_zoom; g_oy = std::round(g_oy * g_zoom) / g_zoom; }
    invalidateCanvas();
    invalidateBars();
}
static POINT middle() { return { (g_view.left + g_view.right) / 2, (g_view.top + g_view.bottom) / 2 }; }
static double nextZoom(bool in) {
    static const double z[] = { .02, .03, .05, .08, .125, .17, .25, .33, .5, .67, 1, 1.5, 2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64 };
    if (in) { for (double v : z) if (v > g_zoom * 1.01) return v; return 64; }
    for (int i = _countof(z); i--;) if (z[i] < g_zoom * .99) return z[i];
    return .02;
}

static void fit() {                      // the selection, or the whole drawing
    RECT r = IsRectEmpty(&g_sel) ? contentBounds() : g_sel;
    double vw = g_view.right - g_view.left, vh = g_view.bottom - g_view.top;
    if (IsRectEmpty(&r)) { g_zoom = 1; g_ox = g_oy = 0; }
    else {
        g_zoom = std::clamp(std::min((vw - S(120)) / (r.right - r.left), (vh - S(40)) / (r.bottom - r.top)), .02, 64.);
        g_ox = (r.left + r.right) / 2.0 - vw / 2 / g_zoom;
        g_oy = (r.top + r.bottom) / 2.0 - vh / 2 / g_zoom;
    }
    invalidateCanvas();
    invalidateBars();
}

static int popup(std::initializer_list<std::pair<int, const wchar_t*>> items, int under) {
    static bool dark = false;
    if (!dark) {                         // undocumented, but the only way to get a dark system menu
        dark = true;
        HMODULE ux = LoadLibraryExW(L"uxtheme.dll", nullptr, LOAD_LIBRARY_SEARCH_SYSTEM32);
        auto setMode = ux ? (int(WINAPI*)(int))GetProcAddress(ux, MAKEINTRESOURCEA(135)) : nullptr;
        if (setMode) setMode(2);
    }
    HMENU m = CreatePopupMenu();
    for (auto& i : items) AppendMenuW(m, MF_STRING, i.first, i.second);
    RECT r = buttonRect(under);
    POINT p{ r.left, under == B_ZOOMMENU ? r.top : r.bottom };
    ClientToScreen(g_wnd, &p);
    int id = TrackPopupMenu(m, TPM_RETURNCMD | (under == B_ZOOMMENU ? TPM_BOTTOMALIGN : 0), p.x, p.y, 0, g_wnd, nullptr);
    DestroyMenu(m);
    return id;
}

static void setTool(int t) {
    if (t == g_tool && t != T_SHAPE) return;
    dropText();
    finishPoly();
    if (t != T_SELECT) deselect();
    if (g_tool != T_PICK) g_lastTool = g_tool;
    g_tool = t;
    invalidateCanvas();
    invalidateBars();
}

static void setColor(int slot, u32 c) {
    g_color[slot] = c;
    if (g_texting && slot == 0) { g_textColor = c; layoutText(); }
    invalidateBars();
}

static void setSize(int v) {
    int* s = toolSize();
    if (!s) return;
    *s = std::clamp(v, g_tool == T_TEXT ? 8 : 1, 300);
    if (g_texting) layoutText();
    invalidateCanvas();
    invalidateBars();
}

static void pickCustom() {
    COLORREF cust[16];
    for (int i = 0; i < 16; i++) cust[i] = i < (int)g_custom.size() ? g_custom[i] : RGB(255, 255, 255);
    u32 c = g_color[g_slot];
    CHOOSECOLORW cc{ sizeof cc };
    cc.hwndOwner = g_wnd;
    cc.rgbResult = RGB(c >> 16 & 255, c >> 8 & 255, c & 255);
    cc.lpCustColors = cust;
    cc.Flags = CC_RGBINIT | CC_FULLOPEN;
    if (!ChooseColorW(&cc)) return;
    auto it = std::find(g_custom.begin(), g_custom.end(), cc.rgbResult);
    if (it != g_custom.end()) g_custom.erase(it);
    g_custom.insert(g_custom.begin(), cc.rgbResult);
    if (g_custom.size() > 10) g_custom.resize(10);
    setColor(g_slot, bgra(cc.rgbResult));
}

static void run(int id) {
    if (g_drag != D_NONE || g_veiled) return;
    if (id >= SETSIZE0) { setSize(id - SETSIZE0); return; }
    if (id >= PALETTE0) {
        int i = id - PALETTE0;
        if (i < 20) setColor(g_slot, bgra(kPalette[i]));
        else if (i - 20 < (int)g_custom.size()) setColor(g_slot, bgra(g_custom[i - 20]));
        return;
    }
    if (id >= SHAPE0) { setTool(T_SHAPE); g_shape = id - SHAPE0; invalidateBars(); return; }
    if (id >= T_SELECT && id <= T_BRUSH) { setTool(id); return; }
    switch (id) {
    case C_CROP: crop(); break;
    case C_ROTATE: case C_ROTATELEFT: case C_ROTATE180: case C_FLIPH: case C_FLIPV: turn(id); break;
    case B_ROTATEMENU: if (int c = popup({ { C_ROTATE, L"Rotate right 90\u00B0" }, { C_ROTATELEFT, L"Rotate left 90\u00B0" }, { C_ROTATE180, L"Rotate 180\u00B0" } }, id)) turn(c); break;
    case B_FLIPMENU: if (int c = popup({ { C_FLIPH, L"Flip horizontal" }, { C_FLIPV, L"Flip vertical" } }, id)) turn(c); break;
    case C_UNDO: undo(false); break;
    case C_REDO: undo(true); break;
    case C_NEW: newTab(); break;
    case B_NEWTAB: openRecent(); break;
    case B_RIBBON: {                     // the drawing stays where it is on the screen
        int was = g_view.top;
        g_ribbon = !g_ribbon;
        layout();
        g_oy += (g_view.top - was) / g_zoom;
        InvalidateRect(g_wnd, nullptr, FALSE);
        saveSettings();
        break;
    }
    case C_CLOSETAB: closeTab(g_active); break;
    case C_NEXTTAB: activate((g_active + 1) % (int)g_docs.size()); break;
    case C_PREVTAB: activate((g_active - 1 + (int)g_docs.size()) % (int)g_docs.size()); break;
    case C_SAVENOW: saveDrawing(); saveSession(); break;
    case C_OPEN: { wstring p = dialog(false); if (!p.empty()) openPath(p); break; }
    case C_SAVE: savePicture(); break;
    case C_COPY: copy(); break;
    case C_PASTE: paste(); break;
    case C_CUT: copy(); [[fallthrough]];
    case C_DELETE:
        if (g_float.on) { g_float = {}; g_sel = {}; endOp(); }
        else if (!IsRectEmpty(&g_sel)) { beginOp(); clearArea(g_sel); endOp(); g_sel = {}; }
        invalidateCanvas();
        invalidateBars();
        break;
    case C_SELALL: settle(); setTool(T_SELECT); g_sel = contentBounds(); invalidateCanvas(); invalidateBars(); break;
    case C_ESC: if (g_texting) dropText(); else if (g_polyOpen) finishPoly(true); else deselect(); break;
    case C_ZOOMIN: setZoom(nextZoom(true), middle()); break;
    case C_ZOOMOUT: setZoom(nextZoom(false), middle()); break;
    case C_ZOOM100: setZoom(1, middle()); break;
    case C_FIT: fit(); break;
    case B_ZOOMMENU: {
        int c = popup({ { 6400, L"6400%" }, { 3200, L"3200%" }, { 1600, L"1600%" }, { 800, L"800%" }, { 400, L"400%" }, { 200, L"200%" }, { 100, L"100%" }, { 50, L"50%" }, { 25, L"25%" }, { 10, L"10%" }, { 5, L"5%" } }, id);
        if (c) setZoom(c / 100.0, middle());
        break;
    }
    case B_COLOR1: case B_COLOR2: g_slot = id - B_COLOR1; invalidateBars(); break;
    case B_WHEEL: pickCustom(); break;
    }
}

// ---------------------------------------------------------------- mouse

static void dragZoomBar(POINT p) {
    double x0 = g_zoomBar.left + S(8), x1 = g_zoomBar.right - S(8), t = std::clamp((p.x - x0) / (x1 - x0), 0., 1.);
    double z = 0.02 * pow(64 / 0.02, t);
    if (fabs(zoomPos(1) - t) < .025) z = 1;
    setZoom(z, middle());
}
static void dragSizeBar(POINT p) {
    RECT t = sizeTrack();
    setSize((int)std::round(pow(300.0, std::clamp((p.x - t.left) / (double)(t.right - t.left), 0., 1.))));
}

static u32 strokeColor() { return g_tool == T_ERASER ? 0 : g_color[g_dragSlot]; }

static void strokeTo(Pt p, bool last) {
    if (g_tool == T_PENCIL) {
        pixelLine((int)std::floor(g_p1.x), (int)std::floor(g_p1.y), (int)std::floor(p.x), (int)std::floor(p.y), *toolSize(), strokeColor());
        g_p1 = p;
        return;
    }
    // Curve through the middles of the mouse's steps, which rounds off its corners.
    double r = *toolSize() / 2.0;
    Pt m = last ? p : Pt{ (g_p1.x + p.x) / 2, (g_p1.y + p.y) / 2 }, from = g_p0;
    int n = std::clamp((int)(std::hypot(m.x - from.x, m.y - from.y) / 3), 1, 24);
    for (int i = 1; i <= n; i++) {
        double t = (double)i / n, s = 1 - t;
        Pt q{ s * s * g_p0.x + 2 * s * t * g_p1.x + t * t * m.x, s * s * g_p0.y + 2 * s * t * g_p1.y + t * t * m.y };
        capsule(from, q, r, strokeColor());
        from = q;
    }
    g_p0 = m;
    g_p1 = p;
}

static int g_tabDrag = -1;

static void mouseDown(POINT p, int slot) {
    if (g_drag != D_NONE) return;
    int id = hit(p);
    if (g_veiled) { g_press = !slot && PtInRect(&g_view, p) ? -1 : 0; return; }
    if (id >= TAB0 && id < TABX0 && !slot) { activate(id - TAB0); g_tabDrag = g_active; g_dragFrom = p; SetCapture(g_wnd); return; }
    if (slot && id && id < PALETTE0) return;
    if (id == B_ZOOMBAR || id == B_SIZEBAR) {
        g_drag = id == B_ZOOMBAR ? D_ZOOMBAR : D_SIZEBAR;
        SetCapture(g_wnd);
        if (id == B_ZOOMBAR) dragZoomBar(p); else dragSizeBar(p);
        return;
    }
    if (id) {
        g_press = id;
        if (slot && id >= PALETTE0 && id < PALETTE0 + 30) { int was = g_slot; g_slot = 1; run(id); g_slot = was; g_press = 0; invalidateBars(); }
        return;
    }
    if (!PtInRect(&g_view, p)) return;
    g_dragSlot = slot;
    g_dragFrom = p;
    Pt d = toDoc(p);
    POINT dp = toDocPx(p);
    if (g_space) { g_drag = D_PAN; g_panX = g_ox; g_panY = g_oy; SetCapture(g_wnd); return; }
    switch (g_tool) {
    case T_PENCIL: case T_BRUSH: case T_ERASER:
        beginOp();
        g_p0 = g_p1 = d;
        g_drag = D_DRAW;
        if (g_tool == T_PENCIL) pixelLine(dp.x, dp.y, dp.x, dp.y, *toolSize(), strokeColor());
        else capsule(d, d, *toolSize() / 2.0, strokeColor());
        break;
    case T_FILL: floodFill(dp.x, dp.y, g_color[slot]); return;
    case T_PICK: setColor(slot, onPaper(getPixel(dp.x, dp.y))); setTool(g_lastTool); return;
    case T_TEXT:
        if (g_texting) { RECT r = floatRect(); if (PtInRect(&r, dp)) return; dropText(); return; }
        startText(dp);
        return;
    case T_SHAPE:
        if (g_polyOpen) { g_poly.push_back(d); drawLines({ g_shape == S_CURVE ? curveLine() : g_poly }); }
        else { beginOp(); g_poly = { d, d }; }
        g_drag = D_SHAPE;
        break;
    case T_SELECT:
        if (!IsRectEmpty(&g_sel) && PtInRect(&g_sel, dp)) {
            if (!lift()) return;
            g_drag = D_MOVE;
            g_panX = g_float.x; g_panY = g_float.y;
        } else { deselect(); g_drag = D_SELECT; }
        break;
    }
    SetCapture(g_wnd);
}

static void mouseDrag(POINT p) {
    Pt d = toDoc(p);
    bool shift = GetKeyState(VK_SHIFT) < 0;
    switch (g_drag) {
    case D_DRAW: strokeTo(d, false); break;
    case D_PAN:
        g_ox = g_panX - (p.x - g_dragFrom.x) / g_zoom;
        g_oy = g_panY - (p.y - g_dragFrom.y) / g_zoom;
        invalidateCanvas();
        break;
    case D_SHAPE:
        if (g_polyOpen || g_shape == S_CURVE || g_shape == S_POLYGON) {
            size_t n = g_poly.size();
            bool bend = g_shape == S_CURVE && n > 2;
            g_poly.back() = shift && !bend ? constrain(g_poly[n - 2], d, g_shape) : d;
            drawLines({ g_shape == S_CURVE ? curveLine() : g_poly });
        } else {
            g_poly[1] = shift ? constrain(g_poly[0], d, g_shape) : d;
            drawLines(shapeLines(g_shape, g_poly[0], g_poly[1]));
        }
        break;
    case D_SELECT: {
        POINT a = toDocPx(g_dragFrom), b = toDocPx(p);
        g_sel = { std::min(a.x, b.x), std::min(a.y, b.y), std::max(a.x, b.x) + 1, std::max(a.y, b.y) + 1 };
        if (abs(p.x - g_dragFrom.x) < 3 && abs(p.y - g_dragFrom.y) < 3) g_sel = {};
        invalidateCanvas();
        break;
    }
    case D_MOVE:
        g_float.x = (int)g_panX + (int)std::round((p.x - g_dragFrom.x) / g_zoom);
        g_float.y = (int)g_panY + (int)std::round((p.y - g_dragFrom.y) / g_zoom);
        g_sel = floatRect();
        invalidateCanvas();
        break;
    case D_ZOOMBAR: dragZoomBar(p); break;
    case D_SIZEBAR: dragSizeBar(p); break;
    default: break;
    }
}

static void endDrag(POINT p, bool cancelled) {
    Drag was = g_drag;
    if (was == D_NONE) return;
    if (was == D_DRAW && !cancelled) strokeTo(toDoc(p), true);
    g_drag = D_NONE;
    if (GetCapture() == g_wnd) ReleaseCapture();
    if (was == D_DRAW) endOp();
    if (was == D_SHAPE) {
        bool moved = abs(p.x - g_dragFrom.x) > 2 || abs(p.y - g_dragFrom.y) > 2;
        if (g_shape == S_CURVE) {
            if (!g_polyOpen && !moved) { rewindOp(); g_opOpen = false; g_poly.clear(); }
            else { g_polyOpen = true; if (g_poly.size() == 4) finishPoly(); }
        } else if (g_shape == S_POLYGON) {
            if (!g_polyOpen && !moved) { rewindOp(); g_opOpen = false; g_poly.clear(); }
            else {
                g_polyOpen = true;
                Pt a = g_poly.front(), b = g_poly.back();
                if (g_poly.size() > 3 && std::hypot(a.x - b.x, a.y - b.y) * g_zoom < S(10)) { g_poly.pop_back(); finishPoly(true); }
            }
        } else { g_poly.clear(); endOp(); }
    }
    invalidateCanvas();
    invalidateBars();
}

static void makeFonts() {
    for (HFONT* f : { &g_ui, &g_uiSmall, &g_glyph }) if (*f) DeleteObject(*f);
    auto make = [](int px, const wchar_t* face) { return CreateFontW(-S(px), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, face); };
    g_ui = make(13, L"Segoe UI");
    g_uiSmall = make(12, L"Segoe UI");
    g_glyph = make(10, L"Segoe MDL2 Assets");
}

static LRESULT CALLBACK wndProc(HWND h, UINT m, WPARAM w, LPARAM l) {
    POINT p{ GET_X_LPARAM(l), GET_Y_LPARAM(l) };
    switch (m) {
    case WM_CREATE: {
        g_wnd = h;
        g_dpi = GetDpiForWindow(h);
        makeFonts();
        BOOL dark = TRUE;
        DwmSetWindowAttribute(h, 20 /* DWMWA_USE_IMMERSIVE_DARK_MODE */, &dark, sizeof dark);
        g_editBrush = CreateSolidBrush(RGB(39, 39, 39));
        DragAcceptFiles(h, TRUE);
        SetWindowPos(h, nullptr, 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        return 0;
    }
    case WM_NCCALCSIZE: {
        if (!w) break;
        RECT& r = ((NCCALCSIZE_PARAMS*)l)->rgrc[0];
        LONG top = r.top;
        DefWindowProcW(h, m, w, l);
        r.top = top;                     // the tabs go where the caption was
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
        ScreenToClient(h, &p);
        if (!IsZoomed(h) && p.y < S(5)) return p.x < S(8) ? HTTOPLEFT : p.x > g_view.right - S(8) ? HTTOPRIGHT : HTTOP;
        if (p.y >= S(TOP)) return HTCLIENT;
        if (p.x >= g_view.right - S(46)) return HTCLOSE;
        if (p.x >= g_view.right - S(92)) return HTMAXBUTTON;      // lets Windows show its snap layouts
        if (p.x >= g_view.right - S(138)) return HTMINBUTTON;
        return hit(p) ? HTCLIENT : HTCAPTION;
    }
    case WM_NCMOUSEMOVE: {
        int hot = w == HTMINBUTTON || w == HTMAXBUTTON || w == HTCLOSE ? (int)w : 0;
        if (hot != g_capHot) { g_capHot = hot; invalidateBars(); }
        TRACKMOUSEEVENT te{ sizeof te, TME_LEAVE | TME_NONCLIENT, h };
        TrackMouseEvent(&te);
        break;
    }
    case WM_NCMOUSELEAVE: if (g_capHot) { g_capHot = 0; invalidateBars(); } break;
    case WM_NCLBUTTONDOWN: case WM_NCLBUTTONDBLCLK:
        if (w == HTMINBUTTON || w == HTMAXBUTTON || w == HTCLOSE) { g_capPress = (int)w; return 0; }
        break;
    case WM_NCLBUTTONUP:
        if (w != HTMINBUTTON && w != HTMAXBUTTON && w != HTCLOSE) break;
        if (g_capPress == (int)w) {
            if (w == HTCLOSE) PostMessageW(h, WM_CLOSE, 0, 0);
            else ShowWindow(h, w == HTMINBUTTON ? SW_MINIMIZE : IsZoomed(h) ? SW_RESTORE : SW_MAXIMIZE);
        }
        g_capPress = 0;
        return 0;
    case WM_NCRBUTTONDOWN: if (w == HTCAPTION) return 0; break;
    case WM_NCRBUTTONUP:                 // the tab bar, where there are no tabs
        if (w != HTCAPTION) break;
        closeRecent();
        if (!g_veiled && rightClickMenu(L"Change default folder...")) changeFolder();
        return 0;
    case WM_SETFOCUS: if (g_recEdit) SetFocus(g_recEdit); return 0;
    case WM_LBUTTONDOWN: case WM_LBUTTONDBLCLK:
        if (m == WM_LBUTTONDBLCLK && g_polyOpen && g_shape == S_POLYGON) { finishPoly(true); return 0; }
        mouseDown(p, 0);
        return 0;
    case WM_RBUTTONDOWN: case WM_RBUTTONDBLCLK: mouseDown(p, 1); return 0;
    case WM_MBUTTONDOWN:
        if (g_drag == D_NONE && !g_veiled && PtInRect(&g_view, p)) { g_drag = D_PAN; g_dragFrom = p; g_panX = g_ox; g_panY = g_oy; SetCapture(h); }
        return 0;
    case WM_MOUSEMOVE: {
        if (g_tabDrag >= 0) {            // drag tabs into another order
            if (abs(p.x - g_dragFrom.x) < S(6) && g_dragFrom.y >= 0) return 0;
            g_dragFrom.y = -1;
            int to = std::clamp((int)(p.x - g_tabsLeft + g_tabScroll) / g_tabW, 0, (int)g_docs.size() - 1);
            if (to != g_tabDrag) {
                auto d = std::move(g_docs[g_tabDrag]);
                g_docs.erase(g_docs.begin() + g_tabDrag);
                g_docs.insert(g_docs.begin() + to, std::move(d));
                g_active = g_tabDrag = to;
                layout();
                invalidateBars();
                SetTimer(h, TIMER_SESSION, 500, nullptr);
            }
            return 0;
        }
        double ring = std::max(brushRing() / 2, g_tool == T_PENCIL ? g_sizePencil * g_zoom : 0) + 4;
        auto ringAt = [&](POINT c) { RECT r{ (LONG)(c.x - ring), (LONG)(c.y - ring), (LONG)(c.x + ring), (LONG)(c.y + ring) }; if (IntersectRect(&r, &r, &g_view)) InvalidateRect(h, &r, FALSE); };
        if (ring > 6) { ringAt(g_mouse); ringAt(p); }
        g_mouse = p;
        if (g_drag != D_NONE) mouseDrag(p);
        int hot = g_drag == D_NONE ? hit(p) : 0;
        if (hot != g_hover) { g_hover = hot; RECT r{ 0, 0, g_view.right, g_view.top }; InvalidateRect(h, &r, FALSE); }
        RECT s{ 0, g_view.bottom, g_view.right, g_view.bottom + S(32) };
        InvalidateRect(h, &s, FALSE);
        TRACKMOUSEEVENT te{ sizeof te, TME_LEAVE, h };
        TrackMouseEvent(&te);
        return 0;
    }
    case WM_MOUSELEAVE: g_hover = 0; g_mouse = { -1, -1 }; invalidateCanvas(); invalidateBars(); return 0;
    case WM_LBUTTONUP: case WM_RBUTTONUP: case WM_MBUTTONUP: {
        if (g_veiled) {
            if (m == WM_LBUTTONUP && g_press == -1 && PtInRect(&g_view, p)) { g_veiled = false; updateTitle(); InvalidateRect(h, nullptr, FALSE); }
            g_press = 0;
            return 0;
        }
        if (g_tabDrag >= 0) { ReleaseCapture(); return 0; }
        if (g_drag == D_NONE && m != WM_LBUTTONUP) {
            int t = hit(p);
            t = t >= TABX0 && t < TABEND ? t - TABX0 : t >= TAB0 && t < TABX0 ? t - TAB0 : -1;
            if (t >= 0) { if (m == WM_MBUTTONUP) closeTab(t); else tabMenu(t); return 0; }
        }
        if (g_drag != D_NONE) {
            bool pan = g_drag == D_PAN;
            if (pan ? m != WM_RBUTTONUP : m == (g_dragSlot && g_drag <= D_MOVE ? WM_RBUTTONUP : WM_LBUTTONUP)) endDrag(p, false);
            return 0;
        }
        int id = g_press;
        g_press = 0;
        if (m == WM_LBUTTONUP && id && hit(p) == id) { if (id >= TABX0) closeTab(id - TABX0); else run(id); }
        return 0;
    }
    case WM_CAPTURECHANGED: g_tabDrag = -1; if (g_drag != D_NONE) endDrag(g_mouse, true); return 0;
    case WM_MOUSEWHEEL: case WM_MOUSEHWHEEL: {
        ScreenToClient(h, &p);
        int d = GET_WHEEL_DELTA_WPARAM(w);
        if (g_veiled || (g_drag != D_NONE && g_drag != D_PAN)) return 0;
        if (p.y < S(TOP)) { g_tabScroll -= d; layout(); invalidateBars(); return 0; }
        if (toolSize() && PtInRect(&g_sizeBar, p)) { int s = *toolSize(); setSize(s + (d > 0 ? 1 : -1) * std::max(1, s / 10)); return 0; }
        if (GET_KEYSTATE_WPARAM(w) & MK_CONTROL) setZoom(g_zoom * pow(1.25, d / 120.0), PtInRect(&g_view, p) ? p : middle());
        else {
            bool side = m == WM_MOUSEHWHEEL || (GET_KEYSTATE_WPARAM(w) & MK_SHIFT);
            double by = S(d * 80 / 120) / g_zoom;
            if (m == WM_MOUSEHWHEEL) by = -by;
            (side ? g_ox : g_oy) -= by;
            invalidateCanvas();
            invalidateBars();
        }
        return 0;
    }
    case WM_SETCURSOR: {
        if (LOWORD(l) != HTCLIENT) break;
        POINT c;
        GetCursorPos(&c);
        ScreenToClient(h, &c);
        LPCWSTR id = IDC_ARROW;
        if (!g_veiled && PtInRect(&g_view, c) && !hit(c)) {
            POINT d = toDocPx(c);
            id = g_space || g_drag == D_PAN ? IDC_HAND : g_tool == T_TEXT ? IDC_IBEAM : g_tool == T_SELECT && PtInRect(&g_sel, d) ? IDC_SIZEALL : IDC_CROSS;
        }
        SetCursor(LoadCursorW(nullptr, id));
        return TRUE;
    }
    case WM_CHAR:
        if (!g_texting) return 0;
        if (w == 8) { if (!g_text.empty()) g_text.pop_back(); }
        else if (w == '\r') g_text += L'\n';
        else if (w >= 32 && w != 127) g_text += (wchar_t)w;
        else return 0;
        layoutText();
        return 0;
    case WM_KEYUP: if (w == VK_SPACE) { g_space = false; invalidateCanvas(); } return 0;
    case WM_KILLFOCUS: g_space = false; return 0;
    case WM_KEYDOWN: {
        bool ctrl = GetKeyState(VK_CONTROL) < 0 && GetKeyState(VK_MENU) >= 0, shift = GetKeyState(VK_SHIFT) < 0;
        if (g_veiled) return 0;
        if (ctrl) {
            if (w >= '1' && w <= '9') { if (g_drag == D_NONE) activate(w == '9' ? (int)g_docs.size() - 1 : (int)w - '1'); return 0; }
            switch (w) {
            case 'W': case VK_F4: run(C_CLOSETAB); break;
            case VK_TAB: run(shift ? C_PREVTAB : C_NEXTTAB); break;
            case 'Z': run(shift ? C_REDO : C_UNDO); break;
            case 'Y': run(C_REDO); break;
            case 'C': run(C_COPY); break;
            case 'X': run(C_CUT); break;
            case 'V': run(C_PASTE); break;
            case 'A': run(C_SELALL); break;
            case 'N': case 'T': run(C_NEW); break;
            case 'O': run(C_OPEN); break;
            case 'S': run(C_SAVE); break;
            case '0': case VK_NUMPAD0: run(C_ZOOM100); break;
            case VK_OEM_PLUS: case VK_ADD: run(C_ZOOMIN); break;
            case VK_OEM_MINUS: case VK_SUBTRACT: run(C_ZOOMOUT); break;
            }
            return 0;
        }
        if (w == VK_ESCAPE) { run(C_ESC); return 0; }
        if (g_texting) return 0;
        if (w == VK_SPACE) { if (!g_space) { g_space = true; invalidateCanvas(); } }
        else if (w == VK_DELETE) run(C_DELETE);
        else if (w == VK_RETURN) run(C_ESC);
        else if ((w == VK_OEM_4 || w == VK_OEM_6) && toolSize() && g_drag == D_NONE) { int s = *toolSize(); setSize(s + (w == VK_OEM_6 ? 1 : -1) * std::max(1, s / 10)); }
        return 0;
    }
    case WM_COMMAND: run(LOWORD(w)); return 0;
    case WM_DROPFILES: {
        HDROP d = (HDROP)w;
        wstring f(DragQueryFileW(d, 0, nullptr, 0) + 1, 0);
        f.resize(DragQueryFileW(d, 0, f.data(), (UINT)f.size()));
        DragFinish(d);
        if (g_drag == D_NONE) openPath(f);
        return 0;
    }
    case WM_COPYDATA: {                  // another copy was started; it hands us its picture
        auto* c = (COPYDATASTRUCT*)l;
        if (c->dwData != 1 && c->dwData != 2) return FALSE;
        if (c->cbData && g_drag == D_NONE) openPath(wstring((const wchar_t*)c->lpData, c->cbData / 2));
        if (c->dwData == 2) return TRUE;
        if (IsIconic(h)) ShowWindow(h, SW_RESTORE);
        SetForegroundWindow(h);
        return TRUE;
    }
    case WM_TIMER:
        if (w == TIMER_TOAST) { KillTimer(h, w); g_toast.clear(); invalidateBars(); }
        else if (w == TIMER_SESSION) { KillTimer(h, w); saveSession(); }
        else if (w == TIMER_SAVE) {
            // A second after the last change, or between strokes if they keep coming. Less often for
            // drawings that take long to save.
            if (!g_unsaved) { KillTimer(h, w); return 0; }
            ULONGLONG now = GetTickCount64(), wait = std::clamp<ULONGLONG>(g_saveCost * 20, 1000, 15000);
            if (g_opOpen || g_drag != D_NONE || ((LONGLONG)(now - g_lastChange) < (LONGLONG)wait && (LONGLONG)(now - g_firstChange) < (LONGLONG)wait * 10)) return 0;
            if (saveDrawing()) { KillTimer(h, w); updateTitle(); }
            else { toast(L"Couldn't save this drawing"); g_lastChange = g_firstChange = now + 9000; }
        }
        return 0;
    case WM_GETMINMAXINFO: {
        RECT r{ 0, 0, S(986), S(440) };
        AdjustWindowRectExForDpi(&r, WS_OVERLAPPEDWINDOW, FALSE, 0, g_dpi);
        ((MINMAXINFO*)l)->ptMinTrackSize = { r.right - r.left, r.bottom - r.top };
        return 0;
    }
    case WM_SIZE: if (w != SIZE_MINIMIZED) { layout(); InvalidateRect(h, nullptr, FALSE); } return 0;
    case WM_DPICHANGED: {
        g_dpi = HIWORD(w);
        makeFonts();
        RECT* r = (RECT*)l;
        SetWindowPos(h, nullptr, r->left, r->top, r->right - r->left, r->bottom - r->top, SWP_NOZORDER | SWP_NOACTIVATE);
        layout();
        InvalidateRect(h, nullptr, FALSE);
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
    case WM_QUERYENDSESSION: settle(); saveDrawing(); saveSettings(); saveSession(); return TRUE;
    case WM_CLOSE:
        if (g_drag != D_NONE) endDrag(g_mouse, true);
        dropText();
        settle();
        saveSettings();
        {
            bool ok = saveDrawing();
            for (int i = 0; i < (int)g_docs.size(); i++) if (i != g_active && g_docs[i]->unsaved) { activate(i); ok &= saveDrawing(); }
            if (!ok && MessageBoxW(h, L"Some changes couldn't be saved.\n\nClose anyway and lose them?", kTitle, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) != IDYES) return 0;
        }
        if (w == 1) g_docs.clear();      // the last tab was closed, not just the window
        saveSession();
        DestroyWindow(h);
        return 0;
    case WM_DESTROY: PostQuitMessage(0); return 0;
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
static wstring fullPath(const wchar_t* p) {
    wchar_t b[32768];
    DWORD n = GetFullPathNameW(p, 32768, b, nullptr);
    return n && n < 32768 ? wstring(b, n) : p;
}

int WINAPI wWinMain(HINSTANCE inst, HINSTANCE, PWSTR, int show) {
    // --home <folder> keeps everything in that folder; the tests use it.
    wstring file, home;
    int argc = 0;
    LPWSTR* argv = CommandLineToArgvW(GetCommandLineW(), &argc);
    for (int i = 1; i < argc; i++) {
        if (!wcscmp(argv[i], L"--home") && i + 1 < argc) home = fullPath(argv[++i]);
        else file = fullPath(argv[i]);
    }
    LocalFree(argv);
    g_home = home.empty() ? knownFolder(FOLDERID_LocalAppData) + L"\\BetterPaint" : home;
    g_folder = g_folderHome = home.empty() ? knownFolder(FOLDERID_Pictures) + L"\\Better Paint" : home + L"\\Drawings";

    // One window per home folder, because there's one drawing in it.
    wstring cls = kClass + (home.empty() ? L"" : L"-" + std::to_wstring(std::hash<wstring>()(home)));
    HANDLE mutex = nullptr;
    for (int i = 0; i < 100; i++, Sleep(50)) {
        mutex = CreateMutexW(nullptr, FALSE, (L"Local\\" + cls).c_str());
        if (GetLastError() != ERROR_ALREADY_EXISTS) break;
        CloseHandle(mutex);              // the other one may be closing; if it goes, carry on
        HWND other = FindWindowW(cls.c_str(), nullptr);
        if (!other) continue;
        bool quiet = show == SW_SHOWNOACTIVATE || show == SW_SHOWMINNOACTIVE || show == SW_SHOWNA;
        COPYDATASTRUCT c{ quiet ? 2u : 1u, (DWORD)(file.size() * 2), file.data() };
        DWORD pid;
        GetWindowThreadProcessId(other, &pid);
        AllowSetForegroundWindow(pid);
        if (SendMessageW(other, WM_COPYDATA, 0, (LPARAM)&c)) return 0;
    }

    (void)OleInitialize(nullptr);
    Gdiplus::GdiplusStartupInput gi;
    ULONG_PTR gt;
    Gdiplus::GdiplusStartup(&gt, &gi, nullptr);
    SHCreateDirectoryExW(nullptr, g_home.c_str(), nullptr);
    loadSettings();
    loadSession();

    WNDCLASSEXW wc{ sizeof wc };
    wc.style = CS_DBLCLKS;
    wc.lpfnWndProc = wndProc;
    wc.hInstance = inst;
    wc.hIcon = LoadIconW(inst, MAKEINTRESOURCEW(1));
    wc.lpszClassName = cls.c_str();
    RegisterClassExW(&wc);
    wc.style = 0;
    wc.lpfnWndProc = boxProc;
    wc.hCursor = LoadCursorW(nullptr, IDC_ARROW);
    wc.lpszClassName = kBoxClass;
    RegisterClassExW(&wc);
    int dpi = GetDpiForSystem();
    CreateWindowExW(0, cls.c_str(), kTitle, WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, MulDiv(1280, dpi, 96), MulDiv(760, dpi, 96), nullptr, nullptr, inst, nullptr);
    if (!g_wnd) return 1;
    layout();
    if (g_docs.empty()) newTab();
    else enter(std::clamp(g_active, 0, (int)g_docs.size() - 1));
    if (show != SW_SHOWDEFAULT && show != SW_SHOWNORMAL && show != SW_SHOW) g_place.showCmd = show;
    RECT& r = g_place.rcNormalPosition;
    if (r.right > r.left && MonitorFromRect(&r, MONITOR_DEFAULTTONULL)) SetWindowPlacement(g_wnd, &g_place);
    else ShowWindow(g_wnd, g_place.showCmd ? g_place.showCmd : SW_SHOWNORMAL);
    UpdateWindow(g_wnd);
    if (!file.empty()) openPath(file);

    MSG m;
    while (GetMessageW(&m, nullptr, 0, 0) > 0) { if (recentFilter(m)) continue; TranslateMessage(&m); DispatchMessageW(&m); }
    return 0;
}
