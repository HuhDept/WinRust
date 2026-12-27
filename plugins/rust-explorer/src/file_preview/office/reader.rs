//! Local, script-free reader for Office Open XML. Read only the text-bearing
//! parts and cached cell values. No Office automation, calculation or macros.
use std::{io::Read, path::Path, fmt::Write};
use quick_xml::{Reader, events::{BytesStart, Event}};
use zip::ZipArchive;

const MAX_HTML: usize = 240 * 1024;
type Book = ZipArchive<std::fs::File>;

fn esc(s: &str) -> String { s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;") }
fn attr(e: &BytesStart<'_>, key: &[u8]) -> String {
    e.attributes().flatten().find(|a| a.key.local_name().as_ref() == key)
        .map(|a| String::from_utf8_lossy(&a.value).into_owned()).unwrap_or_default()
}

fn part(zip: &mut Book, name: &str, budget: &mut usize) -> Option<String> {
    let file = zip.by_name(name).ok()?;
    let limit = (*budget).min(4 << 20);
    if file.size() > limit as u64 { return None; }
    let mut s = String::new();
    file.take(limit as u64 + 1).read_to_string(&mut s).ok()?;
    if s.len() > limit { return None; }
    *budget -= s.len();
    Some(s)
}

fn entity(e: &quick_xml::events::BytesRef<'_>) -> Option<String> {
    if let Some(c) = e.resolve_char_ref().ok()? { Some(c.to_string()) }
    else { Some(quick_xml::escape::resolve_xml_entity(&e.decode().ok()?)?.to_owned()) }
}

fn paragraphs(xml: &str, slides: bool) -> Option<String> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().expand_empty_elements = true;
    let (mut out, mut line) = (String::new(), String::new());
    let (mut title, mut text, mut bold, mut italic) = (false, false, false, false);
    let mut tag = "p";
    loop {
        if out.len() + line.len() > MAX_HTML { break; }
        match reader.read_event().ok()? {
            Event::Start(e) => match e.local_name().as_ref() {
                b"sp" => title = false,
                b"ph" => title = matches!(attr(&e,b"type").as_str(), "ctrTitle" | "title"),
                b"p" => { line.clear(); tag = if title { "h2" } else { "p" }; }
                b"pStyle" => tag = match attr(&e,b"val").as_str() {
                    "Title" | "Heading1" => "h1", "Heading2" => "h2", "Heading3" => "h3", _ => "p",
                },
                b"numPr" | b"buChar" => line.push_str("• "),
                b"r" => { bold = false; italic = false; }
                b"rPr" if slides => { bold = attr(&e,b"b") == "1"; italic = attr(&e,b"i") == "1"; }
                b"b" => bold = true,
                b"i" => italic = true,
                b"br" => line.push_str("<br>"),
                b"tab" => line.push_str("&emsp;"),
                b"t" => {
                    text = true;
                    if bold { line.push_str("<b>"); }
                    if italic { line.push_str("<i>"); }
                }
                b"tbl" => out.push_str("<div class=scroll><table>"),
                b"tr" => out.push_str("<tr>"),
                b"tc" => out.push_str("<td>"),
                _ => {}
            }
            Event::Text(e) if text => line.push_str(&esc(&e.xml10_content().ok()?)),
            Event::GeneralRef(e) if text => line.push_str(&esc(&entity(&e)?)),
            Event::End(e) => match e.local_name().as_ref() {
                b"t" => {
                    text = false;
                    if italic { line.push_str("</i>"); }
                    if bold { line.push_str("</b>"); }
                }
                b"p" if !line.is_empty() => { let _ = write!(out, "<{tag}>{line}</{tag}>"); }
                b"tbl" => out.push_str("</table></div>"),
                b"tr" => out.push_str("</tr>"),
                b"tc" => out.push_str("</td>"),
                _ => {}
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Some(out)
}

/// Collect text runs within one shared string. The worksheet references each by index.
fn strings(xml: &str) -> Option<Vec<String>> {
    let mut r = Reader::from_str(xml);
    r.config_mut().expand_empty_elements = true;
    let mut values = Vec::new();
    let mut word = String::new();
    let mut inside = false;
    loop {
        match r.read_event().ok()? {
            Event::Start(e) if e.local_name().as_ref() == b"t" => inside = true,
            Event::Text(t) if inside => word.push_str(&t.xml10_content().ok()?),
            Event::GeneralRef(e) if inside => word.push_str(&entity(&e)?),
            Event::End(e) if e.local_name().as_ref() == b"t" => inside = false,
            Event::End(e) if e.local_name().as_ref() == b"si" => {
                values.push(std::mem::take(&mut word));
                if values.len() >= 50000 { break; }
            }
            Event::Eof => break,
            _ => {}
        }
    }
    Some(values)
}

fn sheet(xml: &str, shared: &[String]) -> Option<String> {
    let mut r = Reader::from_str(xml);
    r.config_mut().expand_empty_elements = true;
    let mut out = String::from("<div class=scroll><table>");
    let (mut text, mut value, mut kind) = (false, String::new(), String::new());
    let mut col = 0usize;
    let mut row = 0;
    loop {
        if out.len() > MAX_HTML || row > 300 { break; }
        match r.read_event().ok()? {
            Event::Start(e) => match e.local_name().as_ref() {
                b"row" => {
                    col = 0;
                    row += 1;
                    let num = attr(&e,b"r").parse::<usize>().unwrap_or(row);
                    let _ = write!(out,"<tr><th>{num}</th>");
                }
                b"c" => {
                    kind = attr(&e,b"t");
                    value.clear();
                    let n = attr(&e,b"r").bytes().take_while(u8::is_ascii_uppercase).take(3)
                        .fold(0usize, |v, c| v * 26 + (c - b'A' + 1) as usize);
                    while col + 1 < n && col < 32 { out.push_str("<td></td>"); col += 1; }
                }
                b"v" | b"t" => text = true,
                _ => {}
            }
            Event::Text(t) if text => value.push_str(&t.xml10_content().ok()?),
            Event::GeneralRef(e) if text => value.push_str(&entity(&e)?),
            Event::End(e) => match e.local_name().as_ref() {
                b"v" | b"t" => text = false,
                b"c" if col < 32 => {
                    let val = match kind.as_str() {
                        "s" => value.parse::<usize>().ok().and_then(|i| shared.get(i)).map_or("", String::as_str),
                        "b" => if value == "1" { "TRUE" } else { "FALSE" },
                        _ => &value,
                    };
                    let _ = write!(out, "<td>{}</td>", esc(val));
                    col += 1;
                }
                b"row" => out.push_str("</tr>"),
                _ => {}
            }
            Event::Eof => break,
            _ => {}
        }
    }
    out.push_str("</table></div>");
    Some(out)
}

pub(super) fn render(path: &Path, kind: &str) -> Option<String> {
    let file = crate::exact::File::open(path).ok()?;
    if file.metadata().ok()?.len() > 32 << 20 { return None; }
    let mut book = ZipArchive::new(file).ok()?;
    let mut budget = 8 << 20;
    let mut out = String::new();
    if kind == "Word" {
        out = paragraphs(&part(&mut book, "word/document.xml", &mut budget)?, false)?;
    } else {
        let slides = kind == "PowerPoint";
        let prefix = if slides { "ppt/slides/slide" } else { "xl/worksheets/sheet" };
        let shared = if slides { vec![] } else {
            part(&mut book, "xl/sharedStrings.xml", &mut budget).and_then(|s| strings(&s)).unwrap_or_default()
        };
        let mut ids: Vec<u32> = book.file_names().filter_map(|s| s.ok()?.strip_prefix(prefix)?.strip_suffix(".xml")?.parse().ok()).collect();
        ids.sort_unstable();
        for index in ids.into_iter().take(80) {
            let Some(xml) = part(&mut book, &format!("{prefix}{index}.xml"), &mut budget) else { continue; };
            let (label, body) = if slides { ("Slide", paragraphs(&xml, true)?) } else { ("Sheet", sheet(&xml, &shared)?) };
            if body.is_empty() { continue; }
            let _ = write!(out, "<section><small>{label} {index}</small>{body}</section>");
            if out.len() >= MAX_HTML { break; }
        }
    }
    if out.is_empty() || out.len() > MAX_HTML * 2 { return None; }
    let css = r#"<style>body{background:#fff;color:#252525;margin:0;padding:14px;font:14px/1.45 'Segoe UI';overflow-wrap:anywhere}h1,h2,h3{font-weight:600;line-height:1.2;color:#195674}h1{font-size:23px}h2{font-size:19px}section{border-bottom:1px solid #bbb;padding:9px 0 16px;margin-bottom:12px}small{color:#607787;font-weight:600}p{margin:.5em 0}.scroll{overflow:auto}table{border-collapse:collapse;font:13px 'Segoe UI';white-space:nowrap;margin-top:8px}td,th{padding:4px 7px;border:1px solid #cdd7dc}td p{margin:0}tr:first-child,th{background:#e5f0f3;font-weight:600}</style>"#;
    Some(format!("{css}{out}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn word_and_slides_keep_heading_and_text_structure() {
        let word = r#"<w:p><w:pPr><w:pStyle w:val="Heading1"/></w:pPr><w:r><w:t>Fish &amp; Chips</w:t></w:r></w:p>"#;
        assert_eq!(paragraphs(word, false).unwrap(), "<h1>Fish &amp; Chips</h1>");
        let slide = r#"<p:sp><p:ph type="title"/><a:p><a:r><a:t>Title</a:t></a:r></a:p></p:sp>"#;
        assert_eq!(paragraphs(slide, true).unwrap(), "<h2>Title</h2>");
    }
    #[test]
    fn worksheet_preserves_sparse_cells_and_never_renders_formula_markup() {
        let rows = r#"<row r="7"><c r="A7" t="s"><v>0</v></c><c r="C7"><f>ignored</f><v>42</v></c></row>"#;
        let result = sheet(rows, &["<name>".to_owned()]).unwrap();
        assert!(result.contains("<th>7</th><td>&lt;name&gt;</td><td></td><td>42</td>"));
        assert!(!result.contains("ignored"));
    }
}
