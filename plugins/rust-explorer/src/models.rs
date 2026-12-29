//! Static model thumbnails. The grid, hover popup, details pane and desktop share one cache.
use crate::thumbcache::{self as cache, Preview};
mod blend;
mod geometry;
mod gltf;
mod motion;
mod render;
mod options;
pub(super) use options::{LAST, append, changed_msg, command, init, reload};
#[cfg(test)]
mod tests;

use std::{fs::{self, File}, io::Read, os::windows::fs::MetadataExt, path::{Path, PathBuf}, ptr, sync::Mutex};
use windows::Win32::{Graphics::{Gdi::HBITMAP, Imaging::*}, System::Com::*};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind { Blender, Fbx, Obj, Gltf, Stl, Mmd, Motion, Usd }

impl Kind {
    fn of(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?;
        if ext.len() > 14 { return None; }
        match ext.to_ascii_lowercase().as_str() {
            "fbx" => Some(Self::Fbx),
            "obj" => Some(Self::Obj),
            "glb" | "gltf" | "vrm" => Some(Self::Gltf),
            "stl" => Some(Self::Stl),
            "pmx" | "pmd" => Some(Self::Mmd),
            "bvh" => Some(Self::Motion),
            "usd" | "usda" | "usdc" => Some(Self::Usd),
            e if e.strip_prefix("blend").is_some_and(|s| s.bytes().all(|b| b.is_ascii_digit())) => Some(Self::Blender),
            _ => None,
        }
    }
}

pub(super) fn supports(path: &Path) -> bool { Kind::of(path).is_some() }
pub(super) fn enabled(path: &Path) -> bool { Kind::of(path).is_some_and(options::enabled) }

/// The folder memory cache knows only the main file's timestamp. Check sidecars on each revisit.
pub(super) fn uses_companion(path: &Path) -> bool {
    path.extension().is_some_and(|s| s.eq_ignore_ascii_case("gltf")) || Kind::of(path) == Some(Kind::Usd)
}

/// Only fixed, local siblings are eligible. Never follow a URI or path supplied by a model.
fn companion(kind: Kind, path: &Path) -> Option<(PathBuf, fs::Metadata)> {
    let local = |p: PathBuf| {
        let meta = fs::symlink_metadata(&p).ok()?;
        (crate::preview::local_file(&meta) && meta.file_attributes() & 0x400 == 0).then_some((p, meta))
    };
    if kind == Kind::Gltf && path.extension()?.eq_ignore_ascii_case("gltf") {
        return local(path.with_extension("bin"));
    }
    if kind != Kind::Usd { return None; }
    let thumbs = path.parent()?.join(".thumbs");
    if fs::symlink_metadata(&thumbs).ok()?.file_attributes() & 0x400 != 0 { return None; }
    let stem = path.file_stem()?.to_str()?;
    if let Some(image) = local(thumbs.join(format!("{stem}_thumbnail.png"))) { return Some(image); }
    let small = thumbs.join("256x256");
    if fs::symlink_metadata(&small).ok()?.file_attributes() & 0x400 != 0 { return None; }
    let name = path.file_name()?.to_str()?;
    [".png", "_transparent.png", "_light.png"].iter().find_map(|suffix| local(small.join(format!("{name}{suffix}"))))
}

fn saved_png(path: &Path) -> Option<Preview> {
    use windows::{core::HSTRING, Win32::Foundation::GENERIC_READ};
    unsafe {
        let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
        let decoder = factory.CreateDecoderFromFilename(&HSTRING::from(path.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand).ok()?;
        if decoder.GetContainerFormat().ok()? != GUID_ContainerFormatPng { return None; }
        let frame = decoder.GetFrame(0).ok()?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h).ok()?;
        if w.min(h) == 0 || w.max(h) > 4096 { return None; }
        let edge = w.max(h);
        if edge > 256 { (w, h) = ((w * 256 / edge).max(1), (h * 256 / edge).max(1)); }
        let src = WICConvertBitmapSource(&GUID_WICPixelFormat32bppPBGRA, &frame).ok()?;
        let scaler = factory.CreateBitmapScaler().ok()?;
        scaler.Initialize(&src, w, h, WICBitmapInterpolationModeFant).ok()?;
        let flip = factory.CreateBitmapFlipRotator().ok()?;
        flip.Initialize(&scaler, WICBitmapTransformFlipVertical).ok()?;
        let mut pixels = vec![0; Preview::bytes(w, h)?];
        flip.CopyPixels(ptr::null(), w * 4, &mut pixels).ok()?;
        Some(Preview { w, h, pixels })
    }
}

const MAX_FILE: u64 = 96 << 20;

fn read_limited(path: &Path, limit: u64) -> Option<Vec<u8>> {
    let file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    if size > limit { return None; }
    let mut bytes = Vec::with_capacity(size as usize);
    file.take(limit + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 == size).then_some(bytes)
}

fn preview(path: &Path, meta: &fs::Metadata, dir: Option<&Path>, make: bool) -> Option<Preview> {
    let kind = Kind::of(path)?;
    let extra = companion(kind, path);
    let entry = dir.map(|d| {
        let mut key = cache::entry(d, path, meta.last_write_time(), meta.len());
        if let Some((file, m)) = &extra {
            key = cache::entry(d, &key.join(file.file_name().unwrap()), m.last_write_time(), m.len());
        }
        key
    });
    if let Some(pic) = entry.as_deref().and_then(cache::load) { return Some(pic); }
    if !make { return None; }
    // A folder can queue many large meshes at once. Keep one import in memory per process,
    // leaving the cheap Blender and cache reads parallel. Recheck after waiting for another view.
    static IMPORT: Mutex<()> = Mutex::new(());
    let era = crate::wm::LISTING.current();
    let _guard = if kind == Kind::Blender { None } else { Some(IMPORT.lock().ok()?) };
    if !crate::wm::LISTING.is_live(era) || !options::enabled(kind) { return None; }
    if _guard.is_some() {
        if let Some(pic) = entry.as_deref().and_then(cache::load) { return Some(pic); }
    }
    let pic = match kind {
        Kind::Blender => blend::read(File::open(path).ok()?)?,
        Kind::Usd => {
            let (file, m) = extra.as_ref()?;
            if m.len() > 16 << 20 { return None; }
            saved_png(file)?
        }
        _ => {
            let bytes = read_limited(path, MAX_FILE)?;
            let mesh = match kind {
                Kind::Gltf => gltf::mesh(&bytes, extra.as_ref().map(|(p, _)| p.as_path()))?,
                Kind::Motion => motion::pose(&bytes)?,
                Kind::Mmd => geometry::mmd(&bytes)?,
                Kind::Stl => geometry::stl(&bytes)?,
                Kind::Obj | Kind::Fbx => geometry::import(&bytes, kind == Kind::Obj)?,
                _ => return None,
            };
            render::draw(mesh)?
        }
    };
    if let Some(entry) = entry {
        if options::enabled(kind) && path.metadata().is_ok_and(|m| m.last_write_time() == meta.last_write_time() && m.len() == meta.len()) {
            let _ = cache::save(&entry, &pic); // read-only or full cache: the preview still works
        }
    }
    Some(pic)
}

/// Worker threads only, with COM initialized. A cache probe never opens the scene.
pub(super) fn bitmap(path: &Path, meta: &fs::Metadata, px: i32, make: bool) -> Option<HBITMAP> {
    let store = if Kind::of(path) == Some(Kind::Blender) { cache::Store::Blender } else { cache::Store::Models };
    preview(path, meta, store.directory().as_deref(), make)?.bitmap(px)
}

/// A model never forces a placeholder to be downloaded. Called by COM-initialized workers only.
pub(crate) fn thumbnail(path: &Path, px: i32, make: bool) -> Option<HBITMAP> {
    if crate::icons_only::on() || !enabled(path) { return None; }
    let meta = path.metadata().ok()?;
    if !crate::preview::local_file(&meta) { return None; }
    bitmap(path, &meta, px, make)
}
