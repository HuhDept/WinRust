//! Constantes de dimensao, rotacao 3D e projecao em perspectiva do painel.
pub(super) const PW: f64 = 884.0; // painel, distancia da camera e barra de tarefas, em unidades do desenho
pub(super) const PH: f64 = 446.0;
pub(super) const NEAR: f64 = 1500.0;
pub(super) const BAR: f64 = 48.0;
pub(super) const HERO: (f64, f64) = (1560.0, 468.0);
pub(super) const PAD: f64 = 6.0; // folga em volta de cada peca: a borda sai lisa
pub(super) const X: f64 = 388.0;
pub(super) const SOFT: f64 = 200.0 / 255.0;
pub(super) const FAINT: f64 = 26.0 / 255.0;
pub(super) const LINE: f64 = 56.0 / 255.0;

pub(super) type P3 = [f64; 3];
pub(super) fn rot_x(p: P3, a: f64) -> P3 { let (s, c) = a.to_radians().sin_cos(); [p[0], p[1] * c - p[2] * s, p[1] * s + p[2] * c] }
pub(super) fn rot_y(p: P3, a: f64) -> P3 { let (s, c) = a.to_radians().sin_cos(); [p[0] * c + p[2] * s, p[1], p[2] * c - p[0] * s] }

/// Camera a 1500 do plano, olhando para "at"; s = pixels por unidade no plano.
pub(super) fn project(p: P3, at: (f64, f64), s: f64, size: (f64, f64)) -> [f32; 4] {
    let w = 1.0 - p[2] / NEAR;
    [((at.0 * w + p[0] * s) / size.0 * 2.0 - w) as f32, (w - (at.1 * w - p[1] * s) / size.1 * 2.0) as f32, 0.0, w as f32]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rot_x_and_rot_y_ninety_degrees() {
        let rx = rot_x([0.0, 1.0, 0.0], 90.0);
        assert!(rx[0].abs() < 1e-12 && rx[1].abs() < 1e-12 && (rx[2] - 1.0).abs() < 1e-12);
        let ry = rot_y([1.0, 0.0, 0.0], 90.0);
        assert!(ry[0].abs() < 1e-12 && ry[1].abs() < 1e-12 && (ry[2] + 1.0).abs() < 1e-12);
    }

    #[test]
    fn project_maps_center_and_applies_perspective() {
        let center = project([0.0, 0.0, 0.0], (500.0, 250.0), 1.0, (1000.0, 500.0));
        assert_eq!(center, [0.0, 0.0, 0.0, 1.0]);

        let near_pt = project([100.0, 50.0, 750.0], (500.0, 250.0), 1.0, (1000.0, 500.0));
        assert!((near_pt[3] - 0.5).abs() < 1e-6);
        assert!((near_pt[0] / near_pt[3] - 0.4).abs() < 1e-6);
        assert!((near_pt[1] / near_pt[3] - 0.4).abs() < 1e-6);
    }
}
