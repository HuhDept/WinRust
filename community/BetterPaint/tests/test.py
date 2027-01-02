"""Drives the real BetterPaint.exe through window messages, in a throwaway folder, and checks
the pixels it saved. Run: python tests/test.py [draw|edit|tabs|speed] [folder for screenshots]
With no part named, draw, edit and tabs run side by side, then speed on its own. Needs Pillow."""
import ctypes, math, pathlib, shutil, struct, subprocess, sys, tempfile, time, zlib
from ctypes import wintypes as W
from PIL import Image

PARTS = ('draw', 'edit', 'tabs', 'speed')
args = sys.argv[1:]
part = args.pop(0) if args and args[0] in PARTS else None
SHOTS = pathlib.Path(args[0]) if args else None
if not part:
    go = lambda p: subprocess.Popen([sys.executable, __file__, p, *args])
    both = [go('draw'), go('edit'), go('tabs')]
    sys.exit(max([p.wait() for p in both] + [go('speed').wait()]))

u, g = ctypes.windll.user32, ctypes.windll.gdi32
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
for f in (u.SendMessageW, u.PostMessageW): f.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
u.SendMessageW.restype = ctypes.c_ssize_t
EXE = str(pathlib.Path(__file__).resolve().parent.parent / 'BetterPaint.exe')

SELECT, PENCIL, FILL, TEXT, ERASER, PICK, BRUSH = range(100, 107)
CROP, ROT, ROTL, ROT180, FLIPH, FLIPV, UNDO, REDO, NEW, OPEN, SAVE, COPY, CUT, PASTE, DEL, ALL, ESC, ZIN, ZOUT, Z100, FIT, SAVENOW, CLOSETAB, NEXT, PREV = range(120, 145)
PLUS, RIBBON = 168, 169
SHAPE, PAL, SIZE = 200, 300, 1000
RED, YELLOW, GREEN, BLUE, WHITE, BLACK = PAL + 3, PAL + 5, PAL + 6, PAL + 7, PAL + 10, PAL
C = {RED: (237, 28, 36), YELLOW: (255, 242, 0), GREEN: (34, 177, 76), BLUE: (0, 162, 232), WHITE: (255, 255, 255), BLACK: (0, 0, 0)}

def quiet():             # start without taking the focus from whoever is using the PC
    si = subprocess.STARTUPINFO(); si.dwFlags = 1; si.wShowWindow = 4
    return si
def wait(fn, secs=8, what=''):
    end = time.time() + secs
    while time.time() < end:
        r = fn()
        if r: return r
        time.sleep(.01)
    raise AssertionError('timed out: ' + what)

class App:
    def __init__(s, home, *files, veil=False):
        s.home = home; s.active = None
        s.p = subprocess.Popen([EXE, '--home', str(home), *map(str, files)], startupinfo=quiet())
        s.w = wait(s.find, what='window'); s.dpi = u.GetDpiForWindow(s.w)
        u.EnableWindow(W.HWND(s.w), False)     # off screen and deaf to the real mouse and keyboard
        s.place(part == 'speed'); time.sleep(.2)
        if not veil: s.unveil()
    def find(s):
        out = []
        @ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
        def cb(h, _):
            pid = W.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(pid))
            c = ctypes.create_unicode_buffer(99); u.GetClassNameW(h, c, 99)
            if pid.value == s.p.pid and c.value.startswith('BetterPaintWindow') and u.IsWindowVisible(h): out.append(h)
            return True
        u.EnumWindows(cb, 0); return out[0] if out else None
    def place(s, seen):                        # Windows doesn't repaint what's off screen
        u.SetWindowPos(W.HWND(s.w), None, 0 if seen else -20000, 0, 1920, 1000, 0x14); u.RedrawWindow(W.HWND(s.w), None, None, 0x101)
    def S(s, v): return (v * s.dpi + 48) // 96
    def size(s): r = W.RECT(); u.GetClientRect(s.w, ctypes.byref(r)); return r.right, r.bottom
    def cmd(s, *c):
        for x in c: u.SendMessageW(s.w, 0x111, x, 0)
    zoom, ox, oy = 1, 0, 0
    def at(s, x, y): return int((x - s.ox) * s.zoom) & 0xFFFF | (int((y - s.oy) * s.zoom) + s.S(144)) << 16   # canvas to window
    def mouse(s, msg, l, w=0): u.SendMessageW(s.w, msg, w, l)
    def drag(s, *pts, right=False, up=True):
        d, e = (0x204, 0x205) if right else (0x201, 0x202)
        s.mouse(d, s.at(*pts[0]), 1)
        for p in pts[1:]: s.mouse(0x200, s.at(*p), 1)
        if up: s.mouse(e, s.at(*pts[-1]))
    def click(s, x, y, right=False): s.drag((x, y), right=right)
    def button(s, x, y):                       # toolbar position, in 96-dpi units
        l = s.S(x) | s.S(y + 40) << 16; s.mouse(0x201, l, 1); s.mouse(0x202, l)
    def type(s, t):
        for c in t: u.SendMessageW(s.w, 0x102, ord(c), 0)
    def wheel(s, ticks, x, y, ctrl=False):
        p = W.POINT(x, y); u.ClientToScreen(s.w, ctypes.byref(p))
        u.SendMessageW(s.w, 0x20A, (ticks * 120 & 0xFFFF) << 16 | (8 if ctrl else 0), (p.y & 0xFFFF) << 16 | p.x & 0xFFFF)
    def ctrl(s, vk):                           # a real shortcut, without touching the actual keyboard
        me, it = ctypes.windll.kernel32.GetCurrentThreadId(), u.GetWindowThreadProcessId(s.w, None)
        u.AttachThreadInput(me, it, True)
        st = (ctypes.c_ubyte * 256)(); st[0x11] = 0x80
        for _ in range(50):                    # Windows can reset our pretend Ctrl before the key arrives
            u.SetKeyboardState(st); u.SendMessageW(s.w, 0x100, vk, 0)
            if u.GetKeyState(0x11) & 0x8000: break
        u.SetKeyboardState((ctypes.c_ubyte * 256)()); u.AttachThreadInput(me, it, False)
    def close(s): u.PostMessageW(s.w, 0x10, 0, 0); s.p.wait(10)
    def unveil(s): w, h = s.size(); l = w // 2 | h // 2 << 16; s.mouse(0x201, l, 1); s.mouse(0x202, l)
    def title(s): b = ctypes.create_unicode_buffer(300); u.GetWindowTextW(W.HWND(s.w), b, 300); return b.value
    def veiled(s): return s.title() == 'Better Paint'
    def session(s): f = s.home / 'session.txt'; return [l.split('\t') for l in f.read_text('utf-8').splitlines()] if f.exists() else []
    def tabs(s): return [pathlib.Path(l[5]) for l in s.session() if l[0] == 'tab']
    def path(s): return next((pathlib.Path(l[5]) for l in s.session() if l[0] == 'tab' and l[1] == '1'), None)
    def state(s):                              # the drawing on screen, read back from its file
        s.cmd(SAVENOW); p = s.path()
        return read(p) if p else Drawing({})
    def tab(s, i, msg=0x201, dx=20):           # tabs are as wide as they fit, up to 220
        n = max(1, len(s.tabs()) + ('Untitled' in s.title())); w = min(s.S(220), max(s.S(90), (s.size()[0] - s.S(202) - s.S(44)) // n))
        l = (s.S(44) + i * w + (s.S(dx) if dx > 0 else w + s.S(dx))) | s.S(20) << 16
        s.mouse(msg, l, 1); s.mouse(msg + 1, l)
    def box(s): return u.FindWindowExW(W.HWND(s.w), None, 'BetterPaintRecent', None)
    def shot(s, name):
        if not SHOTS: return
        SHOTS.mkdir(parents=True, exist_ok=True); s.place(True); time.sleep(.1)
        r = W.RECT(); u.GetWindowRect(s.w, ctypes.byref(r)); w, h = r.right - r.left, r.bottom - r.top
        u.GetDC.restype = g.CreateCompatibleDC.restype = g.CreateCompatibleBitmap.restype = ctypes.c_void_p
        dc = ctypes.c_void_p(u.GetDC(None)); m = ctypes.c_void_p(g.CreateCompatibleDC(dc)); b = ctypes.c_void_p(g.CreateCompatibleBitmap(dc, w, h))
        g.SelectObject(m, b); u.PrintWindow(s.w, m, 2)
        bi = (ctypes.c_int32 * 10)(40, w, -h, 1 | 32 << 16); buf = ctypes.create_string_buffer(w * h * 4)
        g.GetDIBits(m, b, 0, h, buf, bi, 0); Image.frombuffer('RGB', (w, h), buf, 'raw', 'BGRX', 0, 1).save(SHOTS / (name + '.png'))
        g.DeleteObject(b); g.DeleteDC(m); u.ReleaseDC(None, dc)
        s.place(part == 'speed')

def read(path):                                # the canvas inside one of its PNGs
    f = pathlib.Path(path).read_bytes(); assert f[:8] == b'\x89PNG\r\n\x1a\n'; i = 8; d = b''
    while i < len(f):
        n, = struct.unpack_from('>I', f, i); kind, body = f[i + 4:i + 8], f[i + 8:i + 8 + n]
        assert struct.unpack_from('>I', f, i + 8 + n)[0] == zlib.crc32(kind + body)
        if kind == b'bpTS': d += body
        i += 12 + n
    assert d[:4] == b'BPT2'; i = 40; out = {}
    while i < len(d):
        x, y, n = struct.unpack_from('<iiI', d, i); i += 12
        if n == 65536: px = d[i:i + 262144]
        else: px = b''.join(d[k + 4:k + 8] * struct.unpack_from('<I', d, k)[0] for k in range(i, i + n * 4, 8))
        i += n * 4; assert len(px) == 262144; out[x, y] = px
    return Drawing(out)

class Drawing:
    def __init__(s, t): s.t = t
    def __call__(s, x, y):                     # (r, g, b), or None where nothing is drawn
        t = s.t.get((x >> 8, y >> 8))
        if not t: return None
        i = ((y & 255) * 256 + (x & 255)) * 4; b, g_, r, a = t[i:i + 4]
        return (r, g_, b) if a == 255 else None if a == 0 else (r, g_, b, a)
    def count(s): return sum(sum(1 for i in range(3, len(p), 4) if p[i]) for p in s.t.values())

passed = 0
def check(name, ok, info=''):
    global passed
    if not ok: raise AssertionError(f'{name}: {info}')
    passed += 1; print('ok  ', name)

root = pathlib.Path(tempfile.mkdtemp(prefix='bp-')); home = root / 'home'; home.mkdir()
app = None
try:
    app = App(home)
    if part == 'draw':
        app.shot('1-empty')
        app.cmd(PENCIL, RED); app.click(50, 40)
        d = app.state(); check('the pencil sets exactly one pixel', d(50, 40) == C[RED] and d.count() == 1, d.count())
        app.drag((60, 40), (70, 45)); d = app.state()
        check('and one-pixel lines', d.count() == 12 and d(60, 40) == d(70, 45) == C[RED], d.count())
        app.cmd(UNDO); check('undo', app.state().count() == 1); app.cmd(REDO); check('redo', app.state().count() == 12); app.cmd(UNDO, UNDO)
        check('undo back to nothing', app.state().count() == 0)
        app.cmd(BRUSH, SIZE + 10, GREEN); app.drag((100, 100), (150, 100), (200, 100)); d = app.state()
        check('the pen is smooth and as thick as asked', d(150, 100) == C[GREEN] and d(150, 96) == C[GREEN] and d(150, 93) is None and d(150, 107) is None)
        edge = [d(x, y) for x in range(94, 100) for y in range(94, 106)]
        check('with soft edges', any(e and len(e) == 4 for e in edge))
        app.drag((300, 100), (320, 100), right=True); check('right button uses the second colour', app.state()(310, 100) == C[BLACK])
        app.cmd(ERASER, SIZE + 20); app.drag((150, 80), (150, 120)); d = app.state()
        check('the eraser leaves nothing, not a colour', d(150, 100) is None and d(120, 100) == C[GREEN])
        app.cmd(PENCIL, SIZE + 4, WHITE); n = app.state().count(); app.click(300, 300); d = app.state()
        check('a bigger pencil is a hard square', d.count() == n + 16 and all(d(x, y) == C[WHITE] for x in range(298, 302) for y in range(298, 302)), d.count() - n)
        app.drag((400, 300), (410, 310)); check('and draws gapless lines', app.state().count() == n + 16 + 16 + 10 * 7, app.state().count() - n)
        def slide(x): a = app.S(x) | app.S(40 + 58) << 16; app.mouse(0x201, app.S(293) | app.S(98) << 16, 1); app.mouse(0x200, a, 1); app.mouse(0x202, a)
        for tool, y in ((PENCIL, 0), (BRUSH, 1), (ERASER, 2), (TEXT, 3)): app.cmd(tool); slide(300 + y * 20)
        app.cmd(SAVENOW); app.shot('12-slider'); app.cmd(PENCIL); slide(293); n = app.state().count(); app.click(500, 300); check('the slider goes down to one pixel', app.state().count() == n + 1)
        slide(382); app.click(500, 300); d = app.state(); check('and up to 300', d(500 - 150, 300) == d(649, 300) == C[WHITE] and d(650, 300) is None); app.cmd(SIZE + 1)
        # shapes
        app.cmd(NEW); check('new drawing is empty', app.state().count() == 0)
        check('and the old one kept its own file', [p.name for p in (home / 'Drawings').glob('*.png')] == ['Drawing 1.png'])
        app.cmd(WHITE)
        for i in range(23):
            app.cmd(SHAPE + i, SIZE + 3); x, y = 70 + i % 8 * 130, 30 + i // 8 * 130
            if i == 1:
                app.drag((x, y + 50), (x + 100, y + 50)); app.drag((x + 30, y), (x + 30, y)); app.drag((x + 70, y + 100), (x + 70, y + 100))
            elif i == 5:
                app.drag((x, y), (x + 100, y)); app.click(x + 60, y + 50); app.click(x + 90, y + 100); app.click(x + 1, y + 1)
            else: app.drag((x, y), (x + 40, y + 70), (x + 100, y + 100))
            before = getattr(app, 'n', 0); app.n = app.state().count()
            assert app.n > before + 100, ('shape', i, before, app.n)
        check('all 23 shapes draw', True)
        d = app.state(); check('a rectangle is where it was dragged', d(70 + 3 * 130, 60) == C[WHITE] and d(70 + 3 * 130 + 50, 80) is None)
        app.cmd(FILL, BLUE); app.click(70 + 3 * 130 + 50, 80); app.click(70 + 2 * 130 + 50, 80); d = app.state()
        check('fill stays inside a closed shape', d(70 + 3 * 130 + 50, 80) == C[BLUE] and d(70 + 3 * 130 + 110, 80) is None)
        x = next(x for x in range(200, 400) if d(70 + 2 * 130 + 50, 30 + x - 200))
        ys = [d(70 + 2 * 130 + 15, y) for y in range(30, 130)]; i = ys.index(C[BLUE])
        check('with no dark rim against a smooth edge', all(p == C[WHITE] or (p and len(p) == 3 and p[2] > 200) for p in ys[i - 3:i]), ys[i - 5:i + 1])
        app.shot('2-shapes')
        app.cmd(YELLOW, FILL); app.click(5, 5); d = app.state()
        check('filling open space fills the view and stops', d(5, 5) == C[YELLOW] and d(3000, 3000) is None and d(70 + 3 * 130 + 50, 80) == C[BLUE]); app.cmd(UNDO)
        check('and undoes in one go', app.state()(5, 5) is None)
        app.cmd(PICK); app.click(70 + 3 * 130 + 50, 80); app.cmd(PENCIL); app.click(5, 5); check('the colour picker', app.state()(5, 5) == C[BLUE])
        # text
        app.cmd(TEXT, SIZE + 40, WHITE); app.click(200, 450); app.type('Hello'); app.shot('3-text'); n = app.state().count(); app.cmd(ESC)
        check('text', app.state().count() > n + 300)
        n = app.state().count(); app.click(200, 550); app.cmd(ESC); check('no text leaves nothing', app.state().count() == n)

    if part == 'edit':
        # a red block with a blue corner pixel, to tell directions apart
        app.cmd(SHAPE + 3, SIZE + 1, RED); app.drag((100, 100), (139, 119)); app.cmd(FILL); app.click(120, 110)
        app.cmd(PENCIL, BLUE); app.click(102, 102); app.click(300, 300)
        app.cmd(SELECT); app.cmd(CROP); check('crop with nothing selected changes nothing', app.state()(300, 300) == C[BLUE])
        app.drag((90, 90), (149, 129)); app.shot('4-selected')
        app.drag((120, 110), (150, 120), (220, 140)); app.cmd(ESC); d = app.state()
        check('dragging a selection moves it', d(202, 132) == C[BLUE] and d(220, 140) == C[RED] and d(120, 110) is None, (d(202, 132), d(220, 140), d(120, 110)))
        app.cmd(UNDO); d = app.state(); check('one undo puts it back', d(102, 102) == C[BLUE] and d(220, 140) is None)
        app.drag((95, 95), (134, 114)); app.button(35, 75); d = app.state()          # the crop button itself
        check('crop keeps only the selection', d(120, 110) == C[RED] and d(300, 300) is None and d(137, 110) is None and d(120, 117) is None)
        app.cmd(UNDO); check('crop undoes', app.state()(300, 300) == C[BLUE])
        app.drag((100, 100), (139, 119)); app.cmd(ROT, ESC); d = app.state()          # 40x20 at 100,100 becomes 20x40 at 110,90
        check('rotate right', d(127, 92) == C[BLUE] and d(120, 128) == C[RED] and d(105, 110) is None, [(x, y) for x in range(80, 160) for y in range(80, 140) if d(x, y) == C[BLUE]])
        app.cmd(UNDO); app.drag((100, 100), (139, 119)); app.cmd(FLIPH, ESC); d = app.state()
        check('flip', d(137, 102) == C[BLUE] and d(102, 102) == C[RED]); app.cmd(UNDO)
        app.drag((90, 90), (149, 129)); app.cmd(DEL); check('delete', app.state()(120, 110) is None); app.cmd(UNDO)
        # zoom
        for _ in range(40): app.cmd(ZIN)
        w, h = app.size(); app.cmd(PENCIL, GREEN); before = app.state().count()
        l = (w // 2) | (h // 2) << 16; app.mouse(0x201, l, 1); app.mouse(0x202, l); check('zoomed all the way in, a click is still one pixel', app.state().count() == before + 1)
        app.shot('5-pixels')
        for _ in range(60): app.cmd(ZOUT)
        app.cmd(BRUSH, SIZE + 200); app.mouse(0x201, l, 1); app.mouse(0x200, l + 400, 1); app.mouse(0x202, l + 400); d = app.state()
        xs = [x for x, y in d.t]; check('zoomed out, one stroke spans thousands of pixels', max(xs) - min(xs) > 60, (min(xs), max(xs)))
        app.cmd(UNDO, Z100)
        # endless in every direction
        app.close(); check('closes without asking', app.p.returncode == 0)
        t = (home / 'session.txt').read_text('utf-8').split('\t'); t[2:5] = '1', '-5000000', '-4000000'
        (home / 'session.txt').write_text('\t'.join(t), 'utf-8', newline='\n')
        app = App(home); d = app.state()
        check('the drawing comes back', d(120, 110) == C[RED] and d(102, 102) == C[BLUE])
        app.ox, app.oy = -5000000, -4000000
        app.cmd(PENCIL, RED); app.click(-4999900, -3999900); check('draws five million pixels up and left', app.state()(-4999900, -3999900) == C[RED])
        app.cmd(SELECT); app.drag((-4999950, -3999950), (-4999850, -3999850)); app.cmd(CROP); d = app.state()
        check('crop drops everything far away too', d.count() == 1, d.count())
        app.cmd(FIT); app.shot('6-fit')

    if part == 'edit':
        app.ox = app.oy = 0; app.cmd(NEW, BRUSH, SIZE + 8)
        im = Image.effect_noise((300, 300), 90).convert('RGB'); im.save(root / 'noise.png')     # doesn't compress
        subprocess.run([EXE, '--home', str(home), str(root / 'noise.png')], startupinfo=quiet(), timeout=10); app.cmd(Z100); app.close(); t = (home / 'session.txt').read_text('utf-8').splitlines()
        (home / 'session.txt').write_text('\n'.join('\t'.join([*l.split('\t')[:2], '1', '0', '0', l.split('\t')[5]]) for l in t), 'utf-8', newline='\n')
        app = App(home); app.cmd(BRUSH, SIZE + 8)
        first = app.state().t
        for i in range(1500): app.cmd(PAL + i % 20); x, y = 100 + i * 37 % 900, i * 53 % 500; app.drag((x, y), (x + 60, y + 40))
        last = app.state().t
        m = (ctypes.c_size_t * 10)(80); k = ctypes.windll.kernel32; k.OpenProcess.restype = W.HANDLE
        ctypes.windll.psapi.GetProcessMemoryInfo(W.HANDLE(k.OpenProcess(0x1000, False, app.p.pid)), m, 80)
        print(f'      memory after 1500 strokes: {m[2] >> 20} MB')
        t = time.perf_counter(); app.close(); app = App(home); print(f'      closed and reopened with all of it in {time.perf_counter() - t:.1f} s')
        app.cmd(*[UNDO] * 1500); d = app.state().t; check('1500 undos, after a restart, get back exactly to the start', d == first, [k for k in {**d, **first} if d.get(k) != first.get(k)])
        app.cmd(*[REDO] * 1500); check('and 1500 redos to the end', app.state().t == last)
        app.ctrl(ord('Z')); check('Ctrl+Z', app.state().t != last, (len(app.session()), app.title())); app.ctrl(ord('Y')); check('Ctrl+Y', app.state().t == last)

    if part == 'tabs':
        app.close(); app = App(home, veil=True); check('starts blurred', app.veiled())
        app.shot('9-blurred'); app.cmd(PENCIL)
        app.tab(0); app.cmd(NEW, CLOSETAB); check('nothing works while blurred', app.veiled() and app.p.poll() is None)
        app.unveil(); check('a click on the canvas shows it', not app.veiled()); check('and draws nothing', app.state().count() == 0)
        D = home / 'Drawings'
        # history belongs to each drawing, and outlives the program
        app.cmd(PENCIL, RED); [app.click(x, 10) for x in (10, 20, 30)]; app.state()
        app.cmd(NEW, GREEN); [app.click(x, 10) for x in (10, 20)]; check('each tab is its own file', app.state().count() == 2 and [p.name for p in app.tabs()] == ['Drawing 1.png', 'Drawing 2.png'], app.tabs())
        app.tab(0); app.cmd(UNDO); d = app.state(); check('undo is per tab', d.count() == 2 and app.path().name == 'Drawing 1.png' and read(D / 'Drawing 2.png').count() == 2)
        app.close(); app = App(home, veil=True); check('blurred on every start', app.veiled()); app.unveil()
        check('tabs come back, same one in front', app.path().name == 'Drawing 1.png' and len(app.tabs()) == 2)
        app.cmd(REDO); check('redo works after a restart', app.state().count() == 3)
        app.cmd(*[UNDO] * 9); check('undo goes back to the start after a restart', app.state().count() == 0)
        app.cmd(*[REDO] * 9); check('and forward again', app.state().count() == 3)
        app.tab(1); app.cmd(UNDO); check('for the other one too', app.state().count() == 1); app.cmd(REDO); app.state()
        # a crash loses at most a moment
        app.click(50, 50); time.sleep(2.2); app.p.kill(); app.p.wait(); app = App(home); check('saves by itself', read(D / 'Drawing 2.png').count() == 3)
        app.cmd(UNDO); check('with its history', app.state().count() == 2)
        # closing, + and the recent box
        app.tab(1, dx=-19); check('the x closes a tab without asking', [p.name for p in app.tabs()] == ['Drawing 1.png'], app.tabs())
        app.cmd(PLUS); check('+ opens the box', app.box()); app.shot('10-recent')
        e = u.FindWindowExW(W.HWND(app.box()), None, 'Edit', None); check('with the cursor in the search', e)
        for c in 'drawing 2': u.SendMessageW(e, 0x102, ord(c), 0)
        u.PostMessageW(e, 0x100, 0x28, 0); u.PostMessageW(e, 0x100, 0x0D, 0); wait(lambda: not app.box(), what='box to close')
        check('search and Enter reopen it', app.title().startswith('Drawing 2'), app.title())
        app.cmd(REDO); check('its history is still there', app.state().count() == 3); app.cmd(UNDO); app.state()
        app.tab(0, 0x207); check('middle click closes', [p.name for p in app.tabs()] == ['Drawing 2.png'], app.tabs())
        # the menus: open for real, read, and dismissed
        def menu(open_, name):
            open_(); h = wait(lambda: u.FindWindowW('#32768', None), what='menu'); u.SendMessageW.restype = ctypes.c_ssize_t
            m = u.SendMessageW(h, 0x1E1, 0, 0); b = ctypes.create_unicode_buffer(99); u.GetMenuStringW(ctypes.c_void_p(m), 0, b, 99, 0x400)
            u.PostMessageW(app.w, 0x1F, 0, 0); wait(lambda: not u.IsWindowVisible(h), what='menu to close'); check(name, True, b.value); return b.value
        l = app.S(60) | app.S(20) << 16
        def right(): u.PostMessageW(app.w, 0x204, 2, l); u.PostMessageW(app.w, 0x205, 0, l)
        check('right click on a tab', menu(right, 'tab menu opens') == 'Open folder containing file')
        check('right click on the empty bar', menu(lambda: u.PostMessageW(app.w, 0xA5, 2, 0), 'bar menu opens').startswith('Change default folder'))
        # default folder
        app.close(); other = root / 'elsewhere'
        (home / 'session.txt').write_text(f'folder\t{other}\n' + (home / 'session.txt').read_text('utf-8'), 'utf-8', newline='\n')
        app = App(home); app.cmd(NEW, PENCIL); app.click(9, 9); app.state(); check('new drawings go to the chosen folder', app.path() == other / 'Drawing 1.png', app.path())
        app.close(); app = App(home); app.cmd(NEW); app.click(9, 9); app.state(); check('also after a restart', app.path() == other / 'Drawing 2.png', app.path())
        app.cmd(SIZE + 7); app.close(); app = App(home); n = app.state().count(); app.click(100, 100)
        check('tool and size are remembered', app.state().count() == n + 49, app.state().count() - n); app.cmd(SIZE + 1)
        # hiding the tools
        def caret(h): l = (app.size()[0] - app.S(20)) | app.S(40 + h - 13) << 16; app.mouse(0x201, l, 1); app.mouse(0x202, l)
        dot = app.S(300) | app.S(300) << 16
        def press(): app.mouse(0x201, dot, 1); app.mouse(0x202, dot)
        press(); n = app.state().count(); caret(104); press(); check('the ^ hides the tools and the drawing stays put', app.state().count() == n, app.state().count() - n)
        app.shot('13-hidden'); l = app.S(300) | app.S(100) << 16; app.mouse(0x201, l, 1); app.mouse(0x202, l)
        check('the space they took is canvas', app.state().count() == n + 1); app.close(); app = App(home)
        app.mouse(0x201, l + app.S(5), 1); app.mouse(0x202, l + app.S(5)); check('they stay hidden after a restart', app.state().count() == n + 2)
        caret(24); press(); check('the v brings them back', app.state().count() == n + 2); app.mouse(0x201, l, 1); app.mouse(0x202, l); check('in their old place', app.state().count() == n + 2); app.shot('14-back')
        # other pictures, and drawings changed elsewhere
        im = Image.new('RGB', (64, 32), (1, 2, 3)); im.putpixel((0, 0), (250, 9, 9)); im.save(root / 'a b.png'); raw = (root / 'a b.png').read_bytes()
        subprocess.run([EXE, '--home', str(home), str(root / 'a b.png')], startupinfo=quiet(), timeout=10); d = app.state()
        check('a picture opens in its own tab, exact', d(0, 0) == (250, 9, 9) and d(63, 31) == (1, 2, 3) and d.count() == 2048 and app.path() == other / 'a b.png', app.path())
        check('and the original is never touched', (root / 'a b.png').read_bytes() == raw)
        check('our files are normal pictures', Image.open(app.path()).convert('RGB').getpixel((0, 0)) == (250, 9, 9))
        n = len(app.tabs()); f = D / 'Drawing 2.png'; app.close(); b = bytearray(f.read_bytes()); b[-30] ^= 255; bad = root / 'bad.png'; bad.write_bytes(b)
        shutil.copy(f, root / 'copy.png')
        app = App(home, bad); check('a damaged drawing is refused and left alone', bad.read_bytes() == b and len(app.tabs()) == n, app.tabs())
        # the previous version's single drawing
        app.close(); px = struct.pack('<iiI', 0, 0, 2) + struct.pack('<I4sI4s', 1, b'\x01\x02\x03\xff', 65535, bytes(4))
        (home / 'drawing.bp').write_bytes(b'BPT1' + px); app = App(home); d = app.state()
        check("the first version's drawing becomes a tab", d(0, 0) == (3, 2, 1) and d.count() == 1 and len(app.tabs()) == n + 1)
        app.shot('11-tabs')
        for _ in range(n + 1): app.cmd(CLOSETAB)
        app.p.wait(10); app = App(home); check('closing the last tab closes the program', app.state().count() == 0)

    if part == 'speed':
        def ms(fn, n=20):
            t = time.perf_counter()
            for _ in range(n): fn()
            return (time.perf_counter() - t) * 1000 / n
        draw = lambda: u.RedrawWindow(W.HWND(app.w), None, None, 0x101)
        app.cmd(BRUSH, SIZE + 40)
        for i in range(12):
            app.cmd(PAL + i % 20); app.drag(*[(900 + 850 * math.sin(k / 9 + i), 400 + 380 * math.cos(k / 7 + i)) for k in range(80)])
        app.shot('7-busy')
        w, h = app.size(); print(f'      window {w} x {h}')
        print(f'      whole window at 100%: {ms(draw):.1f} ms')
        app.wheel(-12, w // 2, h // 2, True); draw(); print(f'      zoomed out: {ms(draw):.1f} ms'); app.shot('8-out')
        app.wheel(30, w // 2, h // 2, True); draw(); print(f'      zoomed in: {ms(draw):.1f} ms')
        app.cmd(Z100, BRUSH, SIZE + 40, RED)
        pts = [(500 + 400 * math.sin(k / 9), 400 + 300 * math.cos(k / 7)) for k in range(200)]
        app.mouse(0x201, app.at(*pts[0]), 1); it = iter(pts)
        def step(): app.mouse(0x200, app.at(*next(it)), 1); u.UpdateWindow(W.HWND(app.w))
        each = sorted(ms(step, 1) for _ in range(200)); t = each[100]; app.mouse(0x202, app.at(*pts[-1]))
        print(f'      each step of a thick pen stroke, drawn and shown: {t:.1f} ms, 95% under {each[190]:.1f}, worst {each[-1]:.1f}')
        check('fast enough for 60 frames a second', t < 16, t)
        t = time.perf_counter(); app.close(); print(f'      saved and closed in {(time.perf_counter() - t) * 1000:.0f} ms')
    print(f'\n{part}: {passed} checks passed')
finally:
    if app and app.p.poll() is None:
        if SHOTS and sys.exc_info()[0]: app.shot('failure-' + part)
        app.p.kill(); app.p.wait()
    time.sleep(.2); shutil.rmtree(root, ignore_errors=True)
