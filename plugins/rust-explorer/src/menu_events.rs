use super::*;

impl Panel for Page {
    fn init(&mut self, u: &mut Ui) {
        unsafe {
            u.frame(caption(), 944, 634);
            u.title(7, caption(), [24, 18, 880, 32]);
            for (i, t) in [files(), folders(), background()].iter().enumerate() {
                u.add(
                    10 + i as i32,
                    "BUTTON",
                    t,
                    [24 + 302 * i as i32, 62, 292, 46],
                    WS_TABSTOP | BS_AUTORADIOBUTTON as u32 | BS_PUSHLIKE as u32,
                );
            }
            u.send(10, BM_SETCHECK, 1, 0);
            u.title(14, available(), [24, 132, 425, 32]);
            u.title(15, pinned(), [488, 132, 430, 32]);
            u.edit(16, "", [24, 174, 430, 38], 120);
            u.send(16, EM_SETCUEBANNER, 1, wide(search()).as_ptr() as _);
            u.label(17, order(), [488, 180, 430, 36]);
            self.icons = ImageList_Create(u.px(28), u.px(34), ILC_COLOR32, 4, 4);
            for (id, x, t) in [(30, 24, available()), (31, 488, pinned())] {
                u.add(
                    id,
                    "SysListView32",
                    t,
                    [x, 222, 430, 268],
                    WS_TABSTOP
                        | WS_BORDER
                        | LVS_SHAREIMAGELISTS
                        | LVS_REPORT
                        | LVS_NOCOLUMNHEADER
                        | LVS_SINGLESEL
                        | LVS_SHOWSELALWAYS,
                );
                u.send(id, LVM_SETIMAGELIST, LVSIL_SMALL as _, self.icons as _);
                let col = LVCOLUMNW {
                    mask: LVCF_WIDTH,
                    cx: u.px(398),
                    ..Default::default()
                };
                u.send(id, LVM_INSERTCOLUMNW, 0, &col as *const _ as _);
                u.send(
                    id,
                    LVM_SETEXTENDEDLISTVIEWSTYLE,
                    0,
                    (LVS_EX_FULLROWSELECT
                        | LVS_EX_DOUBLEBUFFER
                        | if id == 30 { LVS_EX_CHECKBOXES } else { 0 }) as _,
                );
                if !u.hc {
                    for (msg, col) in [
                        (LVM_SETBKCOLOR, u.bg()),
                        (LVM_SETTEXTBKCOLOR, u.bg()),
                        (LVM_SETTEXTCOLOR, u.fg()),
                    ] {
                        u.send(id, msg, 0, col as _);
                    }
                }
            }
            SetWindowSubclass(u.get(31), Some(keys), 1, 0);
            u.btn(20, &format!("＋  {}", add()), [24, 502, 266, 44]);
            u.btn(21, "↑", [488, 502, 64, 44]);
            u.btn(22, "↓", [558, 502, 64, 44]);
            u.btn(23, &format!("⋯  {}", more()), [632, 502, 286, 44]);
            u.btn(24, reset(), [24, 570, 266, 46]);
            u.btn(2, cancel(), [548, 570, 176, 46]);
            u.btn(1, apply(), [738, 570, 180, 46]);
            self.load(u);
            SetTimer(u.h, 1, 120, None);
        }
    }
    fn event(&mut self, u: &mut Ui, m: u32, w: usize, l: isize) -> bool {
        unsafe {
            match m {
                WM_TIMER => {
                    if let Ok(pages) = self.rx.try_recv() {
                        KillTimer(u.h, 1);
                        for (i, p) in pages.into_iter().enumerate() {
                            for n in p {
                                if !self.data[i].iter().any(|r| r.name == n) {
                                    self.data[i].push(Row {
                                        name: n,
                                        path: String::new(),
                                        on: false,
                                    });
                                }
                            }
                        }
                        self.load(u);
                    }
                }
                WM_COMMAND => match w {
                    10..=12 => {
                        self.scope = w - 10;
                        u.set(16, "");
                        self.load(u);
                    }
                    20 => self.modify(u, None),
                    21 | 22 => {
                        let p = selected(u, 31);
                        self.shift(
                            u,
                            p,
                            if w == 21 {
                                p.saturating_sub(1)
                            } else {
                                p.saturating_add(1)
                            },
                        );
                    }
                    23 => self.actions(u),
                    24 => {
                        let page = &mut self.data[self.scope];
                        page.retain(|r| r.path.is_empty());
                        for r in page.iter_mut() {
                            r.on = self.scope != 2 && r.name == "7-Zip"
                        }
                        if self.scope != 2 && !page.iter().any(|r| r.on) {
                            page.insert(
                                0,
                                Row {
                                    name: "7-Zip".into(),
                                    path: String::new(),
                                    on: true,
                                },
                            )
                        }
                        self.load(u);
                    }
                    1 => {
                        if save(&self.raw, &self.data).is_ok() {
                            u.close(true)
                        } else {
                            u.info(failed())
                        }
                    }
                    _ if w & 65535 == 16 && w >> 16 == EN_CHANGE as usize => self.load(u),
                    _ => return false,
                },
                WM_NOTIFY => {
                    let n = &*(l as *const NMHDR);
                    match (n.idFrom, n.code) {
                        (30, LVN_ITEMCHANGED) => {
                            let e = &*(l as *const NMLISTVIEW);
                            if e.uChanged & LVIF_STATE != 0
                                && (e.uNewState ^ e.uOldState) & LVIS_STATEIMAGEMASK != 0
                            {
                                if let Some(&i) = self.left.get(e.iItem as usize) {
                                    self.data[self.scope][i].on = e.uNewState >> 12 == 2;
                                    self.refresh(u);
                                }
                            }
                        }
                        (31, NM_DBLCLK) | (31, NM_RCLICK) => self.actions(u),
                        (31, LVN_BEGINDRAG) => {
                            self.drag = Some((*(l as *const NMLISTVIEW)).iItem as usize);
                            SetCapture(u.h);
                        }
                        (31, LVN_KEYDOWN) => {
                            let k = (*(l as *const NMLVKEYDOWN)).wVKey;
                            if GetKeyState(VK_MENU as _) < 0 && (k == VK_UP || k == VK_DOWN) {
                                let p = selected(u, 31);
                                self.shift(
                                    u,
                                    p,
                                    if k == VK_UP {
                                        p.saturating_sub(1)
                                    } else {
                                        p.saturating_add(1)
                                    },
                                );
                                SetWindowLongPtrW(u.h, DWLP_MSGRESULT as _, 1);
                                return true;
                            }
                        }
                        _ => return false,
                    }
                }
                WM_LBUTTONUP if self.drag.is_some() => {
                    let a = self.drag.take().unwrap();
                    ReleaseCapture();
                    let mut info = LVHITTESTINFO::default();
                    GetCursorPos(&mut info.pt);
                    windows_sys::Win32::Graphics::Gdi::ScreenToClient(u.get(31), &mut info.pt);
                    let b = u.send(31, LVM_HITTEST, 0, &mut info as *mut _ as _) as usize;
                    self.shift(u, a, b);
                }
                WM_CAPTURECHANGED => self.drag = None,
                _ => return false,
            }
            false
        }
    }
}
