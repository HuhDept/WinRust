use super::*;
use crate::ui::sc;
use std::path::Path;

/// A text field of the pane: (caption, value).
pub(super) struct Field { pub(super) cap: &'static str, pub(super) val: String }

/// What the pane shows right now.
pub(super) struct Info {
    pub(super) path: PathBuf, // for the Properties button
    pub(super) name: String,
    pub(super) fields: Vec<Field>,
    pub(super) icon: i32, // system image-list index; -1 = no icon
    pub(super) can_props: bool,
    pub(super) pic: bool, // a picture, icon, or video file: show its own preview instead of the type icon
    pub(super) can_meta: bool, // local item eligible for async IPropertyStore / creation time fetch
    pub(super) stamp: Stamp, // that file's size and time
}

fn type_label() -> &'static str { tr!("rust_explorer.type_2") }
fn size_label() -> &'static str { tr!("rust_explorer.size_3") }
fn resolution_label() -> &'static str { tr!("rust_explorer.resolution") }
fn duration_label() -> &'static str { crate::sort_extra::duration_label() }
fn fps_label() -> &'static str { tr!("rust_explorer.col_frame_rate") }
fn data_rate_label() -> &'static str { tr!("rust_explorer.media_data_rate") }
fn total_bitrate_label() -> &'static str { tr!("rust_explorer.col_total_bitrate") }
fn audio_label() -> &'static str { tr!("rust_explorer.media_audio") }
fn bit_depth_label() -> &'static str { tr!("rust_explorer.media_bit_depth") }
fn date_taken_label() -> &'static str { tr!("rust_explorer.media_date_taken") }
fn artist_label() -> &'static str { tr!("rust_explorer.media_contributing_artists") }
fn album_label() -> &'static str { tr!("rust_explorer.media_album") }
fn created_label() -> &'static str { crate::sort_extra::created_label() }
pub(super) fn location_label() -> &'static str { tr!("rust_explorer.location") }
fn modified_label() -> &'static str { tr!("rust_explorer.date_modified_3") }

/// The displayed title of one selected item; its `path` still carries the real file name for Properties.
fn title_of(name: &str, is_dir: bool) -> String {
    shown_name(&crate::hide_ext::rename_label(name), false, is_dir)
}

/// "3 items selected" title when more than one row is selected.
fn selected_title(n: usize) -> String {
    trf!("rust_explorer.items_selected", n)
}

/// The folder that holds `path`, or "This PC" for a drive root (there is no parent folder above it).
pub(super) fn location_of(path: &Path) -> String {
    path.parent().filter(|p| !p.as_os_str().is_empty()).map_or_else(|| pc_label().to_string(), |p| p.to_string_lossy().into_owned())
}

/// What the pane tells about a drive: its kind, its size and what is left on it, if Windows can tell.
fn drive_fields(kind: &str, cap: Option<(u64, u64)>) -> Vec<Field> {
    let mut fields = vec![];
    if !kind.is_empty() { fields.push(Field { cap: type_label(), val: kind.to_string() }); }
    if let Some((free, total)) = cap {
        fields.push(Field { cap: size_label(), val: size_text(total) });
        fields.push(Field { cap: ui::free_label(), val: size_text(free) });
    }
    fields.push(Field { cap: location_label(), val: pc_label().to_string() });
    fields
}

/// System image-list index of `path`; an item inside a .zip takes the archive's icon.
fn info_icon(path: &PathBuf, is_dir: bool) -> i32 {
    let idx = icon_of(path, is_dir);
    if idx >= 0 { idx } else { zipx::split_zip(path).map_or(-1, |(arc, _)| icon_of(&arc, false)) }
}

/// Only the first item supplies metadata or an icon, even when thousands are selected.
#[derive(Default)]
struct SelectedRows {
    first: Option<(String, bool, u64, u64, i32)>,
    count: usize,
    bytes: u64, // a folder counts once its size is known, as in the status line
}

impl SelectedRows {
    fn include(&mut self, row: &Row, drive_view: bool) {
        if row.hdr { return; }
        if self.first.is_none() {
            self.first = Some((row.name.clone(), row.dir, row.size, row.shown_time(), row.icon));
        }
        self.count += 1;
        if !drive_view && row.size != SIZE_UNKNOWN { self.bytes += row.size; }
    }
}

/// Reads the selection and the current folder into what the pane paints. Never call with ST borrowed.
pub(super) fn snapshot() -> Info {
    let (list, dir, drive_view) = ST.with_borrow(|st| (st.list, st.dir.clone(), this_pc(&st.dir) && !ui::searching()));
    let mut sel = SelectedRows::default();
    let mut i = -1isize;
    loop {
        i = put(list, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
        if i < 0 { break; }
        ST.with_borrow(|st| {
            if let Some(row) = st.rows.get(i as usize) { sel.include(row, drive_view); }
        });
    }
    if drive_view {
        if let Some((root, _, _, _, icon)) = sel.first.as_ref().filter(|_| sel.count == 1) {
            let (title, kind, cap) = ui::drive_info(root).unwrap_or_else(|| (root.clone(), "", None));
            let fields = drive_fields(kind, cap);
            let path = PathBuf::from(root);
            let icon = if *icon >= 0 { *icon } else { info_icon(&path, true) };
            return Info { path, name: title, fields, icon, can_props: true, pic: false, can_meta: false, stamp: (0, 0) };
        }
        let name = if sel.count == 0 { pc_label().to_string() } else { selected_title(sel.count) };
        return Info { path: PathBuf::from(THIS_PC), name, fields: vec![], icon: ui::stock_icon(SIID_DESKTOPPC), can_props: false, pic: false, can_meta: false, stamp: (0, 0) };
    }
    if let Some((name, is_dir, size, time, icon)) = &sel.first {
        if sel.count > 1 {
            let mut fields = vec![];
            if sel.bytes > 0 { fields.push(Field { cap: size_label(), val: size_text(sel.bytes) }); }
            let icon = if *icon >= 0 { *icon } else { info_icon(&dir.join(name), *is_dir) };
            return Info { path: dir, name: selected_title(sel.count), fields, icon, can_props: false, pic: false, can_meta: false, stamp: (0, 0) };
        }
        let path = exact::row_path(&dir, name);
        let display = title_of(name, *is_dir);
        let real_fs = !in_zip() && !sh::is_portable(&dir) && !is_special_row(name);
        let can_meta = real_fs && !path.to_string_lossy().starts_with(r"\\");
        // pictures, icons, and videos show their own preview (including on UNC shares); never decode virtual (zip / portable) entries
        let pic = !icons_only::on() && !*is_dir && real_fs && has_visual_preview(&path);
        let stamp = (*size, *time);
        let meta = if can_meta { preview_meta(&path, stamp) } else { None };
        let mut fields = vec![Field { cap: type_label(), val: type_text(name, *is_dir) }];
        if let Some((w, h)) = preview_dims(&path, stamp) {
            fields.push(Field { cap: resolution_label(), val: media_props::format_dims(w, h) });
        }
        if let Some(ref m) = meta {
            if let Some(dur) = m.duration_100ns.filter(|&d| d > 0) {
                fields.push(Field { cap: duration_label(), val: media_props::format_duration(dur) });
            }
            if let Some(fps) = m.fps_milli.filter(|&f| f > 0) {
                fields.push(Field { cap: fps_label(), val: media_props::format_fps(fps) });
            }
            if let Some(vbr) = m.video_bitrate.filter(|&b| b > 0) {
                fields.push(Field { cap: data_rate_label(), val: media_props::format_bitrate(vbr) });
            }
            if let Some(tbr) = m.effective_total_bitrate()
                && (m.video_bitrate.is_some() || m.total_bitrate.is_some() || media_props::is_audio(&path)) {
                fields.push(Field { cap: total_bitrate_label(), val: media_props::format_bitrate(tbr) });
            }
            if let Some(aud) = media_props::format_audio_summary(m) {
                fields.push(Field { cap: audio_label(), val: aud });
            }
            if let Some(ref artist) = m.artist {
                fields.push(Field { cap: artist_label(), val: artist.clone() });
            }
            if let Some(ref album) = m.album {
                fields.push(Field { cap: album_label(), val: album.clone() });
            }
            if let Some(bd) = m.bit_depth.filter(|&b| b > 0) {
                fields.push(Field { cap: bit_depth_label(), val: format!("{bd}") });
            }
            if let Some(dt) = m.date_taken.filter(|&t| t > 0) {
                let s = date_text(dt);
                if !s.is_empty() { fields.push(Field { cap: date_taken_label(), val: s }); }
            }
        }
        if *size != SIZE_UNKNOWN && (!*is_dir || *size > 0 || smart::enabled()) {
            fields.push(Field { cap: size_label(), val: size_text(*size) });
        } else if *is_dir && let Some(val) = smart::preview(name) {
            fields.push(Field { cap: size_label(), val });
        }
        fields.push(Field { cap: location_label(), val: location_of(&path) });
        let created_ticks = meta.as_ref().and_then(|m| m.created)
            .or_else(|| if can_meta { let c = media_props::created_of(&path, false); (c > 0).then_some(c) } else { None });
        if let Some(ct) = created_ticks {
            let cs = date_text(ct);
            if !cs.is_empty() { fields.push(Field { cap: created_label(), val: cs }); }
        }
        let date = date_text(*time);
        if !date.is_empty() { fields.push(Field { cap: if ui::recent() { opened_label() } else { modified_label() }, val: date }); }
        return Info {
            path: path.clone(),
            name: display,
            fields,
            icon: if *icon >= 0 { *icon } else { info_icon(&path, *is_dir) },
            can_props: !is_special_row(name) && !in_zip() && !sh::is_portable(&dir),
            pic,
            can_meta,
            stamp,
        };
    }
    // nothing selected: the current folder itself
    if this_pc(&dir) {
        return Info { path: dir, name: pc_label().to_string(), fields: vec![], icon: ui::stock_icon(SIID_DESKTOPPC), can_props: false, pic: false, can_meta: false, stamp: (0, 0) };
    }
    if is_home(&dir) {
        return Info { path: dir, name: home_label().to_string(), fields: vec![], icon: general_icon("", true), can_props: false, pic: false, can_meta: false, stamp: (0, 0) };
    }
    let zip_or_portable = in_zip() || sh::is_portable(&dir);
    let (name, mut fields) = match ui::drive_info(&dir.to_string_lossy()) {
        Some((title, kind, cap)) => (title, drive_fields(kind, cap)),
        None => (label(&dir), vec![Field { cap: type_label(), val: type_text(&dir.to_string_lossy(), true) }, Field { cap: location_label(), val: location_of(&dir) }]),
    };
    let there = !listing::loading(); // a slow disk is not asked while it reads the folder
    if there && !zip_or_portable && !dir.to_string_lossy().starts_with(r"\\")
        && let Ok(m) = fs::metadata(&dir) {
        let cdate = date_text(m.creation_time());
        if !cdate.is_empty() { fields.push(Field { cap: created_label(), val: cdate }); }
        let date = date_text(m.last_write_time());
        if !date.is_empty() { fields.push(Field { cap: modified_label(), val: date }); }
    }
    let icon = ui::device_icon(&dir).filter(|&i| i >= 0)
        .unwrap_or_else(|| if there { info_icon(&dir, true) } else { general_icon(&dir.to_string_lossy(), true) });
    Info { path: dir.clone(), name, fields, icon, can_props: !in_zip() && (!sh::is_portable(&dir) || ui::device_icon(&dir).is_some()), pic: false, can_meta: false, stamp: (0, 0) }
}

/// The Properties button: a fixed-width button at the bottom left, whatever the pane width.
pub(super) fn btn_rect(cr: RECT) -> RECT {
    let pad_x = sc(PAD_X_DIP);
    let pad_y = sc(PAD_Y_DIP);
    let bh = sc(32);
    let top = (cr.bottom - pad_y - bh).max(pad_y);
    let right = (pad_x + sc(BTN_W_DIP)).min(cr.right - pad_x);
    RECT { left: pad_x, top, right, bottom: top + bh }
}

/// The built-in HBITMAP of image-list icon `icon` at `px` pixels (cached for the one shown, uncached in desk_icons).
unsafe fn icon_bmp(icon: i32, px: i32) -> HBITMAP {
    if icon < 0 { return ptr::null_mut(); }
    let hit = ICON.with_borrow(|c| c.as_ref().filter(|c| c.0 == icon && c.1 == px).map(|c| c.2));
    if let Some(b) = hit { return b as HBITMAP; }
    let b = desk_icons::icon_hbitmap(icon, px) as isize;
    ICON.with_borrow_mut(|c| {
        if let Some((_, _, old)) = c.take() && old != 0 { DeleteObject(old as HGDIOBJ); }
        *c = Some((icon, px, b));
    });
    b as HBITMAP
}

/// Draws the item's type icon into the `px` square at (x, y).
pub(super) unsafe fn paint_icon(dc: HDC, icon: i32, x: i32, y: i32, px: i32) {
    let ib = icon_bmp(icon, px);
    if ib.is_null() { return; }
    let src = CreateCompatibleDC(dc);
    let o = SelectObject(src, ib as _);
    AlphaBlend(dc, x, y, px, px, src, 0, 0, px, px, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 });
    SelectObject(src, o);
    DeleteDC(src);
}

/// Draws a preview bitmap (the picture's content) fitted and centered in the `bw` × `bh` box at (x, y), scaled down
/// if needed.
pub(super) unsafe fn paint_image(dc: HDC, bmp: HBITMAP, x: i32, y: i32, bw: i32, bh: i32) {
    let mut bm: BITMAP = std::mem::zeroed();
    if GetObjectW(bmp as _, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _) == 0 || bm.bmWidth <= 0 || bm.bmHeight <= 0 { return; }
    let (w, h) = (bm.bmWidth, bm.bmHeight);
    let s = (bw as f32 / w as f32).min(bh as f32 / h as f32).min(1.0);
    let (dw, dh) = (((w as f32 * s).round() as i32).max(1), ((h as f32 * s).round() as i32).max(1));
    let src = CreateCompatibleDC(dc);
    let o = SelectObject(src, bmp as _);
    AlphaBlend(dc, x + (bw - dw) / 2, y + (bh - dh) / 2, dw, dh, src, 0, 0, w, h, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 });
    SelectObject(src, o);
    DeleteDC(src);
}

pub(super) fn inside(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_title_follows_the_display_filter_but_keeps_folder_dots() {
        let _h = crate::hide_ext::force_for_test(crate::hide_ext::ExtMode::Hide, false);
        assert_eq!(title_of("report.txt", false), "report");
        assert_eq!(title_of(r"C:\d\report.txt", false), "report");
        assert_eq!(title_of("photos.2024", true), "photos.2024");
    }

    #[test]
    fn a_drive_tells_its_size_and_what_is_left() {
        let told: Vec<_> = drive_fields("Local disk", Some((3 << 30, 8 << 30))).into_iter().map(|f| (f.cap, f.val)).collect();
        let place = (location_label(), pc_label().to_string());
        assert_eq!(told, [(type_label(), "Local disk".to_string()), (size_label(), size_text(8 << 30)), (ui::free_label(), size_text(3 << 30)), place]);
        assert_eq!(drive_fields("", None).len(), 1, "an empty card reader");
    }

    #[test]
    fn selection_skips_headers_keeps_first_item_and_totals_known_sizes() {
        let mut sel = SelectedRows::default();
        let mut row = Row { avail: 0, display_date: None, name: "folder".into(), dir: true, size: SIZE_UNKNOWN, time: 12, created: 0, duration: None, icon: 7, thumb: -2, hdr: true, grp: 0 };
        sel.include(&row, false);
        assert!(sel.first.is_none());
        row.hdr = false;
        sel.include(&row, false);
        row.size = 100; // the background walk has found it
        sel.include(&row, false);
        row.dir = false;
        row.name = "file".into();
        for size in [9, 15] {
            row.size = size;
            sel.include(&row, false);
        }
        assert_eq!(sel.count, 4);
        assert_eq!(sel.bytes, 124);
        assert_eq!(sel.first, Some(("folder".into(), true, SIZE_UNKNOWN, 12, 7)));
    }
}
