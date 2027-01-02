//! Mobile/browser HTML + JS transfer page and JSON state serialization for the LAN QR HTTP server.
use winrust_common::tr;
use super::session::ShareSession;

pub(super) fn escape_html(s: &str) -> String {
    s.chars().fold(String::with_capacity(s.len()), |mut o, c| {
        match c { '&' => o.push_str("&amp;"), '<' => o.push_str("&lt;"), '>' => o.push_str("&gt;"), '"' => o.push_str("&quot;"), '\'' => o.push_str("&#39;"), _ => o.push(c) }
        o
    })
}

pub(super) fn escape_json(s: &str) -> String {
    s.chars().fold(String::with_capacity(s.len()), |mut o, c| {
        match c { '"' => o.push_str("\\\""), '\\' => o.push_str("\\\\"), '<' => o.push_str("\\u003c"), '\n' => o.push_str("\\n"), '\r' => o.push_str("\\r"), '\t' => o.push_str("\\t"), c if c.is_control() => o.push(' '), c => o.push(c) }
        o
    })
}

pub(super) fn render_state_json(sess: &ShareSession) -> String {
    let items = sess.items.lock().unwrap_or_else(|e| e.into_inner());
    let recs = sess.receipts.lock().unwrap_or_else(|e| e.into_inner());
    let mut out = String::from(r#"{"files":["#);
    for (i, it) in items.iter().enumerate() {
        if i > 0 { out.push(','); }
        out.push_str(&format!(r#"{{"index":{},"name":"{}","rel":"{}","size":"{}","media":{}}}"#, it.index, escape_json(&it.name), escape_json(&it.rel_name), escape_json(&it.size_text), it.is_media));
    }
    out.push_str(r#"],"receipts":["#);
    for (i, r) in recs.iter().enumerate() {
        if i > 0 { out.push(','); }
        out.push_str(&format!(r#"{{"id":{},"state":"{}"}}"#, r.id, r.state.as_str()));
    }
    out.push_str("]}");
    out
}

pub(super) fn render_page(sess: &ShareSession) -> String {
    let t_upload = tr!("rust_explorer.lan_qr_upload");
    let t_drop = tr!("rust_explorer.lan_qr_choose_or_drop");
    let t_files = tr!("rust_explorer.lan_qr_files");
    let t_dl_all = tr!("rust_explorer.lan_qr_download_all");
    let t_dl = tr!("rust_explorer.lan_qr_download");
    let t_pre = tr!("rust_explorer.lan_qr_preview");
    let t_empty = tr!("rust_explorer.lan_qr_no_files");
    let t_wait = tr!("rust_explorer.lan_qr_pending");
    let t_saved = tr!("rust_explorer.lan_qr_saved");
    let t_rej = tr!("rust_explorer.lan_qr_rejected");
    let t_err = tr!("rust_explorer.lan_qr_error");

    let (title, summary, init_json, token) = (escape_html(&sess.title), escape_html(&sess.summary), render_state_json(sess), &sess.token);
    format!(
        r#"<!doctype html><html><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1"><title>{title} - WinRust</title><style>
:root{{color-scheme:dark light;--bg:#0f1115;--card:#181b22;--c2:#1f232d;--ln:#2a2f3a;--fg:#f3f5f8;--mu:#9aa3b2;--ac:#0a84ff;--ok:#28af60;--wn:#e09f24;--er:#e84057}}
@media(prefers-color-scheme:light){{:root{{--bg:#f4f6fa;--card:#fff;--c2:#f7f9fc;--ln:#e3e7ef;--fg:#181c24;--mu:#5e6778}}}}
*{{box-sizing:border-box}}body{{margin:0;min-height:100vh;font-family:system-ui,-apple-system,"Segoe UI","PingFang SC","Microsoft YaHei",sans-serif;background:var(--bg);color:var(--fg);display:flex;align-items:center;justify-content:center;padding:16px}}
.card{{width:100%;max-width:540px;background:var(--card);border:1px solid var(--ln);border-radius:20px;padding:22px;box-shadow:0 16px 40px rgba(0,0,0,.28)}}
h1{{margin:0 0 4px;font-size:18px;word-break:break-all}}.sub{{color:var(--mu);font-size:13px;margin-bottom:14px;word-break:break-all}}
.sec{{margin-top:16px}}.sh{{display:flex;align-items:center;justify-content:space-between;margin-bottom:10px;font-size:13px;font-weight:600;color:var(--mu)}}
.drop{{border:1.5px dashed var(--ln);background:var(--c2);border-radius:14px;padding:18px 14px;text-align:center;cursor:pointer}}
.drop.over{{border-color:var(--ac);background:rgba(10,132,255,.1)}}.dt{{font-size:14px;font-weight:600}}
.q{{display:flex;flex-direction:column;gap:8px;margin-top:10px}}.qr{{padding:10px 12px;border-radius:12px;background:var(--c2);border:1px solid var(--ln);font-size:13px}}
.qt{{display:flex;justify-content:space-between;gap:8px;margin-bottom:6px}}.qn{{font-weight:600;word-break:break-all}}.qs{{color:var(--mu);white-space:nowrap}}
.bar{{height:6px;background:rgba(128,128,128,.2);border-radius:999px;overflow:hidden}}.fl{{height:100%;width:0%;background:var(--ac);transition:width .12s}}
.fl.ok{{background:var(--ok)}}.fl.wn{{background:var(--wn)}}.fl.er{{background:var(--er)}}
.list{{display:flex;flex-direction:column;gap:9px;max-height:46vh;overflow:auto}}
.row{{display:flex;align-items:center;justify-content:space-between;gap:12px;padding:11px 13px;border:1px solid var(--ln);border-radius:12px}}
.meta{{min-width:0;flex:1}}.name{{font-size:14px;font-weight:600;word-break:break-all}}.size{{font-size:12px;color:var(--mu);margin-top:2px}}
.ops{{display:flex;gap:7px;flex-shrink:0}}.btn{{display:inline-flex;align-items:center;padding:7px 13px;border-radius:10px;font-size:13px;font-weight:600;text-decoration:none;border:1px solid transparent;cursor:pointer}}
.btn.p{{background:var(--ac);color:#fff}}.btn.g{{background:transparent;color:var(--fg);border-color:var(--ln)}}
.em{{text-align:center;color:var(--mu);font-size:13px;padding:12px 0}}</style></head><body><main class="card">
<h1>{title}</h1><div class="sub">{summary}</div>
<section class="sec"><div class="sh"><span>{}</span></div>
<div class="drop" id="drop"><div class="dt">{}</div><input id="pick" type="file" multiple hidden></div><div class="q" id="q"></div></section>
<section class="sec"><div class="sh"><span>{}</span><a class="btn g" id="all" href="/s/{token}/all.zip" download style="display:none;padding:4px 10px;font-size:12px">{}</a></div><div class="list" id="list"></div></section>
</main><script>
const BASE="/s/{}",L={{dl:"{}",pre:"{}",em:"{}",wait:"{}",ok:"{}",rej:"{}",err:"{}"}};
const drop=document.getElementById('drop'),pick=document.getElementById('pick'),qEl=document.getElementById('q'),listEl=document.getElementById('list'),dlAll=document.getElementById('all');
const esc=s=>String(s).replace(/[&<>"']/g,c=>({{'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}}[c]));
const fmtB=b=>{{if(b<1024)return Math.round(b)+' B';const u=['B','KB','MB','GB','TB'];let i=0;while(b>=1024&&i<4){{b/=1024;i++;}}return b.toFixed(2)+' '+u[i];}};
const jobs=new Map();
function applyState(st){{
  const items=st.files||[];dlAll.style.display=items.length>1?'inline-flex':'none';
  listEl.innerHTML=items.length?items.map(it=>{{const dl=BASE+'/file/'+it.index,pre=it.media?`<a class="btn g" href="${{dl}}?inline=1" target="_blank" rel="noopener">${{L.pre}}</a>`:'';return `<div class="row"><div class="meta"><div class="name">${{esc(it.rel)}}</div><div class="size">${{esc(it.size)}}</div></div><div class="ops">${{pre}}<a class="btn p" href="${{dl}}" download="${{esc(it.name)}}">${{L.dl}}</a></div></div>`;}}).join(''):`<div class="em">${{L.em}}</div>`;
  let hasPend=false;
  for(const r of(st.receipts||[])){{
    if(r.state==='pending')hasPend=true;
    const j=jobs.get(r.id);if(!j)continue;
    if(r.state==='saved'){{j.fl.className='fl ok';j.st.textContent=L.ok;}}
    else if(r.state==='rejected'){{j.fl.className='fl er';j.st.textContent=L.rej;}}
  }}
  return hasPend;
}}
let poll=null;
function ensurePoll(){{if(poll)return;poll=setInterval(async()=>{{try{{const r=await fetch(BASE+'/state',{{cache:'no-store'}});if(r.ok&&!applyState(await r.json())){{clearInterval(poll);poll=null;}}}}catch{{}}}},1200);}}
applyState({init_json});
const pending=[];let busy=false;
function enqueue(files){{for(const f of files){{const row=document.createElement('div');row.className='qr';row.innerHTML=`<div class="qt"><span class="qn">${{esc(f.name)}}</span><span class="qs">${{fmtB(f.size)}}</span></div><div class="bar"><div class="fl"></div></div>`;qEl.prepend(row);pending.push({{file:f,st:row.querySelector('.qs'),fl:row.querySelector('.fl')}});}}if(!busy)drain();}}
async function drain(){{busy=true;while(pending.length)await upOne(pending.shift());busy=false;}}
function upOne(j){{return new Promise(res=>{{const x=new XMLHttpRequest(),t0=Date.now();x.open('PUT',BASE+'/upload?name='+encodeURIComponent(j.file.name),true);x.upload.onprogress=e=>{{if(e.lengthComputable&&e.total>0){{const p=Math.min(100,Math.round(e.loaded*100/e.total)),sec=Math.max(.1,(Date.now()-t0)/1000);j.fl.style.width=p+'%';j.st.textContent=p+'% · '+fmtB(e.loaded/sec)+'/s';}}}};x.onload=()=>{{try{{const d=JSON.parse(x.responseText);if(x.status===200&&d.ok){{j.fl.style.width='100%';j.fl.className='fl wn';j.st.textContent=L.wait;jobs.set(d.id,j);ensurePoll();return res();}}}}catch{{}}j.fl.className='fl er';j.st.textContent=L.err+' ('+x.status+')';res();}};x.onerror=()=>{{j.fl.className='fl er';j.st.textContent=L.err;res();}};x.send(j.file);}});}}
drop.onclick=()=>pick.click();pick.onchange=()=>{{if(pick.files.length)enqueue(pick.files);pick.value='';}};
drop.ondragover=e=>{{e.preventDefault();drop.classList.add('over');}};drop.ondragleave=()=>drop.classList.remove('over');
drop.ondrop=e=>{{e.preventDefault();drop.classList.remove('over');if(e.dataTransfer.files.length)enqueue(e.dataTransfer.files);}};
</script></body></html>"#,
        escape_html(t_upload), escape_html(t_drop), escape_html(t_files), escape_html(t_dl_all),
        sess.token, escape_json(t_dl), escape_json(t_pre), escape_json(t_empty), escape_json(t_wait), escape_json(t_saved), escape_json(t_rej), escape_json(t_err),
    )
}

pub fn percent_decode_utf8(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hx = |b: u8| match b { b'0'..=b'9' => Some(b - b'0'), b'a'..=b'f' => Some(b - b'a' + 10), b'A'..=b'F' => Some(b - b'A' + 10), _ => None };
            if let (Some(h), Some(l)) = (hx(bytes[i + 1]), hx(bytes[i + 2])) { out.push((h << 4) | l); i += 3; continue; }
        } else if bytes[i] == b'+' {
            out.push(b' '); i += 1; continue;
        }
        out.push(bytes[i]); i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

pub(super) fn percent_encode_utf8(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 2);
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') { out.push(b as char); }
        else { out.push_str(&format!("%{b:02X}")); }
    }
    out
}

fn truncate_utf16_units(s: &str, max_units: usize) -> String {
    let (mut out, mut units) = (String::new(), 0usize);
    for c in s.chars() {
        let u = c.len_utf16();
        if units + u > max_units { break; }
        out.push(c);
        units += u;
    }
    out
}

/// Shared Windows filename sanitizer: strips forbidden characters, trims trailing dots/spaces,
/// caps UTF-16 length (preserving extension), and prefixes reserved Windows device names.
pub(super) fn sanitize_win_filename(raw: &str, max_units: usize) -> Option<String> {
    let cleaned: String = raw.chars().filter(|&c| !c.is_control() && !matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')).collect();
    let cleaned = cleaned.trim_start().trim_end_matches(['.', ' ']);
    if cleaned.is_empty() { return None; }
    let capped = if cleaned.encode_utf16().count() <= max_units {
        cleaned.to_string()
    } else if let Some((stem, ext)) = cleaned.rsplit_once('.')
        && !stem.is_empty() && ext.encode_utf16().count() + 1 < max_units
    {
        let cut = truncate_utf16_units(stem, max_units - ext.encode_utf16().count() - 1);
        let cut = cut.trim_end_matches(['.', ' ']);
        if cut.is_empty() { truncate_utf16_units(cleaned, max_units) } else { format!("{cut}.{ext}") }
    } else {
        truncate_utf16_units(cleaned, max_units)
    };
    let final_name = capped.trim_start().trim_end_matches(['.', ' ']);
    if final_name.is_empty() { return None; }
    let stem = final_name.split('.').next().unwrap_or("").trim_end();
    if winrust_common::files::is_device_name(stem) { return Some(format!("_{final_name}")); }
    Some(final_name.to_string())
}
