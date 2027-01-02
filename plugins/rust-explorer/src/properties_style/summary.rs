//! Reflow only known General and Hardware pages. Keep the shell's real HWNDs, tab order and verbs.
use super::*;
mod chart;
pub(super) use chart::draw;

type Slot = (i32, i32, i32, i32, i32);
const DRIVE: &[Slot] = &[
    (14400,20,18,50,50), (14401,88,26,403,35), (13095,20,81,471,2),
    (14414,20,94,222,22), (14402,20,120,222,25),
    (14426,263,94,228,22), (14427,263,120,228,25), (13096,20,158,471,2),
    (14411,22,187,136,136), (14412,14,331,152,26), (14430,25,368,130,38),
    (14403,181,189,16,16), (14416,207,185,158,24), (14405,367,185,124,24),
    (14406,181,213,310,25),
    (14404,181,263,16,16), (14417,207,259,158,24), (14408,367,259,124,24),
    (14407,181,287,310,25), (14413,181,325,310,2),
    (14415,181,344,180,24), (14410,367,344,124,24), (14409,181,372,310,25),
    (14429,20,429,471,2), (13105,20,451,471,31), (13158,20,501,471,62),
];
const MUTED: &[i32] = &[1414,1416,1418,14414,14426,14406,14407,14409,13080,13152,13089,13081,13107,13088,13092,13093,13094,13091];
struct Layout { original: Vec<(HWND,RECT)>, dpi: i32, drive: bool }

fn bounds((_,x,y,w,h): Slot, width: i32, height: i32) -> RECT {
    let cx = |v| (v*width+255)/511;
    let cy = |v| (v*height+292)/585;
    RECT {left:cx(x),top:cy(y),right:cx(x+w),bottom:cy(y+h)}
}

unsafe fn kind(page: HWND) -> Option<bool> {
    let is = |id, name| class(GetDlgItem(page,id)) == name;
    if is(14401,"Edit") && is(14411,"Button") && is(14400,"Static")
        && [14403,14404,14411].into_iter().all(|i|
            GetWindowLongW(GetDlgItem(page,i), GWL_STYLE) & BS_TYPEMASK == BS_OWNERDRAW) {
        Some(true)
    } else if is(13156,"Edit") && is(13057,"Static") && is(13065,"Edit") && is(13064,"Edit") {
        Some(false)
    } else { None }
}

pub(super) unsafe fn secondary(page: HWND, item: HWND) -> bool {
    MUTED.contains(&GetDlgCtrlID(item)) && attached(page).is_some()
}

// Use Explorer's own antialiased artwork on the native General page only.
// Preserve a file's application icon and every provider-specific page.
pub(super) unsafe fn emblem(h:HWND,dc:HDC,r:RECT)->bool {
    let parent=GetParent(h);
    let id=GetDlgCtrlID(h);
    let Some(state)=attached(parent) else { return false };
    let drive=(*state).drive;
    if !(drive && id==14400 || !drive && id==13057 && !GetDlgItem(parent,13087).is_null()) {return false;}
    let side=r.right.min(r.bottom);
    ui::item_art::draw(dc,(r.right-side)/2,(r.bottom-side)/2,side,drive,false)
}

// Supply the same icon to the small caption without replacing an icon owned by the shell.
unsafe extern "system" fn caption(h:HWND,m:u32,wp:WPARAM,lp:LPARAM,id:usize,data:usize)->LRESULT {
    if m==WM_NCDESTROY { clear_icon(h); }
    if m==WM_GETICON && wp==ICON_SMALL as usize && id==THEME_ID { return data as isize; }
    DefSubclassProc(h,m,wp,lp)
}

pub(super) unsafe fn clear_icon(h: HWND) {
    let mut icon=0;
    if GetWindowSubclass(h,Some(caption),THEME_ID,&mut icon)!=0 {
        RemoveWindowSubclass(h,Some(caption),THEME_ID);
        DestroyIcon(icon as HICON);
    }
}

unsafe fn install_icon(page:HWND,drive:bool,dpi:i32) {
    let sheet=GetParent(page);
    if (!drive && GetDlgItem(page,13087).is_null()) || sheet.is_null() {return;}
    clear_icon(sheet);
    if let Some(t)=atmos::current() {
        let ico=ui::item_art::summary_icon((14*dpi+48)/96,drive,t);
        if !ico.is_null() && SetWindowSubclass(sheet,Some(caption),THEME_ID,ico as _) == 0 {DestroyIcon(ico);}
    }
}

unsafe fn attached(h: HWND) -> Option<*const Layout> {
    let mut data = 0;
    (GetWindowSubclass(h,Some(observer),THEME_ID,&mut data) != 0).then_some(data as *const Layout)
}

unsafe fn place(h: HWND, r: RECT) {
    SetWindowPos(h,ptr::null_mut(),r.left,r.top,r.right-r.left,r.bottom-r.top,SWP_NOZORDER|SWP_NOACTIVATE);
}

unsafe fn restore(page: HWND) {
    if let Some(data) = attached(page) {
        RemoveWindowSubclass(page,Some(observer),THEME_ID);
        let state = Box::from_raw(data.cast_mut());
        let dpi = GetDpiForWindow(page) as i32;
        let scale = |v: i32| (v*dpi+state.dpi/2)/state.dpi;
        for &(item,r) in &state.original {
            if GetParent(item) == page {
                place(item, RECT {left:scale(r.left),top:scale(r.top),right:scale(r.right),bottom:scale(r.bottom)});
            }
        }
    }
}

unsafe fn layout(page: HWND, drive: bool, dpi: i32) -> Option<Vec<(HWND,RECT,RECT)>> {
    let mut area = RECT::default();
    GetClientRect(page,&mut area);
    if area.right*144 < 480*dpi || area.bottom*144 < 550*dpi { return None; }
    let mut items = Vec::new();
    let mut child = GetWindow(page,GW_CHILD);
    while !child.is_null() {
        let id = GetDlgCtrlID(child);
        let mut r = RECT::default();
        GetWindowRect(child,&mut r);
        MapWindowPoints(ptr::null_mut(),page,&mut r as *mut RECT as *mut POINT,2);
        let visible = GetWindowLongW(child,GWL_STYLE) as u32 & WS_VISIBLE != 0;
        if drive {
            if let Some(&slot) = DRIVE.iter().find(|s| s.0 == id) {
                items.push((child,r,bounds(slot,area.right,area.bottom)));
            } else if visible && r.right > r.left { return None; }
        } else if visible && r.right > r.left {
            // Different extensions can widen the sheet. Use that space for values and
            // make the labels wide enough for a normal weight, keeping each original row.
            let px = |n: i32| (n*dpi+72)/144;
            let right = area.right-px(16);
            let mut to = r;
            match id {
                13156 => { to.left=px(88); to.right=right; }
                13095..=13097 | 13109 => to.right=right,
                13080|13152|13089|13081|13107|13088|13092|13093|13094 => to.right=px(140),
                13091 => to.right=px(116)+(area.right-px(511)).clamp(0,px(24)),
                13059|13065|13064|13106|13087|13072..=13074 => { to.left=px(150); to.right=right; }
                13155|13154 => { to.left=right-(r.right-r.left); to.right=right; }
                13108 => { OffsetRect(&mut to,px(24),0); }
                13153 => { to.left+=px(24); to.right+=area.right-px(511); }
                13075|13076 => {
                    let dx=px(24).min((area.right-px(511)).max(0));
                    OffsetRect(&mut to,dx,0);
                }
                13057 => {}
                _ => return None,
            };
            items.push((child,r,to));
        }
        child = GetWindow(child,GW_HWNDNEXT);
    }
    // Decline unfamiliar templates and any extension that has added overlapping controls.
    for (i,&(_,_,a)) in items.iter().enumerate() {
        if a.left < 0 || a.top < 0 || a.right > area.right || a.bottom > area.bottom || a.right<=a.left
            || items[..i].iter().any(|&(_,_,b)| overlap(a,b)) { return None; }
    }
    Some(items)
}

fn overlap(a: RECT,b: RECT) -> bool {
    a.left<b.right && a.right>b.left && a.top<b.bottom && a.bottom>b.top
}

// Some Windows disk property sheets place the value 34 px inside its
// label at 150%. Preserve the device manager's heights and usable right edge.
unsafe fn hardware_layout(page: HWND, dpi: i32) -> Option<Vec<(HWND, RECT, RECT)>> {
    let px = |n: i32| (n*dpi+72)/144;
    let mut items = Vec::new();
    for id in 1414..=1419 {
        let label = id % 2 == 0;
        let h = GetDlgItem(page, id);
        if class(h) != if label { "Static" } else { "Edit" } { return None; }
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r) == 0 { return None; }
        MapWindowPoints(ptr::null_mut(), page, &mut r as *mut RECT as *mut POINT, 2);
        let mut to = r;
        if label {
            to.right = px(170);
        } else {
            to.left = px(182);
        }
        if to.right - to.left < px(if label { 115 } else { 246 })
            || items.iter().any(|&(_,_,other)| overlap(to,other)) { return None; }
        items.push((h,r,to));
    }
    Some(items)
}

pub(super) unsafe fn arrange(page: HWND, reset: bool) {
    if reset || !atmos::unified_windows() { restore(page); return; }
    let dpi = (GetDpiForWindow(page) as i32).max(1);
    let hardware = panel::hardware(page, GetAncestor(page, GA_ROOT));
    // Refresh removes the old caption icon on each palette change. The layout
    // can remain attached, but the replacement icon must use the new palette.
    if let Some(state) = attached(page) {
        if !hardware { install_icon(page, (*state).drive, dpi); }
        return;
    }
    let (drive,items) = if hardware {
        (false,hardware_layout(page,dpi))
    } else {
        let Some(drive) = kind(page) else { return };
        install_icon(page,drive,dpi);
        (drive,layout(page,drive,dpi))
    };
    let Some(items) = items else { return };
    let original = items.iter().map(|&(h,r,_)|(h,r)).collect();
    let state = Box::into_raw(Box::new(Layout{original,dpi,drive}));
    if SetWindowSubclass(page,Some(observer),THEME_ID,state as _) == 0 {
        drop(Box::from_raw(state)); return;
    }
    for (h,_,r) in items { place(h,r); }
}

unsafe extern "system" fn observer(h: HWND,m:u32,wp:WPARAM,lp:LPARAM,id:usize,data:usize)->LRESULT {
    if m == WM_NCDESTROY {
        RemoveWindowSubclass(h,Some(observer),id);
        drop(Box::from_raw(data as *mut Layout));
    }
    if m == WM_DPICHANGED_AFTERPARENT {
        restore(h);
        let result=DefSubclassProc(h,m,wp,lp);
        if IsWindow(h) != 0 { arrange(h,false); }
        return result;
    }
    DefSubclassProc(h,m,wp,lp)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drive_metadata_and_controls_never_collide() {
        for dpi in [96,120,144,168,192,240,288] {
            for width in [480,511,574,620] {
                let w=width*dpi/144;
                let h=585*dpi/144;
                for (i,&slot) in DRIVE.iter().enumerate() {
                    let r=bounds(slot,w,h);
                    assert!(r.left>=0 && r.right<=w && r.top>=0 && r.bottom<=h && r.bottom>r.top);
                    assert!(!DRIVE[..i].iter().any(|&b| overlap(r,bounds(b,w,h))));
                }
            }
        }
    }
}
