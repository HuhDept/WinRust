use super::render::{CLAY, LIMIT, Mesh};
use glam::{Vec3, vec3};

pub(super) fn tint(rgb: Vec3) -> Vec3 {
    if !rgb.is_finite() { return CLAY; }
    rgb.clamp(Vec3::ZERO, Vec3::ONE).powf(0.5) * 175. + vec3(46., 51., 58.)
}

/// ufbx resolves instances, pivot transforms, units and coordinate axes. No external files or animation playback.
pub(super) fn import(data: &[u8], obj: bool) -> Option<Mesh> {
    if obj && data.iter().take(4096).any(|&b| b == 0) { return None; } // compiled object file
    let scene = ufbx::load_memory(data, ufbx::LoadOpts {
        file_format: if obj { ufbx::FileFormat::Obj } else { ufbx::FileFormat::Fbx },
        target_axes: ufbx::axes_right_handed_y_up(),
        temp_allocator: ufbx::AllocatorOpts { memory_limit: 96 << 20, ..Default::default() },
        result_allocator: ufbx::AllocatorOpts { memory_limit: 160 << 20, ..Default::default() },
        ignore_animation: true, ignore_embedded: true, load_external_files: false,
        skip_skin_vertices: true, skip_mesh_parts: true, node_depth_limit: 128, ..Default::default()
    }).ok()?;
    let mut out = Mesh::default();
    let mut indices = Vec::new();
    let mut remaining = LIMIT;
    for node in &scene.nodes {
        let Some(source) = node.mesh.as_ref().filter(|_| node.visible) else { continue };
        remaining = remaining.checked_sub(source.num_triangles)?;
        if source.max_face_triangles > 4096 || source.num_faces > LIMIT { return None; }
        let position = |i: u32| {
            let v = source.vertices.get(*source.vertex_indices.get(i as usize)? as usize)?;
            let p = ufbx::transform_position(&node.geometry_to_world, *v);
            Some(vec3(p.x as f32, p.y as f32, p.z as f32))
        };
        let materials: Vec<_> = node.materials.iter().map(|m| {
            let base = &m.pbr.base_color;
            let c = base.value_vec4;
            if base.has_value { tint(vec3(c.x as f32, c.y as f32, c.z as f32)) } else { CLAY }
        }).collect();
        for (f, face) in source.faces.iter().enumerate() {
            if face.num_indices < 3 { continue; }
            let mat = source.face_material.get(f).copied().unwrap_or(0) as usize;
            let color = materials.get(mat).copied().unwrap_or(CLAY);
            if face.num_indices == 3 {
                let i = face.index_begin;
                out.push([position(i)?, position(i + 1)?, position(i + 2)?], color)?;
            } else {
                indices.resize((face.num_indices as usize - 2) * 3, 0);
                let n = ufbx::triangulate_face(&mut indices, source, *face) as usize;
                for tri in indices.chunks_exact(3).take(n) {
                    out.push([position(tri[0])?, position(tri[1])?, position(tri[2])?], color)?;
                }
            }
        }
    }
    Some(out)
}

fn take<'a>(data: &mut &'a [u8], n: usize) -> Option<&'a [u8]> {
    let (value, rest) = data.split_at_checked(n)?;
    *data = rest;
    Some(value)
}

fn uint(data: &mut &[u8], width: usize) -> Option<usize> {
    let mut bytes = [0; 4];
    bytes.get_mut(..width)?.copy_from_slice(take(data, width)?);
    Some(u32::from_le_bytes(bytes) as usize)
}

pub(super) fn vector(mut bytes: &[u8]) -> Option<Vec3> {
    let mut number = || Some(f32::from_le_bytes(take(&mut bytes, 4)?.try_into().ok()?));
    Some(vec3(number()?, number()?, number()?))
}

/// STL is usually Z-up. Check the binary size before looking for ASCII, even for a "solid" header.
pub(super) fn stl(data: &[u8]) -> Option<Mesh> {
    let mut out = Mesh::default();
    let up = |v: Vec3| vec3(v.x, v.z, -v.y);
    if data.len() >= 84 {
        let count = uint(&mut &data[80..], 4)?;
        if count <= LIMIT && data.len() == 84 + count * 50 {
            for f in data[84..].chunks_exact(50) {
                out.push([vector(&f[12..])?, vector(&f[24..])?, vector(&f[36..])?].map(up), CLAY)?;
            }
            return Some(out);
        }
    }
    let text = std::str::from_utf8(data).ok()?.trim_start();
    if !text.starts_with("solid") { return None; }
    let mut face = [Vec3::ZERO; 3];
    let mut i = 0;
    for line in text.lines() {
        let mut words = line.split_ascii_whitespace();
        if words.next() != Some("vertex") { continue; }
        let mut value = || words.next()?.parse().ok();
        face[i] = up(vec3(value()?, value()?, value()?));
        i += 1;
        if i == 3 { out.push(face, CLAY)?; i = 0; }
    }
    (i == 0).then_some(out)
}

/// MMD stores positions before materials, bones and physics. Read just the vertex and face arrays.
pub(super) fn mmd(mut data: &[u8]) -> Option<Mesh> {
    let (uv, index, bone) = if data.starts_with(b"PMX ") {
        take(&mut data, 8)?;
        let size = uint(&mut data, 1)?;
        let header = take(&mut data, size)?;
        if size < 8 || header[1] > 4 || !matches!(header[2], 1 | 2 | 4) || !matches!(header[5], 1 | 2 | 4) { return None; }
        for _ in 0..4 {
            let len = uint(&mut data, 4)?;
            take(&mut data, len)?;
        }
        (header[1] as usize * 16, header[2] as usize, header[5] as usize)
    } else if data.starts_with(b"Pmd") {
        take(&mut data, 3 + 4 + 20 + 256)?;
        (0, 2, 0)
    } else { return None };
    let count = uint(&mut data, 4)?;
    if count > LIMIT || count > data.len() / 32 { return None; }
    let mut vertices = Vec::with_capacity(count);
    for _ in 0..count {
        let p = vector(take(&mut data, 32 + uv)?)?;
        vertices.push(vec3(p.x, p.y, -p.z));
        let extra = if bone == 0 { 6 } else {
            let weights = match uint(&mut data, 1)? {
                0 => bone, 1 => bone * 2 + 4, 2 | 4 => bone * 4 + 16, 3 => bone * 2 + 40, _ => return None,
            };
            weights + 4
        };
        take(&mut data, extra)?;
    }
    let count = uint(&mut data, 4)?;
    if count > 3 * LIMIT || count.checked_rem(3)? != 0 { return None; }
    let mut out = Mesh::default();
    let mut vertex = || vertices.get(uint(&mut data, index)?).copied();
    for _ in 0..count / 3 { out.push([vertex()?, vertex()?, vertex()?], CLAY)?; }
    Some(out)
}
