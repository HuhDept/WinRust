//! Advanced engine controls in Personalization: Era Variant, Native Window Frame, and Material Tier.
//!
//! Pure choice/apply helpers keep all state transitions unit-testable without Win32 or disk I/O.

use crate::{Op, Row};
use winrust_common::style::{
    self as st, MaterialTier, UserOverrides,
    era_variants::{ALL_VARIANTS, EraVariant},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AdvancedEngineOpt {
    EraVariant,
    WindowFrame,
    MaterialTier,
}
use AdvancedEngineOpt::*;

const TIER_OPTS: [MaterialTier; 3] = [
    MaterialTier::Tier2GpuHw,
    MaterialTier::Tier1OpaqueGdi,
    MaterialTier::Tier0HighContrast,
];

fn from_preset_label() -> &'static str {
    t!("Из пресета", "From preset", es: "Del preset", zh: "跟随预设", tw: "跟隨預設")
}

fn auto_label() -> &'static str {
    t!("Автоматически", "Automatic", es: "Automático", zh: "自动", tw: "自動")
}

fn native_frame_label() -> &'static str {
    t!("Нативная", "Native", es: "Nativo", zh: "原生", tw: "原生")
}

fn custom_frame_label() -> &'static str {
    t!("Своя (WinRust)", "Custom", es: "Personalizado", zh: "自定义", tw: "自訂")
}

fn tier_label(tier: MaterialTier) -> &'static str {
    match tier {
        MaterialTier::Tier2GpuHw => t!("GPU (Tier 2)", "GPU (Tier 2)", es: "GPU (Tier 2)", zh: "GPU（层级 2）", tw: "GPU（層級 2）"),
        MaterialTier::Tier1OpaqueGdi => t!("Классический непрозрачный (Tier 1)", "Classic opaque (Tier 1)", es: "Clásico opaco (Tier 1)", zh: "经典不透明（层级 1）", tw: "經典不透明（層級 1）"),
        MaterialTier::Tier0HighContrast => t!("Высокая контрастность (Tier 0)", "High contrast (Tier 0)", es: "Alto contraste (Tier 0)", zh: "高对比度（层级 0）", tw: "高對比（層級 0）"),
    }
}

pub(crate) fn variant_label(v: EraVariant) -> &'static str {
    match v {
        EraVariant::XpLunaBlue => "Windows XP — Luna Blue",
        EraVariant::XpLunaOlive => "Windows XP — Luna Olive",
        EraVariant::XpLunaSilver => "Windows XP — Luna Silver",
        EraVariant::XpRoyale => "Windows XP — Royale",
        EraVariant::XpZune => "Windows XP — Zune",
        EraVariant::Win7AeroGlass => "Windows 7 — Aero Glass",
        EraVariant::Win7AeroOpaque => "Windows 7 — Aero Opaque",
        EraVariant::Win7AeroBasic => "Windows 7 — Aero Basic",
        EraVariant::Win8Metro => "Windows 8 — Metro",
        EraVariant::Win81Modern => "Windows 8.1 — Modern",
        EraVariant::Win10FluentDark => "Windows 10 — Fluent Dark",
        EraVariant::Win10FluentLight => "Windows 10 — Fluent Light",
        EraVariant::Win11FluentLight => "Windows 11 — Fluent Light",
        EraVariant::Win11FluentDark => "Windows 11 — Fluent Dark",
        EraVariant::Win11HcAquatic => "Windows 11 — HC Aquatic",
        EraVariant::Win11HcDesert => "Windows 11 — HC Desert",
        EraVariant::Win11HcDusk => "Windows 11 — HC Dusk",
        EraVariant::Win11HcNightSky => "Windows 11 — HC Night Sky",
    }
}

fn format_value(label: &str, overridden: bool) -> String {
    format!("{label} · {}", super::overrides_ui::override_status_label(overridden))
}

fn era_variant_value() -> String {
    let ov = st::user_overrides();
    let eff = st::resolved().era_variant;
    let label = eff.map_or_else(from_preset_label, variant_label);
    format_value(label, ov.era_variant.is_some())
}

fn window_frame_value() -> String {
    let ov = st::user_overrides();
    let label = match ov.use_native_window_frame {
        None => from_preset_label(),
        Some(true) => native_frame_label(),
        Some(false) => custom_frame_label(),
    };
    format_value(label, ov.use_native_window_frame.is_some())
}

fn material_tier_value() -> String {
    let ov = st::user_overrides();
    let label = ov.material_tier.map_or_else(auto_label, tier_label);
    format_value(label, ov.material_tier.is_some())
}

impl AdvancedEngineOpt {
    pub(crate) fn choices_for(self, ov: &UserOverrides) -> (Vec<String>, Option<usize>) {
        match self {
            EraVariant => {
                let mut labels = vec![from_preset_label().to_string()];
                labels.extend(ALL_VARIANTS.iter().map(|&v| variant_label(v).to_string()));
                let cur = ov
                    .era_variant
                    .and_then(|v| ALL_VARIANTS.iter().position(|&x| x == v))
                    .map_or(0, |i| i + 1);
                (labels, Some(cur))
            }
            WindowFrame => {
                let labels = vec![
                    from_preset_label().to_string(),
                    native_frame_label().to_string(),
                    custom_frame_label().to_string(),
                ];
                let cur = match ov.use_native_window_frame {
                    None => 0,
                    Some(true) => 1,
                    Some(false) => 2,
                };
                (labels, Some(cur))
            }
            MaterialTier => {
                let mut labels = vec![auto_label().to_string()];
                labels.extend(TIER_OPTS.iter().map(|&t| tier_label(t).to_string()));
                let cur = ov
                    .material_tier
                    .and_then(|t| TIER_OPTS.iter().position(|&x| x == t))
                    .map_or(0, |i| i + 1);
                (labels, Some(cur))
            }
        }
    }

    pub(crate) fn apply_to(self, ov: &mut UserOverrides, index: usize) -> bool {
        match self {
            EraVariant => {
                if index == 0 {
                    ov.era_variant = None;
                    return true;
                }
                let Some(&v) = ALL_VARIANTS.get(index - 1) else { return false };
                ov.era_variant = Some(v);
            }
            WindowFrame => {
                ov.use_native_window_frame = match index {
                    0 => None,
                    1 => Some(true),
                    2 => Some(false),
                    _ => return false,
                };
            }
            MaterialTier => {
                if index == 0 {
                    ov.material_tier = None;
                    return true;
                }
                let Some(&t) = TIER_OPTS.get(index - 1) else { return false };
                ov.material_tier = Some(t);
            }
        }
        true
    }

    pub(crate) fn choices(self) -> (Vec<String>, Option<usize>) {
        self.choices_for(&st::user_overrides())
    }

    pub(crate) fn choose(self, index: usize) {
        let mut ok = false;
        let res = st::try_update_overrides(|o| {
            ok = self.apply_to(o, index);
        });
        if res.is_err() {
            super::write_denied_note();
        } else if ok {
            st::broadcast();
        }
    }
}

pub(crate) fn rows() -> Vec<Row> {
    vec![
        Row::Cycle(
            t!("Вариант эпохи", "Era variant", es: "Variante de la era", zh: "时代变体", tw: "時代變體").into(),
            era_variant_value,
            Op::AdvancedEngine(EraVariant),
        ),
        Row::Cycle(
            t!("Рамка окна", "Window frame", es: "Marco de ventana", zh: "窗口边框", tw: "視窗邊框").into(),
            window_frame_value,
            Op::AdvancedEngine(WindowFrame),
        ),
        Row::Cycle(
            t!("Уровень материалов", "Material tier", es: "Nivel de materiales", zh: "材质层级", tw: "材質層級").into(),
            material_tier_value,
            Op::AdvancedEngine(MaterialTier),
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::overrides_ui::{has_any_preset_overrides, reset_overrides_in};

    #[test]
    fn advanced_engine_pickers_round_trip_all_options() {
        for opt in [EraVariant, WindowFrame, MaterialTier] {
            let mut ov = UserOverrides::default();
            let (labels, cur) = opt.choices_for(&ov);
            assert_eq!(cur, Some(0));
            for i in 1..labels.len() {
                assert!(opt.apply_to(&mut ov, i), "{opt:?} index {i}");
                assert_eq!(opt.choices_for(&ov).1, Some(i));
            }
            assert!(!opt.apply_to(&mut ov, labels.len()));
            assert!(opt.apply_to(&mut ov, 0));
            assert_eq!(opt.choices_for(&ov).1, Some(0));
        }
    }

    #[test]
    fn reset_to_preset_clears_era_frame_and_tier_while_preserving_keep_flag() {
        let mut ov = UserOverrides {
            keep_overrides_on_preset_switch: true,
            ..Default::default()
        };
        assert!(EraVariant.apply_to(&mut ov, 1));
        assert!(WindowFrame.apply_to(&mut ov, 1));
        assert!(MaterialTier.apply_to(&mut ov, 2));
        assert!(has_any_preset_overrides(&ov, false));
        assert_eq!(ov.era_variant, Some(ALL_VARIANTS[0]));
        assert_eq!(ov.use_native_window_frame, Some(true));
        assert_eq!(ov.material_tier, Some(MaterialTier::Tier1OpaqueGdi));

        let reset = reset_overrides_in(&ov);
        assert!(reset.keep_overrides_on_preset_switch);
        assert!(!has_any_preset_overrides(&reset, false));
        assert_eq!(reset.era_variant, None);
        assert_eq!(reset.use_native_window_frame, None);
        assert_eq!(reset.material_tier, None);
    }

    #[test]
    fn rows_expose_all_three_advanced_controls() {
        let r = rows();
        assert_eq!(r.len(), 3);
        assert!(matches!(r[0], Row::Cycle(_, _, Op::AdvancedEngine(EraVariant))));
        assert!(matches!(r[1], Row::Cycle(_, _, Op::AdvancedEngine(WindowFrame))));
        assert!(matches!(r[2], Row::Cycle(_, _, Op::AdvancedEngine(MaterialTier))));
    }
}
