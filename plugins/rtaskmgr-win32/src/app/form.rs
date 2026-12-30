//! Settings and Insights share a centered column. Store measured rectangles in
//! content coordinates so a scroll only translates them once, after clamping.
use super::*;
use tok::{space, control, diameter};

#[derive(Clone)]
pub struct FormRow {
    pub rect: R,
    pub id: Option<SettingId>,
    title: &'static str,
    detail: String,
    title_h: i32,
    control: R,
    enabled: bool,
}

pub(super) fn form_column(g: &G, body: R) -> R {
    let w = (body.w() - 2 * g.dp(space::PAGE)).clamp(1, g.dp(tok::COL_MAX));
    let l = body.l + (body.w() - w) / 2;
    R::new(l, body.t + g.dp(tok::panel::CARD_GAP), l + w, body.b)
}

impl FormRow {
    pub fn segment(&self, i: i32) -> R {
        let r = self.control;
        let edge = |j| r.l + j * r.w() / 3;
        R::new(edge(i), r.t, edge(i + 1), r.b)
    }

    pub fn hit(&self, x: i32, y: i32) -> bool {
        self.enabled && if self.id == Some(SettingId::Theme) { self.control.contains(x, y) } else { self.rect.contains(x, y) }
    }

    fn paint(&self, g: &G, d: &Data, hot: bool, focus: bool) {
        let th = g.th;
        let r = self.rect;
        let pad = g.dp(tok::FORM_PAD);
        let Some(id) = self.id else {
            g.round(r, g.dp(diameter::GROUP), th.panel, th.contrast.then_some(th.text));
            g.text_wrapped(r.inset(pad), &self.detail, Font::Ui, th.text);
            return;
        };
        let ctl = self.control;
        let highlight = R::new(r.l + g.dp(tok::HIGHLIGHT_X), r.t + g.dp(space::TIGHT),
            r.r - g.dp(tok::HIGHLIGHT_X), r.b - g.dp(space::TIGHT));
        let bg = if hot { th.panel.lerp(th.text, tok::surface::ROW_HOVER) } else { th.panel };
        if hot || focus {
            g.round(highlight, g.dp(diameter::CONTROL), bg, focus.then_some(th.accent));
        }
        let right = ctl.l - g.dp(control::LABEL_GAP);
        let y = r.t + g.dp(space::SMALL);
        g.text_wrapped(R::new(r.l + pad, y, right, y + self.title_h), self.title, Font::Ui, if self.enabled { th.text } else { th.dim });
        g.text_wrapped(R::new(r.l + pad, y + self.title_h, right, r.b), &self.detail, Font::Small, th.dim.readable_on(bg));
        if id == SettingId::Theme {
            g.round(ctl, g.dp(diameter::CONTROL), th.field, th.contrast.then_some(th.track));
            for (i, s) in choices().iter().enumerate() {
                let segment = self.segment(i as i32);
                let selected = self.enabled && d.cfg.theme as usize == i;
                if selected {
                    g.round(segment.inset(g.dp(space::TIGHT / 2)), g.dp(diameter::SMALL_BUTTON), th.accent, None);
                }
                g.text_center(segment, s, Font::Compact, if selected { th.on_accent } else if self.enabled { th.text } else { th.dim });
            }
        } else {
            let on = setting_on(id, d);
            let color = if !self.enabled { th.track } else if on { th.accent } else { th.field };
            g.round(ctl, ctl.h(), color, (!on && self.enabled).then_some(th.track));
            let inner = ctl.inset(g.dp(control::SWITCH_INSET));
            let left = if on { inner.r - inner.h() } else { inner.l };
            let dot = R::new(left, inner.t, left + inner.h(), inner.b);
            let ink = if !self.enabled { th.panel } else if on { th.on_accent } else { th.dim };
            g.round(dot, dot.h(), ink, None);
        }
    }
}

impl Lay {
    pub(super) fn form(&mut self, g: &G, page: Page, d: &Data) {
        let col = form_column(g, self.body);
        let pad = g.dp(tok::FORM_PAD);
        let edge = g.dp(tok::GROUP_EDGE);
        let mut y = col.t;
        self.vbar = self.body;
        if page == Page::Settings {
            y += edge;
            for id in [SettingId::Theme, SettingId::Tray, SettingId::Autostart, SettingId::Etw, SettingId::GpuTemp, SettingId::AskEnd] {
                let (title, mut detail) = setting_text(id);
                let fixed = id == SettingId::Theme && theme_fixed();
                let locked = id == SettingId::Etw && !d.is_admin;
                if fixed { detail = theme_fixed_note().into(); }
                let (w, h) = if id == SettingId::Theme {
                    let label = choices().iter().map(|s| g.text_w(s, Font::Compact)).max().unwrap_or(0);
                    ((3 * (label + g.dp(space::GROUP))).min(col.w() / 2), g.dp(tok::FIELD_H))
                } else { (g.dp(control::SWITCH_W), g.dp(control::SWITCH_H)) };
                let text_w = col.w() - 2 * pad - w - g.dp(control::LABEL_GAP);
                let title_h = g.wrap_h(title, Font::Ui, text_w);
                let height = (title_h + g.wrap_h(&detail, Font::Small, text_w) + 2 * g.dp(space::SMALL)).max(g.dp(tok::ROW_H));
                let rect = R::new(col.l, y, col.r, y + height);
                let top = y + (height - h) / 2;
                let control = R::new(col.r - pad - w, top, col.r - pad, top + h);
                self.form_rows.push(FormRow { rect, id: Some(id), title, title_h, detail, control, enabled: !fixed && !locked });
                y += height;
            }
            y += edge;
        } else {
            for detail in d.hints() {
                let height = g.wrap_h(&detail, Font::Ui, col.w() - 2 * pad) + 2 * pad;
                let rect = R::new(col.l, y, col.r, y + height);
                self.form_rows.push(FormRow { rect, id: None, title: "", title_h: 0, detail, control: rect, enabled: false });
                y += height + g.dp(tok::panel::CARD_GAP);
            }
        }
        self.content_h = (y - self.body.t + g.dp(space::PAGE)) as f64;
    }

    pub(super) fn offset_form(&mut self, scroll: i32) {
        for card in &mut self.speed { card.offset(scroll); }
        for row in &mut self.form_rows {
            for r in [&mut row.rect, &mut row.control] {
                r.t -= scroll;
                r.b -= scroll;
            }
        }
    }

    pub(super) fn draw_form(&self, g: &G, ui: &Ui, d: &Data) {
        g.with_clip(self.body, || {
            if let (Some(first), Some(last)) = (self.form_rows.first(), self.form_rows.last()) {
                if first.id.is_some() {
                    let edge = g.dp(tok::GROUP_EDGE);
                    let r = R::new(first.rect.l, first.rect.t - edge, first.rect.r, last.rect.b + edge);
                    g.round(r, g.dp(diameter::GROUP), g.th.panel, g.th.contrast.then_some(g.th.text));
                }
            }
            for (i, row) in self.form_rows.iter().enumerate() {
                if i > 0 && row.id.is_some() {
                    let pad = g.dp(tok::FORM_PAD);
                    let r = row.rect;
                    let ink = if g.th.contrast { g.th.text } else { g.th.panel.lerp(g.th.text, tok::surface::RULE) };
                    g.fill(R::new(r.l + pad, r.t, r.r - pad, r.t + DIVIDER_PX), ink);
                }
                row.paint(g, d, ui.hit == Hit::Setting(i), ui.form_focus == Some(i));
            }
        });
        draw_vbar(g, self.vbar, self.content_h, ui.scroll, ui.drag.is_some() || ui.hit == Hit::VBar);
    }
}

fn choices() -> [&'static str; 3] {
    [t!("Светлая", "Light", ar: "فاتح", ja: "ライト", pt: "Claro", zh: "浅色", es: "Claro", de: "Hell", fr: "Clair", tr: "Açık", tw: "淺色", uk: "Світла", pl: "Jasny"), t!("Тёмная", "Dark", ar: "داكن", ja: "ダーク", pt: "Escuro", zh: "深色", es: "Oscuro", de: "Dunkel", fr: "Sombre", tr: "Koyu", tw: "深色", uk: "Темна", pl: "Ciemny"), t!("Системная", "System", ar: "النظام", ja: "システム", pt: "Sistema", zh: "系统", es: "Sistema", fr: "Système", tr: "Sistem", tw: "系統", uk: "Системна", de: "System", pl: "Systemowy")]
}

impl App {
    pub(super) fn form_key(&self, key: i32, held: bool) -> bool {
        let mut ui = self.ui.borrow_mut();
        let Some(lay) = &ui.lay else { return false };
        let available = || lay.form_rows.iter().enumerate().filter(|(_, row)| row.enabled);
        let cur = ui.form_focus;
        let next = match key {
            VK_DOWN => available().find(|(i, _)| cur.is_none_or(|n| *i > n)),
            VK_UP => available().rev().find(|(i, _)| cur.is_none_or(|n| *i < n)),
            VK_HOME => available().next(),
            VK_END => available().next_back(),
            VK_LEFT | VK_RIGHT | VK_RETURN | VK_SPACE => {
                let Some(i) = cur else { return false };
                let Some(row) = lay.form_rows.get(i).filter(|r| r.enabled) else { return false };
                if held { return true; }
                if row.id == Some(SettingId::Theme) {
                    let dir = if key == VK_LEFT { 2 } else { 1 };
                    let seg = (self.data.borrow().cfg.theme + dir) % 3;
                    drop(ui);
                    self.do_act(Act::SetTheme(seg));
                } else if key == VK_RETURN || key == VK_SPACE {
                    drop(ui);
                    self.on_setting(i, 0);
                }
                self.invalidate();
                return true;
            }
            _ => return false,
        };
        if let Some((i, row)) = next {
            let offset = (row.rect.t - lay.body.t).min(0) + (row.rect.b - lay.body.b).max(0);
            ui.form_focus = Some(i);
            ui.scroll += offset as f64;
            drop(ui);
            self.invalidate();
        }
        true
    }
}
