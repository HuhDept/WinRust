//! Geometría pura de parches 9-slice para texturas de UI (títulos de ventana, taskbar,
//! botones, píldoras del menú Inicio, mapa de reflexión Aero).
//! No hay llamadas a Windows; todo es aritmética segura con clamping.

/// Modo de estirado de una ranura de 9-slice.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum SliceStretch {
    /// Estirar la región central (y bordes cuando corresponde).
    Stretch,
    /// Repetir (tile) la región central.
    Tile,
}

/// Ranura de UI a la que se aplica un parche 9-slice.
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub enum SliceSlot {
    WindowCaptionActive,
    WindowCaptionInactive,
    TaskbarBg,
    StartPillRest,
    StartPillHover,
    StartPillPress,
    ButtonRest,
    ButtonHover,
    ButtonPress,
    AeroReflectionMap,
}

/// Márgenes de un parche 9-slice (en píxeles de la imagen fuente).
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct NineSliceMargins {
    pub left: u32,
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
}

/// Especificación de una ranura 9-slice dentro de un `TexturePackManifest`.
#[derive(Debug, Clone, Eq, PartialEq)]
pub struct NineSliceSpec {
    pub slot: SliceSlot,
    pub image: String,
    pub src_rect: [u32; 4], // [x, y, w, h] dentro de la imagen fuente
    pub margins: NineSliceMargins,
    pub stretch: SliceStretch,
    /// Si es true, los colores se asumen en espacio lineal para blend.
    pub linear_space: bool,
}

/// Un parche del 9-slice: rectángulo fuente y destino (en píxeles de destino, con signo para clamping).
#[derive(Debug, Clone, Copy, Eq, PartialEq)]
pub struct PatchRect {
    pub src: [i32; 4],  // [x, y, w, h]
    pub dst: [i32; 4],  // [x, y, w, h]
}

/// Calcula los 9 parches de un 9-slice dado el tamaño fuente, el rectángulo destino y los márgenes.
///
/// Cuando `dst_w < left + right` o `dst_h < top + bottom` se aplica clamping seguro:
/// las columnas/filas intermedias se comprimen a 0 y los bordes se solapan mínimamente
/// sin producir dimensiones negativas ni solapes de parches vecinos más allá del clamping.
pub fn compute_nine_slice_patches(
    src_w: i32,
    src_h: i32,
    dst_x: i32,
    dst_y: i32,
    dst_w: i32,
    dst_h: i32,
    margins: NineSliceMargins,
) -> [PatchRect; 9] {
    let l = margins.left as i32;
    let t = margins.top as i32;
    let r = margins.right as i32;
    let b = margins.bottom as i32;

    // Columnas fuente: [0, l), [l, src_w - r), [src_w - r, src_w)
    let c0_w = l.clamp(0, src_w);
    let c2_w = r.clamp(0, src_w.saturating_sub(c0_w));
    let c1_w = src_w.saturating_sub(c0_w).saturating_sub(c2_w);
    let cx = [0, c0_w, c0_w + c1_w];
    let cw = [c0_w, c1_w, c2_w];

    // Filas fuente: [0, t), [t, src_h - b), [src_h - b, src_h)
    let r0_h = t.clamp(0, src_h);
    let r2_h = b.clamp(0, src_h.saturating_sub(r0_h));
    let r1_h = src_h.saturating_sub(r0_h).saturating_sub(r2_h);
    let cy = [0, r0_h, r0_h + r1_h];
    let ch = [r0_h, r1_h, r2_h];

    // Columnas destino con clamping cuando dst_w < l + r.
    // Las columnas de borde ocupan su margen completo; la central toma el resto (puede ser 0).
    let dc0_w = l.clamp(0, dst_w);
    let dc2_w = r.clamp(0, dst_w.saturating_sub(dc0_w));
    let dc1_w = dst_w.saturating_sub(dc0_w).saturating_sub(dc2_w);
    let dx = [dst_x, dst_x + dc0_w, dst_x + dc0_w + dc1_w];
    let dw = [dc0_w, dc1_w, dc2_w];

    // Filas destino con clamping cuando dst_h < t + b.
    let dr0_h = t.clamp(0, dst_h);
    let dr2_h = b.clamp(0, dst_h.saturating_sub(dr0_h));
    let dr1_h = dst_h.saturating_sub(dr0_h).saturating_sub(dr2_h);
    let dy = [dst_y, dst_y + dr0_h, dst_y + dr0_h + dr1_h];
    let dh = [dr0_h, dr1_h, dr2_h];

    let mut patches = [PatchRect {
        src: [0, 0, 0, 0],
        dst: [0, 0, 0, 0],
    }; 9];
    let mut idx = 0;
    for row in 0..3usize {
        for col in 0..3usize {
            patches[idx] = PatchRect {
                src: [cx[col], cy[row], cw[col], ch[row]],
                dst: [dx[col], dy[row], dw[col], dh[row]],
            };
            idx += 1;
        }
    }
    patches
}

#[cfg(test)]
mod tests {
    use super::*;

    fn margins(l: u32, t: u32, r: u32, b: u32) -> NineSliceMargins {
        NineSliceMargins { left: l, top: t, right: r, bottom: b }
    }

    #[test]
    fn nueve_parches_exactos_sin_solapes() {
        let m = margins(10, 10, 10, 10);
        let patches = compute_nine_slice_patches(100, 100, 0, 0, 200, 200, m);
        assert_eq!(patches.len(), 9);
        // Sin dimensiones negativas.
        for p in &patches {
            assert!(p.src[2] >= 0 && p.src[3] >= 0);
            assert!(p.dst[2] >= 0 && p.dst[3] >= 0);
        }
        // Esquinas ocupan los márgenes completos en destino.
        assert_eq!(patches[0].dst, [0, 0, 10, 10]);       // arriba-izquierda
        assert_eq!(patches[2].dst, [190, 0, 10, 10]);     // arriba-derecha
        assert_eq!(patches[6].dst, [0, 190, 10, 10]);     // abajo-izquierda
        assert_eq!(patches[8].dst, [190, 190, 10, 10]);   // abajo-derecha
        // Centro se estira a lo restante.
        assert_eq!(patches[4].dst, [10, 10, 180, 180]);
        // Bordes superiores/inferiores.
        assert_eq!(patches[1].dst, [10, 0, 180, 10]);
        assert_eq!(patches[7].dst, [10, 190, 180, 10]);
        // Bordes izquierdo/derecho.
        assert_eq!(patches[3].dst, [0, 10, 10, 180]);
        assert_eq!(patches[5].dst, [190, 10, 10, 180]);
    }

    #[test]
    fn destino_mas_chico_que_margenes_clamping_seguro() {
        let m = margins(50, 50, 50, 50);
        let patches = compute_nine_slice_patches(100, 100, 0, 0, 60, 60, m);
        // Sin dimensiones negativas.
        for p in &patches {
            assert!(p.dst[2] >= 0 && p.dst[3] >= 0);
            assert!(p.src[2] >= 0 && p.src[3] >= 0);
        }
        // La columna/filas centrales se comprimen a 0 cuando no caben.
        assert_eq!(patches[4].dst[2], 0); // centro ancho 0
        assert_eq!(patches[4].dst[3], 0); // centro alto 0
        // Las esquinas siguen ocupando su margen (clamped al destino).
        assert_eq!(patches[0].dst, [0, 0, 50, 50]);
        assert_eq!(patches[2].dst, [50, 0, 10, 50]); // clamped: dst_x+dc0+dc1 = 0+50+0=50, dc2=10
    }

    #[test]
    fn destino_cero_no_panica() {
        let m = margins(10, 10, 10, 10);
        let patches = compute_nine_slice_patches(100, 100, 5, 5, 0, 0, m);
        for p in &patches {
            assert!(p.dst[2] >= 0 && p.dst[3] >= 0);
            assert_eq!(p.dst[2] + p.dst[3], 0);
        }
    }

    #[test]
    fn margen_mas_grande_que_fuente_se_clampea() {
        let m = margins(200, 200, 200, 200);
        let patches = compute_nine_slice_patches(100, 100, 0, 0, 200, 200, m);
        for p in &patches {
            assert!(p.src[2] >= 0 && p.src[3] >= 0);
            assert!(p.dst[2] >= 0 && p.dst[3] >= 0);
        }
    }
}
