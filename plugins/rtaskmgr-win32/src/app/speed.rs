//! Speed items disclose their descriptions. Only an explicit action can change a setting.
use super::*;
use crate::boost::{Id, State};
use tok::{diameter, panel, space};

#[derive(Clone)]
pub struct Card {
    pub rect: R,
    head: R,
    title: R,
    status: R,
    detail: Option<R>,
    action: Option<(R, Btn, &'static str)>,
}

impl Card {
    pub(super) fn offset(&mut self, scroll: i32) {
        let shift = |r: &mut R| { r.t -= scroll; r.b -= scroll; };
        for r in [&mut self.rect, &mut self.head, &mut self.title, &mut self.status] { shift(r); }
        if let Some(r) = self.detail.as_mut() { shift(r); }
        if let Some((r, ..)) = self.action.as_mut() { shift(r); }
    }
}

fn icon(key: &str) -> char {
    match Id::from_key(key) {
        Some(Id::Game) => '\u{E7FC}',
        Some(Id::Work) => '\u{E821}',
        Some(Id::MemNow) => '\u{E74D}',
        Some(Id::MemAuto) => '\u{E90F}',
        Some(Id::Calm) => '\u{E945}',
        Some(Id::Shell) => '\u{E8A7}',
        Some(Id::Updaters) => '\u{E895}',
        Some(Id::Defender) => '\u{EA18}',
        Some(Id::Ntfs) => '\u{EDA2}',
        Some(Id::Dns) => '\u{E774}',
        Some(Id::Background) => '\u{E81E}',
        Some(Id::Vbs) => '\u{E72E}',
        None => '\u{E713}',
    }
}

pub(super) fn action(row: &Row) -> Option<Btn> {
    match row.boost_state.as_ref()? {
        State::On => Some(Btn::BoostOff),
        State::Off | State::Info(_) => Some(Btn::BoostOn),
        _ => None,
    }
}

fn common_status(ui: &Ui) -> Option<&str> {
    let first = ui.rows.first()?;
    (matches!(first.boost_state, Some(State::Unavailable(_)))
        && ui.rows.iter().all(|r| r.boost_state == first.boost_state)).then(|| first.cells[1].as_str())
}

impl Lay {
    pub(super) fn reveal_speed_card(&self, g: &G, ui: &mut Ui) {
        let Some(i) = ui.rows.iter().position(|r| ui.sel.as_ref() == Some(&r.key)) else { return };
        let Some(card) = self.speed.get(i) else { return };
        let pad = g.dp(panel::CARD_GAP);
        let r = if ui.speed_action_focus { card.action.map_or(card.head, |a| a.0) }
            else if card.rect.h() + 2 * pad > self.body.h() { card.head } else { card.rect };
        let top = r.t - self.body.t - pad;
        let bottom = r.b - self.body.b + pad;
        ui.scroll = ui.scroll.clamp(bottom.min(top) as f64, top as f64);
    }

    pub(super) fn speed_cards(&mut self, g: &G, ui: &Ui) {
        let col = form::form_column(g, self.body);
        let gap = g.dp(panel::CARD_GAP);
        let pad = g.dp(tok::FORM_PAD);
        let icon = g.dp(tok::nav::ICON_SLOT);
        let (left, right) = (col.l + pad + icon, col.r - pad);
        let mut y = col.t;
        self.vbar = self.body;
        let notice = common_status(ui);
        if let Some(text) = notice {
            y += g.wrap_h(text, Font::Ui, col.w() - 2 * pad) + gap;
        }
        let labels = page_buttons(Page::Boost);
        for row in &ui.rows {
            let open = ui.expanded.contains(&format!("speed/{}", row.key));
            let status_w = if notice.is_some() { 0 } else { g.text_w(&row.cells[1], Font::Small).min(col.w() / 3) };
            let split = right - icon - status_w;
            let tw = (split - gap - left).max(1);
            let title_h = g.wrap_h(&row.cells[0], Font::Semibold, tw);
            let status_h = if status_w > 0 { g.wrap_h(&row.cells[1], Font::Small, status_w) } else { 0 };
            let h = g.dp(tok::ROW_H).max(title_h.max(status_h) + 2 * gap);
            let head = R::new(col.l, y, col.r, y + h);
            let centered = |x, w, height| {
                let top = y + (h - height) / 2;
                R::new(x, top, x + w, top + height)
            };
            let title = centered(left, tw, title_h);
            let status = centered(split, status_w, status_h);
            y += h;
            let detail = open.then(|| {
                let r = R::new(left, y, right, y + g.wrap_h(&row.cells[2], Font::Ui, right - left));
                y = r.b + pad;
                r
            });
            let button = action(row).filter(|_| open).and_then(|btn| {
                let (_, label, _) = labels.iter().find(|(b, ..)| *b == btn)?;
                let label = if Id::from_key(&row.key) == Some(Id::MemNow) { Id::MemNow.title() } else { *label };
                let w = (g.text_w(label, Font::Ui) + 2 * pad).clamp(g.dp(tok::dialog::BUTTON), (right - left).max(g.dp(tok::dialog::BUTTON)));
                let r = R::new(right - w, y, right, y + g.dp(tok::FIELD_H));
                y = r.b + pad;
                Some((r, btn, label))
            });
            self.speed.push(Card { rect: R::new(col.l, head.t, col.r, y), head, title, status, detail, action: button });
            y += gap;
        }
        self.content_h = (y - gap + g.dp(space::PAGE) - self.body.t) as f64;
    }

    pub(super) fn speed_hit(&self, x: i32, y: i32) -> Hit {
        if !self.body.contains(x, y) { return Hit::None; }
        for (i, c) in self.speed.iter().enumerate() {
            if !c.rect.contains(x, y) { continue; }
            if c.head.contains(x, y) { return Hit::Speed(i); }
            if c.action.is_some_and(|(r, ..)| r.contains(x, y)) { return Hit::SpeedAction(i); }
            return Hit::SpeedDetail(i);
        }
        Hit::None
    }

    pub(super) fn draw_speed(&self, g: &G, ui: &Ui) {
        let th = g.th;
        let pad = g.dp(tok::FORM_PAD);
        let gap = g.dp(panel::CARD_GAP);
        g.with_clip(self.body, || {
            if let (Some(text), Some(first)) = (common_status(ui), self.speed.first()) {
                let bottom = first.rect.t - gap;
                let top = bottom - g.wrap_h(text, Font::Ui, first.rect.w() - 2 * pad);
                g.text_wrapped(R::new(first.rect.l + pad, top, first.rect.r - pad, bottom), text, Font::Ui, th.dim);
            }
            for (i, (c, row)) in self.speed.iter().zip(&ui.rows).enumerate() {
                if c.rect.b <= self.body.t || c.rect.t >= self.body.b { continue; }
                let focused = ui.row_focus && ui.sel.as_ref() == Some(&row.key);
                let bg = if ui.hit == Hit::Speed(i) { th.panel.lerp(th.text, tok::surface::ROW_HOVER) } else { th.panel };
                let outline = if focused && !ui.speed_action_focus { Some(th.accent) } else { th.contrast.then_some(th.text) };
                g.round(c.rect, g.dp(diameter::GROUP), bg, outline);
                let head = c.head;
                let ir = R::new(head.l + pad, head.t, c.title.l - gap, head.b);
                g.glyph(ir, icon(&row.key), th.text, false);
                g.text_wrapped(c.title, &row.cells[0], Font::Semibold, th.text);
                if c.status.w() > 0 {
                    g.text_wrapped(c.status, &row.cells[1], Font::Small, th.dim.readable_on(bg));
                }
                let arrow = R::new(c.status.r + gap, head.t, head.r - pad, head.b);
                g.glyph(arrow, if c.detail.is_some() { '\u{E70E}' } else { '\u{E70D}' }, th.text, true);
                if let Some(r) = c.detail {
                    g.text_wrapped(r, &row.cells[2], Font::Ui, th.dim.readable_on(bg));
                }
                if let Some((r, _, text)) = c.action {
                    let hot = ui.hit == Hit::SpeedAction(i);
                    let fill = if hot { th.field.lerp(th.text, tok::surface::ROW_HOVER) } else { th.field };
                    let edge = if focused && ui.speed_action_focus { Some(th.accent) } else { th.contrast.then_some(th.text) };
                    g.round(r, g.dp(diameter::CONTROL), fill, edge);
                    g.text_center(r.inset(g.dp(space::TIGHT)), text, Font::Ui, th.text.readable_on(fill));
                }
            }
        });
        draw_vbar(g, self.vbar, self.content_h, ui.scroll, ui.drag.is_some() || ui.hit == Hit::VBar);
    }
}

impl App {
    pub(super) fn speed_toggle(&self, i: usize, open: Option<bool>) {
        let mut ui = self.ui.borrow_mut();
        let Some(key) = ui.rows.get(i).map(|r| r.key.clone()) else { return };
        let id = format!("speed/{key}");
        ui.sel = Some(key);
        ui.reveal_speed = true;
        ui.speed_action_focus = false;
        if open.unwrap_or_else(|| !ui.expanded.contains(&id)) { ui.expanded.insert(id); }
        else { ui.expanded.remove(&id); }
    }

    pub(super) fn speed_action(&self, i: usize) {
        let mut ui = self.ui.borrow_mut();
        let Some((_, btn, _)) = ui.lay.as_ref().and_then(|l| l.speed.get(i)).and_then(|c| c.action) else { return };
        let Some(row) = ui.rows.get(i).filter(|r| action(r) == Some(btn)) else { return };
        ui.sel = Some(row.key.clone());
        ui.speed_action_focus = false;
        drop(ui);
        self.do_act(if btn == Btn::BoostOn { Act::BoostOn } else { Act::BoostOff });
    }

    pub(super) fn speed_tab(&self, back: bool) {
        let mut ui = self.ui.borrow_mut();
        let on_item = ui.sel.as_ref().and_then(|k| ui.rows.iter().position(|r| &r.key == k));
        if let Some(i) = on_item {
            let button = ui.lay.as_ref().and_then(|l| l.speed.get(i)).is_some_and(|c| c.action.is_some());
            if button && ui.speed_action_focus == back {
                ui.speed_action_focus = !back;
                ui.reveal_speed = true;
                ui.row_focus = true;
                drop(ui);
                self.invalidate();
                return;
            }
        }
        drop(ui);
        self.speed_key(if back { VK_UP } else { VK_DOWN }, false);
    }

    pub(super) fn speed_key(&self, vk: i32, held: bool) {
        let mut ui = self.ui.borrow_mut();
        if ui.rows.is_empty() { return; }
        let last = ui.rows.len() - 1;
        let cur = ui.sel.as_ref().and_then(|k| ui.rows.iter().position(|r| &r.key == k));
        let step = ui.lay.as_ref().map_or(1, |l| l.speed.iter().filter(|c| c.head.t >= l.body.t && c.head.b <= l.body.b).count().max(1));
        let i = match vk {
            VK_DOWN | VK_NEXT => cur.map_or(0, |i| (i + if vk == VK_NEXT { step } else { 1 }).min(last)),
            VK_UP | VK_PRIOR => cur.map_or(last, |i| i.saturating_sub(if vk == VK_PRIOR { step } else { 1 })),
            VK_HOME => 0,
            VK_END => last,
            VK_LEFT | VK_RIGHT | VK_RETURN | VK_SPACE => {
                if held { return; }
                let Some(i) = cur else { return };
                let button = ui.speed_action_focus && matches!(vk, VK_RETURN | VK_SPACE);
                ui.row_focus = true;
                drop(ui);
                if button { self.speed_action(i); }
                else { self.speed_toggle(i, match vk { VK_LEFT => Some(false), VK_RIGHT => Some(true), _ => None }); }
                self.invalidate();
                return;
            }
            _ => return,
        };
        ui.sel = Some(ui.rows[i].key.clone());
        ui.reveal_speed = true;
        ui.row_focus = true;
        ui.speed_action_focus = false;
        drop(ui);
        self.invalidate();
    }
}
