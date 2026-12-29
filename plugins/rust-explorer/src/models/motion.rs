//! A single BVH pose, sampled halfway through the take in the declared channel order.
use super::render::Mesh;
use glam::{Quat, Vec3, vec3};

pub(super) fn pose(data: &[u8]) -> Option<Mesh> {
    let text = std::str::from_utf8(data).ok()?;
    let (hierarchy, motion) = text.split_once("MOTION")?;
    if hierarchy.len() > 256 << 10 { return None; }
    let mut frames = motion.lines().map(str::trim).filter(|s| !s.is_empty());
    let count = frames.next()?.strip_prefix("Frames:")?.trim().parse::<usize>().ok()?;
    if count == 0 || !frames.next()?.starts_with("Frame Time:") { return None; }
    let mut values = frames.nth(count / 2)?.split_ascii_whitespace();
    let mut tokens = hierarchy.split_ascii_whitespace();
    let mut stack: Vec<(Vec3, Quat)> = Vec::new();
    let mut bones = Vec::new();
    let mut longest = 0.0f32;
    if tokens.next()? != "HIERARCHY" { return None; }
    while let Some(word) = tokens.next() {
        match word {
            "ROOT" | "JOINT" | "End" => {
                tokens.next()?; // name or Site
                if tokens.next()? != "{" || tokens.next()? != "OFFSET" || stack.len() >= 256 { return None; }
                let mut offset = || tokens.next()?.parse().ok();
                let mut pos = vec3(offset()?, offset()?, offset()?);
                let mut rot = Quat::IDENTITY;
                if word != "End" {
                    if tokens.next()? != "CHANNELS" { return None; }
                    let n = tokens.next()?.parse::<usize>().ok()?;
                    if n > 6 { return None; }
                    for _ in 0..n {
                        let channel = tokens.next()?;
                        let axis = match channel.as_bytes().first()? { b'X' => Vec3::X, b'Y' => Vec3::Y, b'Z' => Vec3::Z, _ => return None };
                        let v = values.next()?.parse::<f32>().ok()?;
                        if !v.is_finite() { return None; }
                        match &channel[1..] {
                            "position" => pos += axis * v,
                            "rotation" => rot *= Quat::from_axis_angle(axis, v.to_radians()),
                            _ => return None,
                        }
                    }
                }
                if let Some(&(origin, parent)) = stack.last() {
                    pos = origin + parent * pos;
                    rot = parent * rot;
                    longest = longest.max(pos.distance(origin));
                    bones.push((origin, pos));
                }
                if !pos.is_finite() || !rot.is_finite() || bones.len() > 2048 { return None; }
                stack.push((pos, rot));
            }
            "}" => { stack.pop()?; }
            _ => return None,
        }
    }
    if !stack.is_empty() || longest <= 0. { return None; }
    let mut mesh = Mesh::default();
    for (a, b) in bones {
        let Some(axis) = (b - a).try_normalize() else { continue };
        let radius = (a.distance(b) * 0.25).clamp(longest * 0.015, longest * 0.075);
        let x = axis.any_orthonormal_vector() * radius;
        let y = axis.cross(x);
        let ring = [x, y, -x, -y, x];
        for pair in ring.windows(2) {
            let (p, q) = (a + pair[0], a + pair[1]);
            let (r, s) = (b + pair[0] * 0.74, b + pair[1] * 0.74);
            let bone = vec3(113., 215., 255.);
            let joint = vec3(255., 187., 82.);
            mesh.push([p, q, r], bone)?;
            mesh.push([q, r, s], bone)?;
            mesh.push([a - axis * radius, p, q], joint)?;
            mesh.push([b + axis * radius, r, s], joint)?;
        }
    }
    Some(mesh)
}
