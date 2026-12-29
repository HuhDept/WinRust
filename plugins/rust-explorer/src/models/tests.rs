use super::*;
use super::blend as reader;
use std::{env, io::Write};
use windows_sys::Win32::Graphics::Gdi::DeleteObject;

fn scene(header: &[u8], block: usize, big: bool) -> Vec<u8> {
    let mut data = header.to_vec();
    let number = |v: u32| if big { v.to_be_bytes() } else { v.to_le_bytes() };
    let mut push = |code: &[u8; 4], payload: &[u8]| {
        let mut head = vec![0; block];
        head[..4].copy_from_slice(code);
        let offset = if block == 32 { 16 } else { 4 };
        head[offset..offset + 4].copy_from_slice(&number(payload.len() as u32));
        data.extend(head);
        data.extend(payload);
    };
    push(b"REND", b"TEST");
    push(b"REND", &[0; 72]);
    let mut image = [number(1), number(2)].concat();
    image.extend([255, 0, 0, 128, 0, 0, 255, 255]); // bottom red, top blue
    push(b"TEST", &image);
    data
}

fn modern() -> Vec<u8> { scene(b"BLENDER17-01v0502", 32, false) }

#[test]
fn legacy_modern_and_compressed_scenes() {
    let data = modern();
    let mut gzip = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gzip.write_all(&data).unwrap();
    let zstd = zstd::encode_all(&data[..], 1).unwrap();
    for bytes in [scene(b"BLENDER_V280", 20, true), scene(b"BLENDER-v405", 24, false), data, gzip.finish().unwrap(), zstd] {
        let pic = reader::read(&bytes[..]).unwrap();
        assert_eq!((pic.w, pic.h), (1, 2));
        assert_eq!(pic.pixels, [0, 0, 128, 128, 255, 0, 0, 255]);
    }
}

#[test]
fn malformed_missing_and_oversize_previews_are_not_used() {
    let data = modern();
    for n in 0..data.len() { assert!(reader::read(&data[..n]).is_none()); }
    let test = data.len() - 32 - 16;
    for (at, bytes) in [(0, &b"invalid"[..]), (10, b"02"), (17 + 16, &[255; 8]), (test, b"GLOB"),
        (test + 16, &[8]), (test + 32, &[0; 4]), (test + 36, &[255; 4])] {
        let mut bad = data.clone();
        bad[at..at + bytes.len()].copy_from_slice(bytes);
        assert!(reader::read(&bad[..]).is_none());
    }
    assert!(reader::read(&[0x28, 0xb5, 0x2f, 0xfd][..]).is_none());
    assert!(reader::read(&[0x1f, 0x8b][..]).is_none());
}

#[test]
fn bitmap_keeps_aspect_orientation_and_alpha() {
    use windows_sys::Win32::Graphics::Gdi::{BITMAP, GetObjectW};
    let pic = reader::read(&modern()[..]).unwrap();
    unsafe {
        CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap();
        let bmp = pic.bitmap(64).unwrap();
        let mut bm: BITMAP = std::mem::zeroed();
        assert_ne!(GetObjectW(bmp.0, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _), 0);
        assert_eq!((bm.bmWidth, bm.bmHeight), (32, 64));
        let buf = std::slice::from_raw_parts(bm.bmBits as *const u8, 32 * 64 * 4);
        assert!(buf[2] >= 120 && buf[3] < 160 && buf[0] < 10, "bottom row is red with half alpha");
        assert!(buf[buf.len() - 4] >= 245, "top row is blue");
        DeleteObject(bmp.0);
        CoUninitialize();
    }
}

#[test]
fn persistent_cache_handles_changes_corruption_and_write_failures() {
    let _lock = crate::wm::LISTING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = env::temp_dir().join(format!("rx-cache-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let path = dir.join("cat.blend1");
    let data = modern();
    fs::write(&path, &data).unwrap();
    let m = path.metadata().unwrap();
    let cached = |make| preview(&path, &m, Some(&dir), make);
    assert!(cached(false).is_none());
    let pic = cached(true).unwrap();
    let (time, size) = (m.last_write_time(), m.len());
    let entry = cache::entry(&dir, &path, time, size);
    assert_ne!(entry, cache::entry(&dir, &path, time + 1, size));
    assert_ne!(entry, cache::entry(&dir, &path, time, size + 1));
    assert_ne!(entry, cache::entry(&dir, Path::new("other.blend1"), time, size));
    // A cache-only hit must work even when the file can no longer be opened.
    fs::remove_file(&path).unwrap();
    assert_eq!(cached(false).unwrap().pixels, pic.pixels);
    fs::write(&path, &data).unwrap();
    let mut bad = fs::read(&entry).unwrap();
    *bad.last_mut().unwrap() ^= 1;
    fs::write(&entry, bad).unwrap();
    assert!(cached(false).is_none());
    let current = path.metadata().unwrap();
    assert!(preview(&path, &current, Some(&path), true).is_some(), "unwritable cache");
    assert!(preview(&path, &current, Some(&dir), true).is_some());
    assert!(preview(&path, &current, Some(&dir), false).is_some());
    fs::write(&path, b"changed").unwrap();
    assert!(preview(&path, &path.metadata().unwrap(), Some(&dir), true).is_none());
    for file in fs::read_dir(&dir).unwrap().flatten() { fs::remove_file(file.path()).unwrap(); }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn scene_and_numbered_backups_only() {
    for name in ["scene.blend", "scene.BLEND", "scene.Blend1", "scene.blend12"] {
        assert!(supports(Path::new(name)));
        assert!(!crate::is_pic(Path::new(name))); // opening a scene must not open the photo viewer
    }
    for name in ["blend", "file.blend.tmp", "file.blender", "scene.blendx1", "a.blené"] {
        assert!(!supports(Path::new(name)));
    }
}

#[test]
fn model_families_match_extensions_only() {
    for (kind, extensions) in [
        (Kind::Blender, "BLEND blend1 blend12"), (Kind::Fbx, "fbx"), (Kind::Obj, "OBJ"), (Kind::Stl, "stl"),
        (Kind::Gltf, "GLB gltf Vrm"), (Kind::Usd, "usd USDA usdc"), (Kind::Motion, "bvh"), (Kind::Mmd, "pmx PMD"),
    ] {
        for ext in extensions.split_whitespace() { assert_eq!(Kind::of(Path::new(&format!("test.{ext}"))), Some(kind)); }
    }
    assert!(!supports(Path::new("name.glb.tmp")) && !supports(Path::new("obj")));
}

fn triangle() -> Vec<u8> {
    [0.0f32, 0., 0., 1., 0., 0., 0., 1., 0.].into_iter().flat_map(f32::to_le_bytes).collect()
}

#[test]
fn obj_and_both_stl_encodings_show_the_same_geometry() {
    let obj = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf -3 -2 -1\n";
    let ascii = b"solid block\nfacet normal 0 -1 0\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 0 1\nendloop\nendfacet\nendsolid\n";
    let mut binary = vec![0; 84 + 50];
    binary[..5].copy_from_slice(b"solid");
    binary[80] = 1;
    binary[96..132].copy_from_slice(&triangle());
    let a = render::draw(geometry::import(obj, true).unwrap()).unwrap();
    let b = render::draw(geometry::stl(ascii).unwrap()).unwrap();
    let c = render::draw(geometry::stl(&binary).unwrap()).unwrap();
    assert_eq!(a.pixels, b.pixels);
    assert!(c.pixels.chunks_exact(4).all(|p| p[3] == 255));
    let mut binary_up = binary.clone();
    binary_up[124..132].copy_from_slice(&[0, 0, 0, 0, 0, 0, 128, 63]);
    assert_eq!(render::draw(geometry::stl(&binary_up).unwrap()).unwrap().pixels, a.pixels);
    assert!(geometry::stl(&binary[..133]).is_none());
    assert!(geometry::import(&[0; 64], true).is_none());
}

#[test]
fn pmd_reads_indices_without_materials_and_rejects_out_of_range_indices() {
    let mut data = vec![0; 283];
    data[..3].copy_from_slice(b"Pmd");
    data.extend(3u32.to_le_bytes());
    for p in triangle().chunks_exact(12) {
        data.extend(p);
        data.extend([0; 26]);
    }
    data.extend(3u32.to_le_bytes());
    data.extend([0, 0, 1, 0, 2, 0]);
    assert!(geometry::mmd(&data).and_then(render::draw).is_some());
    *data.last_mut().unwrap() = 1;
    assert!(geometry::mmd(&data).is_none());
}

#[test]
fn compressed_preview_roundtrips_and_a_changed_bin_invalidates_the_cache() {
    let _lock = crate::wm::LISTING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = env::temp_dir().join(format!("rx-gltf-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let file = dir.join("model.gltf");
    let bin = dir.join("model.bin");
    let doc = serde_json::json!({
        "asset":{"version":"2.0"}, "nodes":[{"mesh":0}], "scenes":[{"nodes":[0]}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
        "accessors":[{"count":3,"type":"VEC3","componentType":5126,"bufferView":0}],
        "bufferViews":[{"buffer":0,"byteLength":36}],"buffers":[{"byteLength":36,"uri":"model.bin"}]
    });
    fs::write(&file, doc.to_string()).unwrap();
    fs::write(&bin, triangle()).unwrap();
    let meta = file.metadata().unwrap();
    let pic = preview(&file, &meta, Some(&dir), true).unwrap();
    assert_eq!(preview(&file, &meta, Some(&dir), false).unwrap().pixels, pic.pixels);
    let entry = fs::read_dir(&dir).unwrap().flatten().map(|e| e.path()).find(|p| p.extension().unwrap() == "thumb").unwrap();
    assert!(entry.metadata().unwrap().len() < pic.pixels.len() as u64);
    fs::write(&bin, [0; 2]).unwrap();
    assert!(preview(&file, &meta, Some(&dir), false).is_none());
    assert!(preview(&file, &meta, Some(&dir), true).is_none());
    for p in [file, bin, entry] { fs::remove_file(p).unwrap(); }
    fs::remove_dir(dir).unwrap();
}

#[test]
fn bvh_pose_uses_motion_and_hierarchy() {
    let header = "HIERARCHY ROOT hips { OFFSET 0 0 0 CHANNELS 1 Zrotation JOINT arm { OFFSET 0 1 0 CHANNELS 1 Zrotation End Site { OFFSET 1 0 0 } } }\nMOTION\nFrames: 3\nFrame Time: 0.04\n0 0\n";
    let take = |row| motion::pose(format!("{header}{row}\n0 0\n").as_bytes());
    let a = render::draw(take("0 0").unwrap()).unwrap();
    let b = render::draw(take("0 45").unwrap()).unwrap();
    assert!(a.pixels != b.pixels);
    assert!(take("0 NaN").is_none() && take("0").is_none());
}

#[test]
fn gltf_honors_strides_and_rejects_invalid_or_external_data() {
    use base64::{Engine, engine::general_purpose::STANDARD};
    let mut bytes = Vec::new();
    for v in triangle().chunks_exact(12) { bytes.extend(v); bytes.extend([0; 4]); }
    bytes.extend([0, 1, 2]);
    let mut doc = serde_json::json!({
        "asset":{"version":"2.0"}, "nodes":[{"mesh":0}], "scenes":[{"nodes":[0]}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1}]}],
        "accessors":[{"count":3,"type":"VEC3","componentType":5126,"bufferView":0},
            {"count":3,"type":"SCALAR","componentType":5121,"bufferView":1}],
        "bufferViews":[{"buffer":0,"byteLength":48,"byteStride":16},{"buffer":0,"byteOffset":48,"byteLength":3}],
        "buffers":[{"byteLength":51,"uri":format!("data:application/octet-stream;base64,{}", STANDARD.encode(bytes))}]
    });
    let draw = |doc: &serde_json::Value| gltf::mesh(doc.to_string().as_bytes(), None).and_then(render::draw);
    assert!(draw(&doc).is_some());
    doc["nodes"][0]["children"] = serde_json::json!([0]);
    assert!(draw(&doc).is_none());
    doc["nodes"][0]["children"] = serde_json::json!([]);
    doc["accessors"][1]["count"] = serde_json::json!(4);
    assert!(draw(&doc).is_none());
    doc["accessors"][1]["count"] = serde_json::json!(3);
    doc["buffers"][0]["uri"] = serde_json::json!("../other.bin");
    assert!(draw(&doc).is_none());
}

#[test]
fn malformed_models_and_degenerate_faces_do_not_generate_a_background_only_thumbnail() {
    for data in [&[][..], b"PMX ", b"Pmd", b"glTF", &[255; 128]] {
        assert!(geometry::mmd(data).is_none());
        assert!(gltf::mesh(data, None).is_none());
        assert!(motion::pose(data).is_none());
    }
    let mut mesh = render::Mesh::default();
    assert!(mesh.push([glam::Vec3::NAN; 3], render::CLAY).is_none());
    mesh.push([glam::Vec3::ZERO; 3], render::CLAY).unwrap();
    assert!(render::draw(mesh).is_none());
}

/// Optional smoke test against a folder of real projects, including the Windows bitmap conversion.
#[test]
#[ignore = "set WINRUST_MODEL_SAMPLES to a folder of previewable models"]
fn sample_folder() {
    let _lock = crate::wm::LISTING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let samples = env::var_os("WINRUST_MODEL_SAMPLES").unwrap();
    let dir = env::temp_dir().join(format!("rx-samples-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let files: Vec<_> = fs::read_dir(samples).unwrap().flatten().map(|f| f.path())
        .filter(|p| supports(p) && p.metadata().is_ok_and(|m| crate::preview::local_file(&m))).collect();
    assert!(!files.is_empty());
    unsafe { CoInitializeEx(None, COINIT_MULTITHREADED).ok().unwrap(); }
    for make in [true, false] {
        let started = std::time::Instant::now();
        let mut count = 0;
        for path in &files {
            let Some(pic) = preview(path, &path.metadata().unwrap(), Some(&dir), make) else {
                eprintln!("No preview for {}", path.display());
                continue;
            };
            assert!(pic.pixels.chunks_exact(4).any(|p| p[3] != 0));
            let bmp = pic.bitmap(96).unwrap();
            unsafe { DeleteObject(bmp.0); }
            count += 1;
        }
        eprintln!("{count}/{} previews with make={make} in {:?}", files.len(), started.elapsed());
        assert_eq!(count, files.len());
    }
    unsafe { CoUninitialize(); }
    for f in fs::read_dir(&dir).unwrap().flatten() { fs::remove_file(f.path()).unwrap(); }
    fs::remove_dir(dir).unwrap();
}
