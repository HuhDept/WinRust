//! Group surfaces and aligned key combinations.
use super::*;
use sc::Action;

impl Canvas<'_> {
    pub(super) unsafe fn list(&mut self, items: &[Item]) {
        let (a,t) = (self.a,self.t);
        let (l,r) = column(self.w);
        let clip = self.rect([l,HEAD+1,r,self.h]);
        let saved = SaveDC(self.dc);
        IntersectClipRect(self.dc,clip.left,clip.top,clip.right,clip.bottom);
        let old = std::mem::replace(&mut self.ink.clip,clip);
        if items.is_empty() {
            self.ink.bold(type_scale::SECTION, if a.query.is_empty() { labels::unavailable() } else { labels::empty() },
                self.rect([l,HEAD+ROW_H,r,HEAD+2*ROW_H]), t.fg, DT_CENTER);
            if !a.query.is_empty() { self.button(Hit::Clear,labels::clear(),empty_rect(self.w),false); }
        }
        let mut y = ROWS_TOP-a.scroll;
        for (i,item) in items.iter().enumerate() {
            if y >= self.h { break; }
            match *item {
                Item::Header(title,global) => {
                    let top = y + ROW_H;
                    let n = items[i+1..].iter().take_while(|i| matches!(i, Item::Action(_))).count() as i32;
                    let end = top + 2*GROUP_EDGE + n*ROW_H;
                    if end > HEAD {
                        self.fill([l,top,r,end],t.group(),diameter::GROUP);
                    }
                    let scope = if global { labels::global() } else { labels::local() };
                    let (title,scope) = if a.nav.is_some_and(|tool| labels::tool(tool) == title) {
                        (scope,"")
                    } else { (title,scope) };
                    let right = r-FORM_PAD;
                    let split = right-self.width(scope,3)-space::SMALL;
                    self.ink.bold(type_scale::SECTION,title,self.rect([l+FORM_PAD,y+space::TIGHT,split-space::COMPACT,top]),t.fg,DT_LEFT);
                    self.ink.body(type_scale::CAPTION,scope,self.rect([split,y+space::TIGHT,right,top]),t.dim,DT_RIGHT);
                }
                Item::Action(act) if y+ROW_H > HEAD => {
                    if matches!(i.checked_sub(1).and_then(|k| items.get(k)),Some(Item::Action(_))) { self.rule(l+FORM_PAD,r-FORM_PAD,y,t.group()); }
                    self.action(act,l,r,y);
                }
                _ => {}
            }
            y += item_height(item);
        }
        self.ink.clip = old;
        RestoreDC(self.dc,saved);
    }

    fn action(&mut self, act: Action, l: i32, r: i32, y: i32) {
        let (a,t) = (self.a,self.t);
        let recording = a.recording == Some(act);
        let picked = a.row == Some(act);
        let bar = [l+HIGHLIGHT_X,y+space::TIGHT,r-HIGHLIGHT_X,y+ROW_H-space::TIGHT];
        if picked || recording || self.hot(Hit::Row(act)) || self.hot(Hit::RowReset(act)) {
            self.fill(bar,mix(t.group(),t.fg,surface::ROW_HOVER),diameter::CONTROL);
            if picked || recording { self.focus(bar); }
        }
        let left = l+FORM_PAD;
        let mut right = r-FORM_PAD;
        let cur = a.table[act as usize];
        let mut sub = None;
        if recording {
            for (hit, rect) in rec_buttons(r,y) {
                let label = match hit { Hit::RecCancel => labels::cancel(), Hit::RecDisable => labels::disable(), _ => "+ Win" };
                self.button(hit,label,rect,hit == Hit::RecWin && a.rec_win);
                right = rect[0];
            }
            let mods = a.rec_mods | if a.rec_win { sc::MOD_WIN } else { 0 };
            let names = [(sc::MOD_WIN,"Win"),(sc::MOD_CONTROL,"Ctrl"),(sc::MOD_ALT,"Alt"),(sc::MOD_SHIFT,"Shift")];
            let prefix = names.iter().filter_map(|&(bit,name)| (mods & bit != 0).then_some(name)).collect::<Vec<_>>().join(" + ");
            sub = Some((if prefix.is_empty() { labels::record().to_string() } else { format!("{prefix} + …") },t.accent));
        } else {
            let other = sc::conflict_with(act, cur, &a.table, |tool| a.installed[tool_idx(tool)]);
            if let Some(o) = other {
                sub = Some((format!("⚠ {} · {}",labels::tool(o.tool()),o.label()),t.warn));
            }
            if cur.is_none() {
                let label = cur.display();
                let w = self.width(&label,0);
                self.ink.body(type_scale::COMPACT,&label,self.rect([right-w,y,right,y+ROW_H]),t.dim,DT_RIGHT);
                right -= w;
            } else {
                let keys = cur.parts();
                let max = (right-left)/2;
                let widths: Vec<_> = keys.iter().map(|s| (self.width(s,4)+space::CONTROL).max(KEY_H)).collect();
                let total = widths.iter().sum::<i32>() + (keys.len() as i32-1)*space::PANEL;
                if total > max {
                    let s = cur.display();
                    let w = (self.width(&s,0)+space::SMALL).min(max + space::PAGE);
                    self.ink.body(type_scale::COMPACT,&s,self.rect([right-w,y,right,y+ROW_H]),t.fg,DT_RIGHT);
                    right -= w;
                } else {
                    for (i,(key,width)) in keys.iter().zip(widths).rev().enumerate() {
                        if i != 0 {
                            self.ink.body(type_scale::CAPTION,"+",self.rect([right-space::PANEL,y,right,y+ROW_H]),t.dim,DT_CENTER);
                            right -= space::PANEL;
                        }
                        let top = y+(ROW_H-KEY_H)/2;
                        let cap = [right-width,top,right,top+KEY_H];
                        self.fill(cap,t.field(),diameter::SMALL_BUTTON);
                        self.ink.bold(type_scale::DETAIL,key,self.rect(cap),t.fg,DT_CENTER);
                        right -= width;
                    }
                }
            }
            if cur != act.default() {
                let rect = row_reset_rect(right,y);
                self.resets.push((act,rect));
                if self.hot(Hit::RowReset(act)) { self.fill(rect,t.field(),diameter::CONTROL); }
                self.ink.icon(glyph_size::ACTION,"\u{E7A7}",self.rect(rect),t.accent,DT_CENTER);
                right = rect[0];
            }
        }
        let label = act.label();
        let end = right-space::CONTROL;
        if let Some((msg,col)) = sub {
            self.ink.body(type_scale::BODY,label,self.rect([left,y+control::HINT_INSET,end,y+control::LABEL_BOTTOM]),t.fg,DT_LEFT);
            self.ink.body(type_scale::HELPER,&msg,self.rect([left,y+control::HINT_TOP,end,y+ROW_H-control::HINT_INSET]),col,DT_LEFT);
        } else {
            self.ink.body(type_scale::BODY,label,self.rect([left,y,end,y+ROW_H]),t.fg,DT_LEFT);
        }
    }
}
