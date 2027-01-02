"""Drives the real BetterNotepad.exe through window messages, in a throwaway folder.
Run: python tests/test.py [ui|files|speed] [folder for screenshots]   (needs Pillow only for screenshots)
With no part named, ui and files run side by side, then speed on its own."""
import ctypes, os, pathlib, shutil, subprocess, sys, tempfile, time
from ctypes import wintypes as W

u, g, k = ctypes.windll.user32, ctypes.windll.gdi32, ctypes.windll.kernel32
u.SetProcessDpiAwarenessContext(ctypes.c_void_p(-4))
for f in (u.SendMessageW, u.PostMessageW):
    f.argtypes = [W.HWND, W.UINT, W.WPARAM, W.LPARAM]
u.SendMessageW.restype = ctypes.c_ssize_t
u.FindWindowExW.argtypes = [W.HWND, W.HWND, W.LPCWSTR, W.LPCWSTR]; u.FindWindowExW.restype = W.HWND
EXE = str(pathlib.Path(__file__).resolve().parent.parent / 'BetterNotepad.exe')
PARTS = ('ui', 'files', 'speed')
args = sys.argv[1:]
part = args.pop(0) if args and args[0] in PARTS else None
SHOTS = pathlib.Path(args[0]) if args else None
if not part:
    go = lambda p: subprocess.Popen([sys.executable, __file__, p, *args])
    both = [go('ui'), go('files')]
    sys.exit(max([p.wait() for p in both] + [go('speed').wait()]))
NEW, OPEN, RECENT, SAVE, CLOSE, FIND, NEXT, PREV, FINDX, ZIN, ZOUT, Z0, NTAB, PTAB = range(100, 114)

def wait(fn, secs=8, what=''):
    end = time.time() + secs
    while time.time() < end:
        r = fn()
        if r: return r
        time.sleep(.01)
    raise AssertionError('timed out: ' + (what or fn.__name__))

def text_of(h):
    n = u.SendMessageW(h, 0x0E, 0, 0)
    b = ctypes.create_unicode_buffer(n * 2 + 2)
    u.SendMessageW(h, 0x0D, n * 2 + 2, ctypes.addressof(b))
    return b.value

def quiet():             # start without taking the focus from whoever is using the PC
    si = subprocess.STARTUPINFO(); si.dwFlags = 1; si.wShowWindow = 4
    return si
def hand(*files): subprocess.run([EXE, '--home', str(home), *map(str, files)], timeout=60, startupinfo=quiet())

class App:
    def __init__(s, home, *files):
        s.p = subprocess.Popen([EXE, '--home', str(home), *map(str, files)], startupinfo=quiet())
        s.w = wait(s.find, what='window')
        s.dpi = u.GetDpiForWindow(s.w)
        time.sleep(.25)
    def find(s):
        out = []
        @ctypes.WINFUNCTYPE(W.BOOL, W.HWND, W.LPARAM)
        def cb(h, _):
            pid = W.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(pid))
            c = ctypes.create_unicode_buffer(99); u.GetClassNameW(h, c, 99)
            if pid.value == s.p.pid and c.value.startswith('BetterNotepadWindow') and u.IsWindowVisible(h): out.append(h)
            return True
        u.EnumWindows(cb, 0)
        return out[0] if out else None
    def S(s, v): return v * s.dpi // 96
    def child(s, cls, visible=True):
        h = None
        while True:
            h = u.FindWindowExW(s.w, h, cls, None)
            if not h: return None
            if not visible or u.GetWindowLongW(h, -16) & 0x10000000: return h
    @property
    def ed(s): return s.child('RICHEDIT50W')
    @property
    def box(s): return s.child('BetterNotepadRecent')
    def size(s, h=None):
        r = W.RECT(); u.GetClientRect(h or s.w, ctypes.byref(r)); return r.right, r.bottom
    def click(s, x, y, h=None):
        h = h or s.w; l = (y << 16) | x
        u.PostMessageW(h, 0x201, 1, l); u.PostMessageW(h, 0x202, 0, l); time.sleep(.12)
    def unveil(s):
        w, h = s.size(); s.click(w // 2, h // 2 + 60); wait(lambda: s.ed, what='unveil')
    def cmd(s, c): u.SendMessageW(s.w, 0x111, c, 0); time.sleep(.05)
    def type(s, t, h=None):
        for c in t: u.PostMessageW(h or s.ed, *((0x100, 13) if c == '\r' else (0x102, ord(c))), 0)
        time.sleep(.1)
    def key(s, vk, h=None): u.PostMessageW(h or s.ed, 0x100, vk, 0); time.sleep(.1)
    def ctrl(s, vk, h=None, shift=False):     # a real shortcut, without touching the actual keyboard
        me, it = k.GetCurrentThreadId(), u.GetWindowThreadProcessId(s.w, None)
        u.AttachThreadInput(me, it, True)
        st = (ctypes.c_ubyte * 256)(); st[0x11] = 0x80; st[0x10] = 0x80 if shift else 0
        u.SetKeyboardState(st); u.PostMessageW(h or s.ed, 0x100, vk, 0); time.sleep(.12); u.SendMessageW(s.w, 0, 0, 0)
        u.SetKeyboardState((ctypes.c_ubyte * 256)()); u.AttachThreadInput(me, it, False)
    def rclick(s, x, y): u.PostMessageW(s.w, 0x204, 2, y << 16 | x); u.PostMessageW(s.w, 0x205, 0, y << 16 | x); time.sleep(.3)
    @property
    def menu(s):         # an open right-click menu: its handle and whether the first item is enabled
        h = None
        while True:
            h = u.FindWindowExW(None, h, '#32768', None)
            if not h: return None
            pid = W.DWORD(); u.GetWindowThreadProcessId(h, ctypes.byref(pid))
            if pid.value == s.p.pid and u.IsWindowVisible(h):
                m = u.SendMessageW(h, 0x1E1, 0, 0); return m, not u.GetMenuState(ctypes.c_void_p(m), 0, 0x400) & 3
    def sel(s): r = u.SendMessageW(s.ed, 0xB0, 0, 0); return r & 0xFFFF, r >> 16 & 0xFFFF
    def title(s): return text_of(s.w)
    def plus(s):       # the + button is right after the last tab
        w, _ = s.size(); n = s.tabs
        room = w - s.S(202) - s.S(44); tw = min(max(room // n, s.S(90)), s.S(220))
        s.click(s.S(44) + min(tw * n, room) + s.S(22), s.S(22))
    tabs = 1
    def close(s):
        u.PostMessageW(s.w, 0x10, 0, 0); s.p.wait(8)
    def shot(s, name):
        if not SHOTS: return
        from PIL import Image
        SHOTS.mkdir(parents=True, exist_ok=True)
        r = W.RECT(); u.GetWindowRect(s.w, ctypes.byref(r)); w, h = r.right - r.left, r.bottom - r.top
        u.GetDC.restype = g.CreateCompatibleDC.restype = g.CreateCompatibleBitmap.restype = ctypes.c_void_p
        dc = ctypes.c_void_p(u.GetDC(None)); m = ctypes.c_void_p(g.CreateCompatibleDC(dc)); b = ctypes.c_void_p(g.CreateCompatibleBitmap(dc, w, h))
        g.SelectObject(m, b); u.PrintWindow(s.w, m, 2)
        bi = (ctypes.c_int32 * 10)(40, w, -h, 1 | 32 << 16); buf = ctypes.create_string_buffer(w * h * 4)
        g.GetDIBits(m, b, 0, h, buf, bi, 0)
        Image.frombuffer('RGB', (w, h), buf, 'raw', 'BGRX', 0, 1).save(SHOTS / (name + '.png'))
        g.DeleteObject(b); g.DeleteDC(m)

passed = 0
def check(name, ok, info=''):
    global passed
    if not ok: raise AssertionError(f'{name}: {info}')
    passed += 1; print('ok  ', name)

root = pathlib.Path(tempfile.mkdtemp(prefix='bn-')); home = root / 'home'; home.mkdir()
notes = home / 'Notes'
big = root / 'files'; big.mkdir()
app = None
try:
    if part == 'ui':
        # --- blur
        app = App(home)
        check('starts blurred, with no editor visible', not app.ed)
        app.shot('1-blurred')
        app.cmd(FIND); app.cmd(NEW); app.plus()
        check('nothing works while blurred', not app.ed and not app.box)
        app.click(app.S(80), app.S(20)); app.rclick(app.S(80), app.S(20)); check('no tab menu while blurred', not app.menu)
        check('clicking a tab does not unblur', not app.ed)
        app.unveil()
        u.ShowWindow(app.w, 7); time.sleep(.3); u.ShowWindow(app.w, 4); time.sleep(.3)
        check('stays clear after minimize and restore', app.ed)
        app.shot('2-clear')

        # --- autosave with no location picked
        app.type('hello world\rsecond line')
        f = wait(lambda: list(notes.glob('*.txt')), what='autosave')[0]
        wait(lambda: f.read_bytes() == b'hello world\r\nsecond line', what='autosave contents')
        check('a new note saves itself', True)
        check('named after its first line', app.title().startswith('hello world'), app.title())
        app.type('!')
        app.p.kill(); app.p.wait()       # a crash right after typing: only the last moment can be lost
        app = App(home); app.unveil()
        check('survives a crash', text_of(app.ed).startswith('hello world'), text_of(app.ed))

        # --- + box
        names = [big / f'file {i:02}.txt' for i in range(30)]
        for i, n in enumerate(names): n.write_bytes(f'file number {i}\n'.encode())
        hand(*names); time.sleep(.5)
        app.tabs = 31
        check('second launch hands over its files', app.title().startswith('file 29'), app.title())
        check('and does not blur again', app.ed)
        for _ in range(29): app.cmd(CLOSE)
        app.tabs = 2
        check('closing tabs never asks', app.p.poll() is None and app.title().startswith('file 00'), app.title())
        app.plus(); check('+ opens the box', app.box)
        app.shot('3-recent')
        bw, bh = app.size(app.box); W_, H_ = app.size()
        r = W.RECT(); u.GetWindowRect(app.box, ctypes.byref(r)); pt = W.POINT(r.left, r.top); u.ScreenToClient(app.w, ctypes.byref(pt))
        check('centred over the text', abs(pt.x + bw // 2 - W_ // 2) < 3, (pt.x, bw, W_))
        for x in range(0, W_, 40): u.PostMessageW(app.w, 0x200, 0, (H_ - 5) << 16 | x)
        u.PostMessageW(app.ed, 0x200, 0, 5 << 16 | 5); time.sleep(.6)
        check('box stays open when the mouse leaves it', app.box)
        app.click(app.S(100), app.S(96 + 22), app.box)
        check('newest first: top row is the last opened', app.title().startswith('file 29'), app.title())
        check('picking closes the box', not app.box); app.tabs = 3
        app.plus(); q = u.FindWindowExW(app.box, None, 'Edit', None)
        def focused():
            i = (ctypes.c_uint32 * 18)(72); u.GetGUIThreadInfo(u.GetWindowThreadProcessId(app.w, None), i); return i[4] | i[5] << 32   # hwndFocus
        check('the search box has the cursor', focused() == q, (focused(), q))
        app.type('file 0', q); app.shot('7-recent-typing')
        app.ctrl(ord('A'), q); r = u.SendMessageW(q, 0xB0, 0, 0)
        check('Ctrl+A selects in it', app.box and (r & 0xFFFF, r >> 16) == (0, 6), r); app.shot('8-recent-selected')
        app.type('file 07', q); check('typing replaces the selection', text_of(q) == 'file 07', text_of(q))
        app.key(0x0D, q)
        check('typing filters, Enter opens', app.title().startswith('file 07'), app.title()); app.tabs = 4
        app.plus(); app.key(0x1B); check('Esc closes the box', not app.box)
        app.plus(); app.click(5, 5, app.ed); check('clicking outside closes the box', not app.box)
        app.plus(); app.plus(); check('+ again closes the box', not app.box)
        app.plus(); app.click(app.S(100), app.S(26), app.box); app.tabs = 5
        check('New tab row opens a blank tab', app.title().startswith('Untitled'))

        # --- search
        app.type('Cat dog\rbird cat fish\rnothing\rCAT end')
        doc = text_of(app.ed).replace('\r\n', '\r')
        want = [i for i in range(len(doc)) if doc.lower().startswith('cat', i)]
        app.cmd(FIND); e = app.child('Edit'); check('find box opens', e)
        app.type('cat', e)
        check('from the end it wraps to the first match', app.sel()[0] in want, app.sel())
        seen = []
        for _ in range(4): seen.append(app.sel()[0]); app.key(0x0D, e)
        a = want.index(seen[0])
        check('Enter loops through every match', seen == [want[(a + i) % 3] for i in range(4)], (seen, want))
        app.shot('4-find')
        before = app.sel()[0]; app.cmd(PREV)
        check('backwards too', app.sel()[0] == want[want.index(before) - 1])
        app.type('zzz', e); time.sleep(.1); app.shot('5-noresults')
        app.key(0x1B, e); check('Esc closes find', not app.child('Edit'))
        for _ in range(3): app.cmd(CLOSE)

        # --- right-clicking a tab
        x, y = app.S(80), app.S(22)
        app.rclick(x, y); check('right-clicking a tab offers its folder', app.menu and app.menu[1], app.menu)
        u.PostMessageW(app.w, 0x100, 0x1B, 0); time.sleep(.2); check('Esc closes that menu', not app.menu)
        app.rclick(*[v // 2 for v in app.size()]); check('only on tabs', not app.menu)

        bar = lambda: (u.PostMessageW(app.w, 0xA4, 2, 0), u.PostMessageW(app.w, 0xA5, 2, 0), time.sleep(.3))
        bar(); check('right-clicking the empty top bar has a menu too', app.menu and app.menu[1])
        u.PostMessageW(app.w, 0x100, 0x1B, 0); time.sleep(.2); check('Esc closes it', not app.menu)

        # --- shortcuts
        app.ctrl(ord('N')); check('Ctrl+N', app.title().startswith('Untitled'))
        app.type('one two one'); app.ctrl(ord('F')); e = app.child('Edit'); check('Ctrl+F', e)
        app.type('ONE', e); app.key(0x0D, e); check('finds in any case', app.sel() == (8, 11), app.sel())
        app.key(0x0D, e); check('then goes back to 1', app.sel() == (0, 3), app.sel())
        app.key(0x72); check('F3', app.sel() == (8, 11)); app.key(0x1B, e)
        app.ctrl(0x09); check('Ctrl+Tab', not app.title().startswith('one two'))
        app.ctrl(0x09, shift=True); check('Ctrl+Shift+Tab', app.title().startswith('one two'), app.title())
        app.ctrl(ord('W')); check('Ctrl+W', not app.title().startswith('one two') and app.p.poll() is None)

        # --- restart
        t = app.title(); app.close()
        app = App(home); check('blurred again on the next start', not app.ed)
        check('the title gives nothing away', app.title() == 'Better Notepad', app.title())
        app.shot('6-blurred-again'); app.unveil(); check('same tab comes back', app.title() == t, (t, app.title()))

    if part == 'files':
        # --- another folder for new notes
        other = root / 'my \u00e9 notes'; other.mkdir(); sess = home / 'session.txt'
        sess.write_text(f'notes\t{other}\n', encoding='utf-8', newline='\n')
        app = App(home); app.unveil(); app.type('over here')
        f = wait(lambda: list(other.glob('*.txt')), what='note in chosen folder')[0]
        check('new notes go to the chosen folder', not notes.exists())
        app.close(); check('the choice is remembered', str(other) in sess.read_text(encoding='utf-8'))
        sess.write_text(f'notes\t{root / "gone" / "x"}\n', encoding='utf-8', newline='\n'); (root / 'gone').write_text('a file, so no folder can be made here')
        app = App(home, f); app.unveil(); check('older notes keep their name', app.title().startswith('over here'), app.title())
        app.cmd(NEW); app.type('still safe')
        wait(lambda: notes.exists() and any(q.read_bytes() == b'still safe' for q in notes.iterdir()), what='fallback')
        check('if that folder is gone, notes use the standard one', True)
        app.close(); sess.unlink()
        # --- files keep their format
        app = App(home); app.unveil(); app.type('a note')
        cases = {'lf.txt': 'a\nb\n'.encode(), 'crlf.txt': b'a\r\nb\r\n', 'bom.txt': b'\xef\xbb\xbfhi\r\n',
                 'u16.txt': 'h\u00e9\r\n'.encode('utf-16'), 'ansi.txt': b'caf\xe9\r\n', 'emoji.txt': '\U0001F600 \u4f60\u597d\n'.encode(),
                 'rtf.txt': b'{\\rtf1 hello}\r\n', 'empty.txt': b'', 'tabs.txt': b'\ta\t\r\n\r\n\r\n'}
        pre = {'u16.txt': b'\xff\xfe', 'bom.txt': b'\xef\xbb\xbf'}
        for n, data in cases.items():
            p = big / n; p.write_bytes(data)
            hand(str(p)); time.sleep(.15)
            time.sleep(.5); check(n + ' is untouched by opening it', p.read_bytes() == data)
            u.SendMessageW(app.ed, 0xB1, 0, 0); app.type('X')
            x = 'X'.encode('utf-16-le') if n == 'u16.txt' else b'X'; h = pre.get(n, b'')
            wait(lambda: p.read_bytes() != data, what=n)
            time.sleep(.1); check(n + ' keeps its encoding and line ends', p.read_bytes() == h + x + data[len(h):], p.read_bytes())
            app.cmd(CLOSE)
            if data: check(n + ' has a safety copy', any(b.read_bytes() == data for b in (home / 'Backups').iterdir() if n in b.name))
        p = big / 'binary.dat'; p.write_bytes(bytes(range(256)) * 4)
        hand(str(p)); time.sleep(.3); app.type('X'); time.sleep(.8)
        check('a binary file is never written', p.read_bytes() == bytes(range(256)) * 4); app.cmd(CLOSE)

        # --- a file that can't be written
        p = big / 'readonly.txt'; p.write_bytes(b'locked'); os.chmod(p, 0o444)
        hand(str(p)); time.sleep(.3); app.type('NEW'); app.cmd(CLOSE)
        check("unwritable file: changes go to the notes folder", any(b'NEW' in q.read_bytes() for q in notes.iterdir()) and p.read_bytes() == b'locked')
        os.chmod(p, 0o666)

    if part == 'speed':
        # --- the heavy parts, on a big file
        huge = root / 'huge.txt'
        huge.write_bytes(''.join('The quick brown fox jumps over the lazy dog, line %d.\n' % i for i in range(400000)).encode())
        app = App(home); app.unveil()
        ms = lambda t: (time.perf_counter() - t) * 1000
        t = time.perf_counter(); hand(huge); u.SendMessageW(app.w, 0, 0, 0)
        print(f'      opened {huge.stat().st_size >> 20} MB in {ms(t):.0f} ms')
        app.cmd(FIND); e = app.child('Edit')
        keys = []
        for c in 'line 399999':
            t = time.perf_counter(); u.SendMessageW(e, 0x102, ord(c), 0); keys.append(ms(t))
        print('      ms per letter typed in find:', ' '.join(f'{x:.0f}' for x in keys))
        app.cmd(FINDX); u.SendMessageW(app.ed, 0xB1, 0, 0)
        keys = []
        for _ in range(20):
            t = time.perf_counter(); u.SendMessageW(app.ed, 0x102, ord('a'), 0); keys.append(ms(t))
        print('      ms per key typed in it:', ' '.join(f'{x:.1f}' for x in keys))
        t = time.perf_counter(); app.close(); print(f'      saved and closed in {ms(t):.0f} ms')
        check('closes cleanly', app.p.returncode == 0)
        check('and saved the big file', huge.read_bytes().startswith(b'a' * 20), huge.read_bytes()[:60])
    print(f'\n{part}: {passed} checks passed')
finally:
    if app and app.p.poll() is None:
        if SHOTS and sys.exc_info()[0]: app.shot('failure')
        app.p.kill(); app.p.wait()
    time.sleep(.2); shutil.rmtree(root, ignore_errors=True)
