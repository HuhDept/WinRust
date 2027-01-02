use super::*;

struct Layout {
    width: i32,
    height: i32,
    plane: RECT,
    hue: RECT,
    fields: [RECT;4],
    sample: RECT,
    buttons: [RECT;2],
}

fn bounds(dpi: i32) -> Layout {
    let px = |v| v*dpi/96;
    let width = px(size::WIDTH);
    let pad = px(space::PAGE);
    let gap = px(space::CONTROL);
    let band = |top,height| RECT { left: pad, right: width-pad, top, bottom: top+height };
    let plane = band(pad,px(size::SPECTRUM));
    let hue = band(plane.bottom+px(space::PANEL),px(size::HUE));
    let row = band(hue.bottom+px(space::PANEL+space::PAGE),px(FIELD_H));
    let col = (row.right-row.left-3*gap)/5;
    let fields = [0,1,2,3].map(|n| {
        let right = row.right - (3-n)*(col+gap);
        RECT { left: if n == 0 { pad } else { right-col }, right, ..row }
    });
    let bottom = band(row.bottom+pad,px(FIELD_H));
    let mut sample = inset(fields[0],px(space::SMALL));
    sample.right = sample.left + sample.bottom-sample.top;
    let cancel = RECT { left: bottom.right-px(size::BUTTON), ..bottom };
    let right = cancel.left-px(space::COMPACT);
    let ok = RECT { left: right-px(size::BUTTON),right,..bottom };
    Layout { width,height: bottom.bottom+pad,plane,hue,fields,sample,buttons: [ok,cancel] }
}

pub(super) unsafe fn place(h: HWND, p: &Picker, suggested: Option<(&RECT,i32)>) {
    unsafe {
        let mut r = RECT::default();
        let mut c = RECT::default();
        GetWindowRect(h,&mut r);
        GetClientRect(h,&mut c);
        let (dx,dy) = (r.right-r.left-c.right,r.bottom-r.top-c.bottom);
        let base = suggested.map_or_else(|| GetDpiForWindow(h) as i32, |(pos,d)| { r = *pos; d });
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as _, ..Default::default() };
        GetMonitorInfoW(MonitorFromRect(&r,MONITOR_DEFAULTTONEAREST),&mut info);
        let a = info.rcWork;
        let max_dpi = ((a.right-a.left-dx)*96/size::WIDTH).min((a.bottom-a.top-dy)*96/bounds(96).height);
        let dpi = ((base as f64 * accessibility::text_scale()).round() as i32).clamp(base.min(max_dpi).max(72),max_dpi.max(72));
        p.dpi.set(dpi);
        let l = bounds(dpi);
        let (w,height) = (l.width+dx,l.height+dy);
        let x = ((r.left+r.right-w)/2).clamp(a.left,(a.right-w).max(a.left));
        let y = ((r.top+r.bottom-height)/2).clamp(a.top,(a.bottom-height).max(a.top));
        SetWindowPos(h,null_mut(),x,y,w,height,SWP_NOACTIVATE|SWP_NOZORDER);
        let fonts = ui::fonts(dpi,winrust_common::style::ui_face());
        let px = |v| v*dpi/96;
        let place = |id, r: RECT| {
            let child = GetDlgItem(h,id);
            SendMessageW(child,WM_SETFONT,fonts[0] as usize,0);
            MoveWindow(child,r.left,r.top,r.right-r.left,r.bottom-r.top,1);
        };
        for (id,r) in (10..14).zip(l.fields) {
            place(id+10,RECT { top: r.top-px(space::PAGE),bottom:r.top, ..r });
            let edit = GetDlgItem(h,id);
            SendMessageW(edit,WM_SETFONT,fonts[0] as usize,0);
            let left = if id == 10 { l.sample.right+px(space::COMPACT) } else { r.left+px(space::CONTROL) };
            ui::place_inline_edit(edit,RECT { left,right:r.right-px(space::COMPACT),..r },fonts[0],dpi);
        }
        for (id,r) in [IDOK,IDCANCEL].into_iter().zip(l.buttons) { place(id,r); }
        for f in p.fonts.replace(fonts) { if f != 0 { DeleteObject(f as _); } }
        InvalidateRect(h,null(),1);
    }
}

pub(super) unsafe fn pointer(h: HWND, p: &Picker, msg: u32, lp: LPARAM) {
    unsafe {
        if matches!(msg, WM_CAPTURECHANGED|WM_LBUTTONUP) {
            if p.drag.take().is_some() && GetCapture() == h { ReleaseCapture(); }
            return;
        }
        if msg != WM_LBUTTONDOWN && p.drag.get().is_none() { return; }
        let (x,y) = (lp as i16 as i32,(lp>>16) as i16 as i32);
        let l = bounds(p.dpi.get());
        let inside = |r: RECT| ui::chrome::within(&r,x,y);
        if msg == WM_LBUTTONDOWN {
            for (id,r) in (10..14).zip(l.fields) {
                if inside(r) { SetFocus(GetDlgItem(h,id)); return; }
            }
            if !inside(l.hue) && !inside(l.plane) { return; }
            SetCapture(h);
            p.drag.set(Some(inside(l.hue)));
        }
        let mut hsv = p.hsv.get();
        let fraction = |v: i32,lo:i32,hi:i32| ((v-lo) as f32/(hi-lo-1) as f32).clamp(0.0,1.0);
        if p.drag.get() == Some(true) { hsv.hue = fraction(x,l.hue.left,l.hue.right); }
        else {
            hsv.sat = fraction(x,l.plane.left,l.plane.right);
            hsv.value = 1.0-fraction(y,l.plane.top,l.plane.bottom);
        }
        p.hsv.set(hsv);
        sync(h,p,0);
    }
}

// Stretch a small top-down RGB bitmap. Each horizontal ramp is linear between hue stops.
unsafe fn gradient(dc: HDC, r: RECT, hue: Option<f32>, diameter: i32) {
    let (w,h) = (r.right-r.left,r.bottom-r.top);
    let (cols,rows) = if hue.is_some() { (w.min(256),h.min(160)) } else { (w,1) };
    let mut pixels = Vec::with_capacity((cols*rows) as usize);
    for y in 0..rows {
        for x in 0..cols {
            let f = x as f32/(cols-1) as f32;
            let hsv = match hue {
                Some(hue) => Hsv { hue,sat:f,value:1.0-y as f32/(rows-1) as f32 },
                None => Hsv { hue:f,sat:1.0,value:1.0 },
            };
            pixels.push(hsv.color().swap_bytes()>>8);
        }
    }
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as _;
    info.bmiHeader.biWidth = cols;
    info.bmiHeader.biHeight = -rows;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    unsafe {
        let saved = SaveDC(dc);
        let clip = CreateRoundRectRgn(r.left,r.top,r.right+1,r.bottom+1,diameter,diameter);
        ExtSelectClipRgn(dc,clip,RGN_AND);
        DeleteObject(clip);
        SetStretchBltMode(dc,HALFTONE);
        SetBrushOrgEx(dc,0,0,null_mut());
        StretchDIBits(dc,r.left,r.top,w,h,0,0,cols,rows,pixels.as_ptr().cast(),&info,DIB_RGB_COLORS,SRCCOPY);
        RestoreDC(dc,saved);
    }
}

pub(super) unsafe fn background(h: HWND, p: &Picker) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let target = BeginPaint(h,&mut ps);
        let dc = CreateCompatibleDC(target);
        let dpi = p.dpi.get();
        let l = bounds(dpi);
        let bitmap = CreateCompatibleBitmap(target,l.width,l.height);
        let old = SelectObject(dc,bitmap);
        FillRect(dc,&RECT {left:0,top:0,right:l.width,bottom:l.height},p.bg);
        let px = |n| n*dpi/96;
        let rd = if p.t.square { 0 } else { px(diameter::CONTROL) };
        let hsv = p.hsv.get();
        gradient(dc,l.plane,Some(hsv.hue),rd);
        gradient(dc,l.hue,None,rd);
        for (r,x,y) in [(l.plane,hsv.sat,1.0-hsv.value),(l.hue,hsv.hue,0.5)] {
            let x = r.left + ((r.right-r.left-1) as f32*x).round() as i32;
            let y = r.top + ((r.bottom-r.top-1) as f32*y).round() as i32;
            for (inset,c) in [(0,0),(1,0xffffff),(3,0)] {
                let d = px(size::MARKER-inset);
                let ring = RECT {left:x-d,right:x+d,top:y-d,bottom:y+d};
                if inset == 3 { shape(dc,ring,if r.top == l.plane.top { hsv.color() } else { Hsv { sat:1.0,value:1.0,..hsv }.color() },2*d); }
                else { shape(dc,ring,c,2*d); }
            }
        }
        for (id,r) in (10..14).zip(l.fields) {
            shape(dc,r,p.t.field(),rd);
            let invalid = p.invalid.get() == id;
            if invalid || GetFocus() == GetDlgItem(h,id) {
                let line = RECT {left:r.left+px(space::TIGHT),right:r.right-px(space::TIGHT),top:r.bottom-px(text_entry::UNDERLINE),..r};
                shape(dc,line,if invalid { p.t.bad } else { p.t.accent },0);
            }
        }
        shape(dc,l.sample,hsv.color(),if p.t.square {0} else {px(diameter::SMALL_BUTTON)});
        BitBlt(target,0,0,l.width,l.height,dc,0,0,SRCCOPY);
        SelectObject(dc,old);
        DeleteObject(bitmap);
        DeleteDC(dc);
        EndPaint(h,&ps);
    }
}

#[test]
fn controls_keep_their_gaps_at_fractional_scales() {
    for dpi in [96,120,134,144,168,192,240] {
        let l = bounds(dpi);
        assert!(l.plane.bottom < l.hue.top && l.hue.bottom < l.fields[0].top);
        assert!(l.fields.windows(2).all(|pair| pair[0].right < pair[1].left));
        assert_eq!(l.plane.right,l.fields[3].right);
        assert!(l.sample.left > l.fields[0].left && l.sample.top > l.fields[0].top);
        assert!(l.fields[0].right-l.sample.right >= 110*dpi/96);
        assert!(l.sample.bottom < l.fields[0].bottom && l.buttons[0].right < l.buttons[1].left);
        assert_eq!(l.buttons[1].right,l.width-space::PAGE*dpi/96);
    }
}
