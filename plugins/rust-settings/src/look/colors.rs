//! Custom colour swatches and reset. Never blocks editing when Atmos is active:
//! shows a non-blocking note alongside the swatches so the user stays in control.
use super::*;

fn heading() -> &'static str {
    tr!("rust_settings.your_colors")
}

pub(crate) fn original_hint() -> &'static str {
    tr!("rust_settings.theme_original")
}

fn controls(atmos_active: bool) -> Vec<Row> {
    let mut out = Vec::new();
    if atmos_active {
        let label = tr!("rust_settings.look.colors_atmos_active");
        out.push(Row::Info(label.into(), original_hint().into()));
    }
    out.extend([
        Row::Swatches(0),
        Row::Swatches(1),
        Row::Item(tr!("rust_settings.back_to_the_theme_s_colors").into(), String::new(), Cmd::ResetColors),
    ]);
    out
}

pub(crate) fn rows() -> Vec<Row> {
    let mut rows = vec![Row::Header(heading().into())];
    rows.extend(controls(st::atmos::current().is_some()));
    rows
}

// Splice just this section. The gallery and the other controls retain their state.
fn update(rows: &mut Vec<Row>, atmos_active: bool) -> bool {
    let Some(i) = rows.iter().position(|r| matches!(r, Row::Header(s) if s == heading())) else { return false };
    let start = i + 1;
    let count = match &rows[start..] {
        [Row::Swatches(0), Row::Swatches(1), Row::Item(_, _, Cmd::ResetColors), ..] if atmos_active => 3,
        [Row::Info(..), Row::Swatches(0), Row::Swatches(1), Row::Item(_, _, Cmd::ResetColors), ..] if !atmos_active => 4,
        _ => return false,
    };
    rows.splice(start..start + count, controls(atmos_active));
    true
}

pub(crate) fn sync() -> bool {
    let locked = st::atmos::current().is_some();
    APP.with_borrow_mut(|a| {
        let Some(i) = a.pages.iter_mut().position(|p| update(&mut p.rows, locked)) else { return false };
        a.nav_hover = None;
        if a.home || i != a.page { return false; }
        // Positions of search hits and open lists below the controls have changed.
        (a.hover, a.keyed, a.pick, a.found, a.armed) = (None, None, None, None, None);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn color_controls_stay_editable_with_atmos_without_collapsing_the_gallery() {
        let mut page = appearance_rows();
        set_gallery(&mut page, Some(true));
        page.push(Row::Header(heading().into()));
        page.extend(controls(false));
        page.extend(personal_rows());
        let n = page.len();
        assert!(update(&mut page, true));
        assert!(!update(&mut page, true));
        assert_eq!(page.len(), n + 1);
        assert_eq!(page.iter().filter(|r| matches!(r, Row::Swatches(_))).count(), 2);
        assert!(page.iter().any(|r| matches!(r, Row::Item(_, _, Cmd::ResetColors))));
        assert!(page.iter().any(|r| matches!(r, Row::Info(..))));
        assert!(update(&mut page, false));
        assert!(!update(&mut page, false));
        assert_eq!(page.len(), n);
        assert_eq!(page.iter().filter(|r| matches!(r, Row::Swatches(_))).count(), 2);
        assert_eq!(page.iter().filter(|r| matches!(r, Row::Styles(_))).count(), GALLERY_SLOTS as usize);
        assert!(page.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Cycle(_, _, Op::Look(7))))));
    }
}
