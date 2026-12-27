//! The same isolated WebView renders Markdown, local HTML and generated Office
//! pages. No file:// access, resource requests, executable scripts or host bridge.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use webview2_com::{Microsoft::Web::WebView2::Win32::*, *};
use windows::{core::{Interface, PCWSTR, PWSTR, Result}, Win32::Foundation::{HWND as Hwnd, RECT as Bounds}};
use pulldown_cmark::{html, Options, Parser};

pub(super) const WEB_READY: u32 = WM_APP + 127;

pub(super) struct Document {
    pub html: String,
    pub original: text::Text,
    pub kind: &'static str,
}

pub(super) fn format(ext: &str, data: text::Text) -> Content {
    if matches!(ext, "html" | "htm" | "xhtml") {
        return Content::Web(Document { html: data.body.clone(), original: data, kind: "HTML" });
    }
    if matches!(ext, "md" | "markdown" | "mdown" | "mkd" | "mdx") {
        let options = Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
            | Options::ENABLE_FOOTNOTES | Options::ENABLE_GFM;
        let mut html = String::new();
        html::push_html(&mut html, Parser::new_ext(&data.body, options));
        return Content::Web(Document { html, original: data, kind: "Markdown" });
    }
    Content::Text(data)
}

fn page(d: &Document, light: bool) -> String {
    let css = match d.kind {
        "HTML" => "html{background:white;color:black}body{overflow-wrap:anywhere}img,video{max-width:100%}",
        "Markdown" => include_str!("markdown.css"),
        _ => "",
    };
    let theme = if light { "light" } else { "dark" };
    let inner = format!(r#"<!doctype html><html data-theme="{theme}"><head><meta charset="utf-8"><meta name="referrer" content="no-referrer"><style>{css}</style></head><body>{}</body></html>"#, d.html);
    // Keep the entire document in one sandboxed attribute, including malformed
    // input. The CSP applies before Chromium sees the first byte of srcdoc.
    let encoded = inner.replace('&', "&amp;").replace('"', "&quot;").replace('<', "&lt;").replace('>', "&gt;");
    format!(r#"<!doctype html><meta charset="utf-8">
<meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'none'; connect-src 'none'; frame-src about:; img-src data:; style-src 'unsafe-inline'; font-src data:; form-action 'none'; base-uri 'none'; object-src 'none'">
<meta http-equiv="x-dns-prefetch-control" content="off">
<style>html,body,iframe{{margin:0;width:100%;height:100%;border:0;display:block;overflow:hidden}}</style>
<iframe sandbox="" referrerpolicy="no-referrer" srcdoc="{encoded}"></iframe>"#)
}

thread_local! {
    static VIEW: RefCell<Option<ICoreWebView2Controller>> = const { RefCell::new(None) };
    static STARTING: Cell<bool> = const { Cell::new(false) };
    static VISIBLE: Cell<bool> = const { Cell::new(false) };
    static EXPECT_PAGE: Cell<bool> = const { Cell::new(false) };
    static SOURCE: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn source() -> bool { SOURCE.get() }
pub(super) fn visible() -> bool { VISIBLE.get() }
fn controller() -> Option<ICoreWebView2Controller> { VIEW.with_borrow(Clone::clone) }

unsafe fn policy(view: &ICoreWebView2, env: &ICoreWebView2Environment) -> Result<()> {
    let s = view.Settings()?;
    s.SetIsScriptEnabled(false)?;
    s.SetIsWebMessageEnabled(false)?;
    s.SetAreDefaultScriptDialogsEnabled(false)?;
    s.SetAreHostObjectsAllowed(false)?;
    s.SetAreDevToolsEnabled(false)?;
    s.SetAreDefaultContextMenusEnabled(false)?;
    s.SetIsStatusBarEnabled(false)?;
    s.SetIsBuiltInErrorPageEnabled(false)?;
    if let Ok(settings) = s.cast::<ICoreWebView2Settings4>() {
        settings.SetIsGeneralAutofillEnabled(false)?;
        settings.SetIsPasswordAutosaveEnabled(false)?;
    }
    let mut token = 0;
    let navigation = NavigationStartingEventHandler::create(Box::new(|_, args| {
        if let Some(args) = args {
            let mut url = PWSTR::null();
            args.Uri(&mut url)?;
            let url = take_pwstr(url);
            // NavigateToString reports a data URL, not about:blank. Only
            // allow the single top-level navigation initiated by present().
            let expected = url.starts_with("data:text/html;charset=utf-8;base64,") && EXPECT_PAGE.replace(false);
            if !expected && url != "about:blank" { args.SetCancel(true)?; }
        }
        Ok(())
    }));
    view.add_NavigationStarting(&navigation, &mut token)?;
    view.add_FrameNavigationStarting(&NavigationStartingEventHandler::create(Box::new(|_, args| {
        if let Some(args) = args {
            let mut url = PWSTR::null();
            args.Uri(&mut url)?;
            let url = take_pwstr(url);
            if !matches!(url.as_str(), "about:srcdoc" | "about:blank") { args.SetCancel(true)?; }
        }
        Ok(())
    })), &mut token)?;
    view.add_NewWindowRequested(&NewWindowRequestedEventHandler::create(Box::new(|_, args| {
        if let Some(a) = args { a.SetHandled(true)?; }
        Ok(())
    })), &mut token)?;
    view.add_PermissionRequested(&PermissionRequestedEventHandler::create(Box::new(|_, args| {
        if let Some(a) = args { a.SetState(COREWEBVIEW2_PERMISSION_STATE_DENY)?; }
        Ok(())
    })), &mut token)?;
    if let Ok(v4) = view.cast::<ICoreWebView2_4>() {
        v4.add_DownloadStarting(&DownloadStartingEventHandler::create(Box::new(|_, args| {
            if let Some(a) = args { a.SetCancel(true)?; a.SetHandled(true)?; }
            Ok(())
        })), &mut token)?;
    }
    let env = env.clone();
    view.AddWebResourceRequestedFilter(windows::core::w!("*"), COREWEBVIEW2_WEB_RESOURCE_CONTEXT_ALL)?;
    view.add_WebResourceRequested(&WebResourceRequestedEventHandler::create(Box::new(move |_, args| {
        if let Some(a) = args {
            let blocked = env.CreateWebResourceResponse(None, 403, windows::core::w!("Blocked"), PCWSTR::null())?;
            a.SetResponse(&blocked)?;
        }
        Ok(())
    })), &mut token)?;
    Ok(())
}

unsafe fn finish(h: HWND, c: Option<ICoreWebView2Controller>) {
    STARTING.set(false);
    if h != window() {
        if let Some(c) = c { let _ = c.Close(); }
        return;
    }
    let ok = c.is_some();
    VIEW.set(c);
    PostMessageW(h, WEB_READY, ok as usize, 0);
}

unsafe fn create(h: HWND) -> Result<()> {
    let base = env::var_os("LOCALAPPDATA").map(PathBuf::from).filter(|p| p.is_absolute())
        .ok_or_else(|| windows::core::Error::from(windows::Win32::Foundation::E_FAIL))?;
    let path = base.join("rust-explorer").join("PreviewWebView");
    let folder = w(&path.to_string_lossy());
    let handler = CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |status, env| {
        let Some(env) = env.filter(|_| status.is_ok() && window() == h) else { finish(h, None); return Ok(()); };
        let parent = env.clone();
        let cb = CreateCoreWebView2ControllerCompletedHandler::create(Box::new(move |result, ctrl| {
            let ok = ctrl.filter(|c| {
                let _ = c.SetIsVisible(false);
                if let Ok(c4) = c.cast::<ICoreWebView2Controller4>() { let _ = c4.SetAllowExternalDrop(false); }
                result.is_ok() && c.CoreWebView2().and_then(|v| policy(&v, &parent)).is_ok()
            });
            finish(h, ok);
            Ok(())
        }));
        if env.CreateCoreWebView2Controller(Hwnd(h), &cb).is_err() { finish(h, None); }
        Ok(())
    }));
    CreateCoreWebView2EnvironmentWithOptions(PCWSTR::null(), PCWSTR(folder.as_ptr()), None, &handler)
}

pub(super) unsafe fn resize(h: HWND) {
    if let Some(c) = controller() {
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let b = paint::body_area(r);
        let _ = c.SetBounds(Bounds { left: b.left, top: b.top, right: b.right.max(b.left), bottom: b.bottom.max(b.top) });
    }
}

pub(super) unsafe fn present(h: HWND, raw: bool) {
    let payload = BODY.with_borrow(|body| match body {
        Content::Web(d) => Some(if raw { d.original.body.clone() } else { page(d, winrust_common::style::style().light()) }),
        Content::Office(doc) if office::reader() => doc.fallback.as_ref().map(|d| if raw { d.original.body.clone() } else { page(d, true) }),
        _ => None,
    });
    let Some(payload) = payload else { return; };
    SOURCE.set(raw);
    if raw {
        hide();
        window::show_text(h, &payload);
    } else {
        ShowWindow(edit(), SW_HIDE);
        if let Some(c) = controller() {
            resize(h);
            EXPECT_PAGE.set(true);
            let result = c.CoreWebView2().and_then(|v| v.NavigateToString(PCWSTR(w(&payload).as_ptr()))).and_then(|_| c.SetIsVisible(true));
            if result.is_err() { return present(h, true); }
            VISIBLE.set(true);
        } else if !STARTING.replace(true) && create(h).is_err() {
            STARTING.set(false);
            return present(h, true);
        }
    }
    InvalidateRect(h, ptr::null(), 0);
}

pub(super) unsafe fn hide() {
    if !VISIBLE.replace(false) { return; }
    if let Some(c) = controller() {
        let _ = c.SetIsVisible(false);
        EXPECT_PAGE.set(false);
        if let Ok(v) = c.CoreWebView2() { let _ = v.Stop(); }
    }
}
pub(super) unsafe fn close() {
    if let Some(c) = VIEW.take() { let _ = c.Close(); }
    VISIBLE.set(false);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn markdown_is_rendered_and_untrusted_markup_stays_in_srcdoc() {
        let raw = "# Title\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n- [x] Done\n\n</iframe><script>alert(1)</script>";
        let Content::Web(d) = format("md", text::read(raw.as_bytes()).unwrap()) else { panic!("no document"); };
        assert!(d.html.contains("<h1>Title</h1>") && d.html.contains("<table>") && d.html.contains("checkbox"));
        let doc = page(&d, false);
        assert!(doc.contains("sandbox=\"\"") && doc.contains("script-src 'none'"));
        assert!(!doc.contains("<script>"));
        assert_eq!(doc.matches("</iframe>").count(), 1);
    }
}
