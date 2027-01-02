//! Sidebar, page header and inline search.
use super::*;

impl Canvas<'_> {
    pub(super) fn sidebar(&mut self) {
        let (a,t) = (self.a,self.t);
        let side = if t.contrast { t.bg } else { mix(t.bg,t.nav_tint(),0.03) };
        self.fill([0,0,SIDE,self.h+1], side, 0);
        let edge = self.px(SIDE);
        unsafe { shape(self.dc, RECT { left: edge-1, right: edge, top: 0, bottom: self.px(self.h+1) }, t.sep, 0); }
        let l = space::PANEL;
        let r = SIDE-l;
        let top = space::SMALL;
        let bot = nav::SEARCH.0-space::TIGHT;
        self.ink.icon(glyph_size::TILE, "\u{E765}", self.rect([l,top,l+nav::ICON_SLOT,bot]), t.accent, DT_CENTER);
        self.ink.bold(type_scale::APP_TITLE, labels::title(), self.rect([l+nav::ICON_SLOT,top,r,bot]), t.fg, DT_LEFT);
        self.search();
        let tools = sidebar_tools(&a.installed,a.show_all);
        for i in 0..=tools.len() {
            let tool = i.checked_sub(1).map(|k| tools[k]);
            let active = tool == a.nav;
            let hit = Hit::Nav(i);
            let row = nav_rect(i);
            let [l,y,r,b] = row;
            if active || self.hot(hit) {
                let color = if active && t.contrast { t.accent } else {
                    mix(side,t.nav_tint(),if active { surface::NAV_SELECTION } else { surface::OPTION_HOVER })
                };
                self.fill(row,color,diameter::CONTROL);
            }
            let fg = if active && t.contrast { t.on_accent } else { t.fg };
            let icon = if active && !t.contrast { t.accent } else { fg };
            self.ink.icon(glyph_size::NAV, tool.map_or("\u{E8FD}",Tool::glyph),
                self.rect([l,y,l+nav::ICON_SLOT,b]),icon,DT_CENTER);
            let text = tool.map_or_else(labels::all,labels::tool);
            let off = tool.is_some_and(|v| !a.installed[tool_idx(v)]);
            let count = sc::ALL.iter().filter(|act| tool.is_none_or(|v| v == act.tool()) &&
                (a.show_all || a.installed[tool_idx(act.tool())]) && matches_filter(a, **act)).count();
            let end = r-space::COMPACT;
            let badge = if off { labels::unavailable().into() } else if count == 0 { String::new() } else { count.to_string() };
            let width = self.width(&badge,3);
            self.ink.body(type_scale::CAPTION, &badge, self.rect([end-width-space::TIGHT,y,end,b]),
                if active && t.contrast { fg } else { t.dim }, DT_RIGHT);
            self.ink.body(type_scale::COMPACT,text,self.rect([l+nav::ICON_SLOT,y,end-width-space::CONTROL,b]),fg,DT_LEFT);
            if a.focus == Some(hit) { self.focus(row); }
        }
        let [l,y,r,b] = show_all_rect(self.h);
        self.rule(0,SIDE,y,side);
        let mid = (y+b)/2;
        let x = r-space::COMPACT-control::SWITCH_W;
        self.ink.body(type_scale::COMPACT,labels::toggle(),self.rect([l+space::COMPACT,y,x-space::CONTROL,b]),t.fg,DT_LEFT);
        let h = control::SWITCH_H;
        let w = control::SWITCH_W;
        let i = control::SWITCH_INSET;
        let track = if a.show_all { t.accent } else { t.track() };
        self.fill([x,mid-h/2,x+w,mid+h/2],track,h);
        let dx = if a.show_all { w-h } else { 0 };
        let inset = if self.hot(Hit::ShowAll) { i-1 } else { i };
        self.fill([x+dx+inset,mid-h/2+inset,x+dx+h-inset,mid+h/2-inset],ui::legible(t.bg,track,surface::CONTROL_TARGET),h);
        if a.focus == Some(Hit::ShowAll) { self.focus([l,y,r,b-space::TIGHT]); }
    }

    fn search(&mut self) {
        let (a,t) = (self.a,self.t);
        let [l,y,r,b] = search_rect();
        let fill = if t.light { t.group() } else { t.field() };
        self.fill(search_rect(),fill,diameter::CONTROL);
        self.ink.icon(glyph_size::ACTION,"\u{E721}",self.rect([l,y,l+nav::SEARCH_ICON,b]),t.dim,DT_CENTER);
        let x = l + nav::SEARCH_ICON;
        if !a.search_focused {
            if a.query.is_empty() {
                let hint = r - nav::HINT_START;
                self.ink.body(type_scale::COMPACT,labels::search(),self.rect([x,y,hint,y+FIELD_H]),t.dim,DT_LEFT);
                self.ink.body(type_scale::CAPTION,"Ctrl+K",self.rect([hint,y,r-nav::HINT_END,b]),t.dim,DT_RIGHT);
            } else {
                self.ink.body(type_scale::COMPACT,&a.query,self.rect([x,y,clear_rect()[0],b]),t.fg,DT_LEFT);
            }
        } else { self.focus(search_rect()); }
        if !a.query.is_empty() {
            self.ink.icon(glyph_size::CHEVRON,"\u{E711}",self.rect(clear_rect()),if self.hot(Hit::Clear) {t.fg} else {t.dim},DT_CENTER);
        }
    }

    pub(super) fn header(&mut self, items: &[Item]) {
        let (a,t) = (self.a,self.t);
        let (l,r) = column(self.w);
        let n = changed(a,items).len();
        let mut right = r;
        if n > 0 {
            let reset = reset_rect(self.w,a.armed_reset);
            right = reset[0]-space::CONTROL;
            self.button(Hit::ResetScope,labels::reset(),reset,a.armed_reset);
            if a.armed_reset { self.button(Hit::CancelReset,labels::cancel(),cancel_rect(self.w),false); }
        }
        let title = a.nav.map_or_else(labels::all,labels::tool);
        if a.armed_reset {
            let prompt = labels::confirm(n);
            let size = if self.width(&prompt,4) + space::PAGE > right-l { type_scale::BODY } else { type_scale::SECTION };
            self.ink.bold(size,&prompt,self.rect([l,FIELD_H,right,HEAD]),t.fg,DT_LEFT);
        } else if let Some((msg,error)) = &a.status {
            self.ink.bold(type_scale::SECTION,title,self.rect([l,space::TIGHT,r-3*ROW_H,FIELD_H+space::TIGHT]),t.fg,DT_LEFT);
            self.ink.body(type_scale::HELPER,msg,self.rect([l,FIELD_H+space::TIGHT,right,HEAD-space::TIGHT]),
                if *error { t.bad } else { t.dim },if self.width(msg,0) > right-l { DT_WORDBREAK } else { DT_LEFT });
        } else {
            self.ink.bold(type_scale::PAGE,title,self.rect([l,space::TIGHT,right.min(r-3*ROW_H+space::PAGE),HEAD]),t.fg,DT_LEFT);
        }
        self.rule(SIDE,self.w,HEAD,t.bg);
    }
}
