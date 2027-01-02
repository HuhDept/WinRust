//! Keep the setting name visible during validation. Instructions and errors
//! share the secondary slot and wrap only when they need another line.
use super::*;

fn labels(pr: &Prompt) -> (String, &'static str) {
    match pr {
        Prompt::CtxCustom => (
            tr!("rust_settings.ctx_add_custom").into(),
            tr!("rust_settings.ctx_custom_prompt"),
        ),
        Prompt::HotName => (
            tr!("rust_settings.hotspot_name").into(),
            tr!("rust_settings.up_to_32_bytes"),
        ),
        Prompt::HotPass => (
            tr!("rust_settings.hotspot_password").into(),
            tr!("rust_settings.8_63_ascii_characters"),
        ),
        Prompt::NightSchedule => (
            tr!("rust_settings.night_light_schedule_ui").into(),
            tr!("rust_settings.hh_mm_hh_mm_leave_blank"),
        ),
        Prompt::Ssid => (
            tr!("rust_settings.hidden_network_name").into(),
            "",
        ),
        Prompt::Proxy(false) => (
            tr!("rust_settings.proxy_address_ui").into(),
            tr!("rust_settings.host_port_leave_blank_to_remove"),
        ),
        Prompt::Proxy(true) => (
            tr!("rust_settings.pac_script_url").into(),
            tr!("rust_settings.leave_blank_to_remove"),
        ),
        Prompt::Dns(_) => (
            tr!("rust_settings.dns_servers").into(),
            tr!("rust_settings.primary_secondary_leave_blank_for_dhcp"),
        ),
        Prompt::Ipv4(_) => (
            tr!("rust_settings.ipv4_address_ui").into(),
            tr!("rust_settings.address_prefix_gateway_disconnects_for_1"),
        ),
        Prompt::EapUser(n) => (
            trf!("rust_settings.user_name_for", n.ssid),
            tr!("rust_settings.domain_name"),
        ),
        Prompt::Key(n, true) => (
            trf!("rust_settings.password_for", n.ssid),
            tr!("rust_settings.leave_blank_for_an_open_network"),
        ),
        Prompt::EapPass(n, _) | Prompt::Key(n, false) => (
            trf!("rust_settings.password_for", n.ssid),
            "",
        ),
    }
}

pub(super) struct Header<'a> {
    title: String,
    detail: &'a str,
    error: bool,
    name: RECT,
    note: RECT,
    stacked: bool,
}

impl Header<'_> {
    pub(super) fn paint(&self, ink: &mut Ink, t: &Theme) {
        let color = |c| winrust_common::ui::legible(c,t.banner(),surface::TEXT_TARGET);
        ink.bold(type_scale::BODY,&self.title,self.name,color(t.fg),DT_LEFT);
        if !self.detail.is_empty() {
            let flags = if self.stacked { DT_WORDBREAK } else { DT_LEFT };
            ink.body(type_scale::HELPER,self.detail,self.note,color(if self.error { t.bad } else { t.dim }),flags);
        }
    }
}

// Only the top edge changes for wrapping. The edit, buttons and caret never jump.
fn bounds(panel: &mut RECT, dpi: i32, title: i32, detail: i32, lines: i32) -> (RECT, RECT, bool) {
    let p = |v| v*dpi/96;
    let inner = inset(*panel,p(FORM_PAD));
    let gap = p(space::CONTROL);
    let width = inner.right-inner.left;
    let stacked = detail > 0 && title+gap+detail > width;
    let extra = if stacked { lines.clamp(1,3)*p(banner::TITLE) } else { 0 };
    panel.top -= extra;
    let name = RECT { top:inner.top-extra, bottom:inner.top-extra+p(banner::TITLE), ..inner };
    let note = if stacked {
        RECT { top:name.bottom, bottom:name.bottom+extra, ..inner }
    } else {
        RECT { left:(name.left+title+gap).min(name.right),..name }
    };
    (name,note,stacked)
}

pub(super) unsafe fn measure<'a>(dc: HDC, a: &'a App, pr: &Prompt, panel: &mut RECT) -> Header<'a> {
    let (title,hint) = labels(pr);
    let detail = a.msg.as_deref().unwrap_or(hint);
    let width = panel.right-panel.left-2*(FORM_PAD*a.dpi/96);
    let height = banner::TITLE*a.dpi/96;
    let px = |size: type_scale::Size| (size.px()*a.dpi as f32/96.0).round() as i32;
    let face = winrust_common::style::ui_face();
    let line = |s: &str, size, weight, font| {
        if s.is_empty() { return (0,0); }
        winrust_common::dwrite::measure_line(s,face,weight,px(size),height).unwrap_or_else(|| unsafe {
            let w = text_width(dc,font,s);
            let mut tm = TEXTMETRICW::default();
            GetTextMetricsW(dc,&mut tm);
            (w,(height-tm.tmHeight)/2+tm.tmAscent)
        })
    };
    let saved = unsafe { SaveDC(dc) };
    let (title_w,base) = line(&title,type_scale::BODY,type_scale::SEMIBOLD,a.fonts[4]);
    let (detail_w,helper_base) = line(detail,type_scale::HELPER,type_scale::REGULAR,a.fonts[3]);
    let lines = if title_w+detail_w+space::CONTROL*a.dpi/96 > width && !detail.is_empty() {
        unsafe {
            SelectObject(dc,a.fonts[3] as _);
            let text_h = winrust_common::dwrite::measure_text(dc,detail,width.max(1),DT_NOPREFIX|DT_WORDBREAK).1;
            (text_h+height-1)/height.max(1)
        }
    } else { 1 };
    unsafe { RestoreDC(dc,saved); }
    let (name,mut note,stacked) = bounds(panel,a.dpi,title_w,detail_w,lines);
    if !stacked && !detail.is_empty() {
        note.top += base-helper_base;
        note.bottom += base-helper_base;
    }
    Header {title,detail,error:a.msg.is_some(),name,note,stacked}
}

pub(crate) unsafe fn hit_panel(hwnd: HWND, panel: &mut RECT) {
    unsafe {
        let dc = GetDC(hwnd);
        APP.with_borrow(|a| {
            if let Some(pr) = &a.prompt { measure(dc,a,pr,panel); }
        });
        ReleaseDC(hwnd,dc);
    }
}

#[test]
fn instructions_wrap_upward_without_moving_the_field() {
    for dpi in [96,120,144,168,192] {
        let layout = super::prompt_layout(950*dpi/96,560*dpi/96,dpi);
        let mut panel = layout.panel;
        let (title,detail,stacked) = bounds(&mut panel,dpi,110,160,1);
        assert!(!stacked && title.top == detail.top && panel.top == layout.panel.top);
        let (name,note,stacked) = bounds(&mut panel,dpi,180,2000,2);
        assert!(stacked && panel.top < layout.panel.top);
        assert!(name.bottom <= note.top && note.bottom == title.bottom && note.bottom < layout.field.top);
        assert_eq!(layout.panel.bottom,panel.bottom);
    }
}

#[test]
fn inline_hints_and_errors_share_the_title_baseline() {
    use winrust_common::{dwrite::measure_line, style::ui_face};
    let dc = unsafe { CreateCompatibleDC(std::ptr::null_mut()) };
    assert!(!dc.is_null());
    for dpi in [96,120,144,168,192] {
        let height = banner::TITLE*dpi/96;
        let baseline = |text: &str, size: type_scale::Size, weight| {
            let px = (size.px()*dpi as f32/96.0).round() as i32;
            measure_line(text,ui_face(),weight,px,height).unwrap().1
        };
        for (pr,msg) in [(Prompt::Dns(String::new()),None),(Prompt::Proxy(false),Some("Not a valid address".into()))] {
            let a = App { dpi, msg, ..App::default() };
            let mut layout = super::prompt_layout(950*dpi/96,560*dpi/96,dpi);
            let header = unsafe { measure(dc,&a,&pr,&mut layout.panel) };
            assert!(!header.stacked && !header.detail.is_empty());
            let title = baseline(&header.title,type_scale::BODY,type_scale::SEMIBOLD);
            let detail = baseline(header.detail,type_scale::HELPER,type_scale::REGULAR);
            assert_eq!(header.name.top+title,header.note.top+detail,"dpi {dpi}");
            assert!(header.note.bottom < layout.field.top);
        }
    }
    unsafe { DeleteDC(dc); }
}
