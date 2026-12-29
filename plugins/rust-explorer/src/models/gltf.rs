//! glTF 2.0 geometry only. Follow the active scene, not every mesh in the library.
use super::{MAX_FILE, geometry::{tint, vector}, read_limited, render::{CLAY, LIMIT, Mesh}};
use base64::{Engine, engine::general_purpose::STANDARD};
use glam::{Mat4, Quat, Vec3};
use serde_json::Value;
use std::{borrow::Cow, collections::HashSet, path::Path};

fn number(v: &Value) -> Option<usize> { v.as_u64()?.try_into().ok() }
fn le32(b: &[u8]) -> Option<usize> { Some(u32::from_le_bytes(b.get(..4)?.try_into().ok()?) as usize) }

fn chunk<'a>(bytes: &mut &'a [u8], tag: &[u8; 4]) -> Option<&'a [u8]> {
    let size = le32(bytes)?;
    if bytes.get(4..8)? != tag { return None; }
    let (body, rest) = bytes[8..].split_at_checked(size)?;
    *bytes = rest;
    Some(body)
}

struct Access<'a> { bytes: &'a [u8], stride: usize, width: usize, count: usize }

impl Access<'_> {
    fn item(&self, i: usize) -> Option<&[u8]> {
        if i >= self.count { return None; }
        self.bytes.get(i.checked_mul(self.stride)?..)?.get(..self.width)
    }
}

struct Scene<'a> { doc: Value, data: Cow<'a, [u8]> }

impl Scene<'_> {
    fn access(&self, id: &Value, positions: bool) -> Option<Access<'_>> {
        let a = self.doc["accessors"].get(number(id)?)?;
        let v = self.doc["bufferViews"].get(number(&a["bufferView"])?)?;
        if !a["sparse"].is_null() || number(&v["buffer"])? != 0 { return None; }
        let width = match (positions, a["type"].as_str()?, number(&a["componentType"])?) {
            (true, "VEC3", 5126) => 12,
            (false, "SCALAR", 5121) => 1,
            (false, "SCALAR", 5123) => 2,
            (false, "SCALAR", 5125) => 4,
            _ => return None,
        };
        let count = number(&a["count"])?;
        let stride = number(&v["byteStride"]).unwrap_or(width);
        if stride < width || stride > 252 || count > 3 * LIMIT { return None; }
        let bytes = self.data.get(number(&v["byteOffset"]).unwrap_or_default()..)?
            .get(..number(&v["byteLength"])?)?.get(number(&a["byteOffset"]).unwrap_or_default()..)?;
        let view = Access { bytes, stride, width, count };
        view.item(count.checked_sub(1)?)?;
        Some(view)
    }

    fn primitive(&self, p: &Value, world: Mat4, out: &mut Mesh) -> Option<()> {
        let mode = number(&p["mode"]).unwrap_or(4);
        if !matches!(mode, 4..=6) || !p["extensions"]["KHR_draco_mesh_compression"].is_null() { return Some(()); }
        let pos = self.access(&p["attributes"]["POSITION"], true)?;
        let idx = if p["indices"].is_null() { None } else { Some(self.access(&p["indices"], false)?) };
        let count = idx.as_ref().map_or(pos.count, |a| a.count);
        let point = |i| {
            let j = match &idx {
                None => i,
                Some(a) => {
                    let mut bytes = [0; 4];
                    bytes[..a.width].copy_from_slice(a.item(i)?);
                    u32::from_le_bytes(bytes) as usize
                }
            };
            Some(world.transform_point3(vector(pos.item(j)?)?))
        };
        let color = number(&p["material"]).and_then(|id| {
            let material = self.doc["materials"].get(id)?;
            let c = &material["pbrMetallicRoughness"]["baseColorFactor"];
            let color = tint(Vec3::from_array(floats(c.as_array()?.get(..3)?)?));
            // A dark glass tint reads better than opaque white for translucent windows.
            let alpha = if material["alphaMode"] == "BLEND" { c[3].as_f64().unwrap_or(1.) as f32 } else { 1. };
            Some(Vec3::new(46., 64., 82.).lerp(color, alpha.clamp(0., 1.)))
        }).unwrap_or(CLAY);
        let step = if mode == 4 { 3 } else { 1 };
        for i in (2..count).step_by(step) {
            out.push([point(if mode == 6 { 0 } else { i - 2 })?, point(i - 1)?, point(i)?], color)?;
        }
        Some(())
    }

    fn draw(&self) -> Option<Mesh> {
        let nodes = self.doc["nodes"].as_array()?;
        if nodes.len() > 32_768 { return None; }
        let scene = number(&self.doc["scene"]).unwrap_or(0);
        let mut todo = Vec::new();
        if let Some(roots) = self.doc["scenes"][scene]["nodes"].as_array() {
            if roots.len() > nodes.len() { return None; }
            for id in roots { todo.push((number(id)?, Mat4::IDENTITY)); }
        } else {
            let mut children = HashSet::new();
            for node in nodes {
                for id in node["children"].as_array().into_iter().flatten() { children.insert(number(id)?); }
            }
            todo.extend((0..nodes.len()).filter(|i| !children.contains(i)).map(|i| (i, Mat4::IDENTITY)));
        }
        let mut out = Mesh::default();
        let mut translucent = Vec::new();
        let mut visited = HashSet::new();
        let mut budget = 64_000usize;
        while let Some((id, parent)) = todo.pop() {
            if !visited.insert(id) { return None; }
            let node = nodes.get(id)?;
            let world = parent * transform(node)?;
            if !world.is_finite() { return None; }
            if let Some(m) = number(&node["mesh"]) {
                let primitives = self.doc["meshes"].get(m)?["primitives"].as_array()?;
                budget = budget.checked_sub(primitives.len())?;
                for p in primitives {
                    let mat = number(&p["material"]).and_then(|i| self.doc["materials"].get(i));
                    if mat.is_some_and(|m| m["alphaMode"] == "BLEND") { translucent.push((p, world)); }
                    else { self.primitive(p, world, &mut out)?; }
                }
            }
            for child in node["children"].as_array().into_iter().flatten() {
                if todo.len() >= nodes.len() { return None; }
                todo.push((number(child)?, world));
            }
        }
        // A transparent shadow plane or panoramic backdrop can dwarf (or enclose) the entire
        // object when displayed without its texture. Keep glass, decals, and all-transparent models.
        let solid = out.span(0);
        let mut remaining = LIMIT - out.len();
        for (p, world) in translucent {
            let first = out.len();
            self.primitive(p, world, &mut out)?;
            remaining = remaining.checked_sub(out.len() - first)?;
            if solid > 0. && out.span(first) > solid * 1.25 { out.discard_from(first); }
        }
        Some(out)
    }
}

fn floats<const N: usize>(values: &[Value]) -> Option<[f32; N]> {
    if values.len() != N { return None; }
    let mut out = [0.; N];
    for (f, v) in out.iter_mut().zip(values) { *f = v.as_f64()? as f32; }
    Some(out)
}

fn transform(node: &Value) -> Option<Mat4> {
    if let Some(m) = node["matrix"].as_array() {
        let matrix = Mat4::from_cols_array(&floats(m)?);
        return (matrix.row(3) == glam::Vec4::W).then_some(matrix);
    }
    let mut m = Mat4::IDENTITY;
    if let Some(t) = node["translation"].as_array() { m = Mat4::from_translation(Vec3::from_array(floats(t)?)); }
    if let Some(r) = node["rotation"].as_array() {
        let q = Quat::from_array(floats(r)?);
        if !q.is_normalized() { return None; }
        m *= Mat4::from_quat(q);
    }
    if let Some(s) = node["scale"].as_array() { m *= Mat4::from_scale(Vec3::from_array(floats(s)?)); }
    Some(m)
}

pub(super) fn mesh(bytes: &[u8], sibling: Option<&Path>) -> Option<Mesh> {
    let (json, bin) = if bytes.starts_with(b"glTF") {
        if le32(bytes.get(4..)?)? != 2 || le32(bytes.get(8..)?)? != bytes.len() { return None; }
        let mut rest = &bytes[12..];
        (chunk(&mut rest, b"JSON")?, chunk(&mut rest, b"BIN\0"))
    } else { (bytes, None) };
    if json.len() > 16 << 20 { return None; }
    let doc: Value = serde_json::from_slice(json).ok()?;
    if doc["asset"]["version"] != "2.0" { return None; }
    let buffer = &doc["buffers"][0];
    let size = number(&buffer["byteLength"])?;
    if size > MAX_FILE as usize { return None; }
    let data = match buffer["uri"].as_str() {
        None => Cow::Borrowed(bin?.get(..size)?),
        Some(uri) if uri.starts_with("data:") => {
            let (mime, b64) = uri.split_once(',')?;
            if !mime.ends_with(";base64") { return None; }
            Cow::Owned(STANDARD.decode(b64).ok()?)
        }
        Some(uri) => {
            let path = sibling?;
            if !uri.eq_ignore_ascii_case(path.file_name()?.to_str()?) { return None; }
            Cow::Owned(read_limited(path, MAX_FILE)?)
        }
    };
    if data.len() != size { return None; }
    Scene { doc, data }.draw()
}
