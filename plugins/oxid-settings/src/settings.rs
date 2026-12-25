use crate::accent::swatches;
use crate::Glass;
use rust_glass::prelude::*;
use winrust_common::style as st;

impl Glass {
    /// The settings: a sidebar, the page it picks and the dock's preview under it.
    pub(crate) fn settings(&mut self, ctx: &mut Context) {
        let screen = ctx.screen;
        // the sidebar
        let side = rect(16.0, 16.0, 200.0, screen.height() - 32.0);
        Panel::new("side", side).padding(14.0).show(ctx, |ui| {
            ui.space(6.0);
            if let Some(id) = self.logo_id {
                ui.image(id, vec2(54.0, 54.0), 0.0);
                ui.space(8.0);
            }
            ui.heading("Oxid");
            ui.secondary(t!("Liquid Glass для WinRust", "Liquid Glass for WinRust", zh: "WinRust 液态玻璃停靠栏", es: "Vidrio líquido para WinRust", tw: "適用於 WinRust 的液態玻璃", uk: "Liquid Glass для WinRust"));
            ui.space(14.0);
            nav_list(ui, &mut self.page, &[(Icon::Drop, t!("Оформление", "Appearance", zh: "主题", es: "Apariencia", tw: "外觀", uk: "Оформлення")), (Icon::Grid, t!("Док", "Dock", zh: "停靠栏", es: "Dock", tw: "Dock", uk: "Док")), (Icon::Home, t!("Пуск и часы", "Start & Clock", zh: "开始菜单与时钟", es: "Inicio y reloj", tw: "開始與時鐘", uk: "Пуск і годинник"))]);
            ui.space(10.0);
            if ui.link(t!("Приветствие", "Welcome page", zh: "返回欢迎页", es: "Página de bienvenida", tw: "歡迎頁面", uk: "Привітання")).clicked() {
                self.welcome = true;
            }
        });

        let main = Rect { min: vec2(side.max.x + 16.0, 16.0), max: vec2(screen.max.x - 16.0, screen.max.y - 16.0) };
        let preview_h = 150.0;
        let content = Rect { min: main.min, max: vec2(main.max.x, main.max.y - preview_h) };
        let mut cfg = self.cfg;
        if self.font != 3 && st::custom_ui_font().is_some() {
            self.font = 3;
        }
        let (mut tint, mut clarity, mut appearance, mut round, mut font, mut icon, mut accent) = (self.tint, self.clarity, self.appearance, self.round, self.font, self.icon, self.accent);
        let (mut search, mut fill, mut float) = (self.search, self.fill, self.float);
        // the apps to offer: the ones on the dock now, and the ones already chosen
        self.frame += 1;
        if self.frame % 90 == 1 {
            self.seen = st::dock_seen();
        }
        let mut offer = self.seen.clone();
        for a in &self.apps {
            if !offer.iter().any(|x| &x.0 == a) {
                offer.push((a.clone(), a.trim_end_matches(".exe").to_string()));
            }
        }
        let mut apps = self.apps.clone();
        let page = self.page;
        Panel::new("main", content).padding(18.0).show(ctx, |ui| {
            ScrollArea::new().show(ui, |ui| match page {
                0 => {
                    section(ui, t!("Материал", "Material", zh: "材质", es: "Material", tw: "材質", uk: "Матеріал"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(t!("Жидкое стекло", "Liquid Glass", zh: "液态玻璃", es: "Vidrio líquido", tw: "液態玻璃", uk: "Рідке скло")).icon(Icon::Drop, Color::TEAL).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.liquid));
                        });
                        ui.separator();
                        SettingsRow::new(t!("Тема", "Appearance", zh: "主题", es: "Apariencia", tw: "外觀", uk: "Вигляд")).icon(Icon::Moon, Color::PURPLE).show(ui, |ui| {
                            ui.add(Segmented::new(&mut appearance, &[t!("Светлая", "Light", zh: "浅色", es: "Claro", tw: "淺色", uk: "Світла"), t!("Тёмная", "Dark", zh: "深色", es: "Oscuro", tw: "深色", uk: "Темна"), t!("Авто", "Auto", zh: "跟随系统", es: "Automático", tw: "自動", uk: "Авто")]).width(250.0));
                        });
                        ui.separator();
                        SettingsRow::new(t!("Оттенок", "Tint", zh: "着色强度", es: "Tinte", tw: "色調", uk: "Відтінок")).icon(Icon::Layers, Color::INDIGO).show(ui, |ui| {
                            ui.add(Slider::new(&mut tint, 0.0..=1.0).width(200.0));
                        });
                        ui.separator();
                        SettingsRow::new(t!("Прозрачность", "Clarity", zh: "清晰度", es: "Claridad", tw: "清晰度", uk: "Прозорість")).icon(Icon::Eye, Color::BLUE).show(ui, |ui| {
                            ui.add(Slider::new(&mut clarity, 0.0..=1.0).width(200.0));
                        });
                        if cfg.liquid {
                            ui.separator();
                            SettingsRow::new(t!("Обновление", "Refresh", zh: "背景刷新", es: "Actualizar", tw: "更新頻率", uk: "Оновлення")).icon(Icon::Layers, Color::GREEN).show(ui, |ui| {
                                const EVERY: [u8; 5] = [0, 1, 2, 5, 10];
                                let was = EVERY.iter().rposition(|&s| s <= cfg.look).unwrap_or(0);
                                let mut pick = was;
                                ui.add(Segmented::new(&mut pick, &[t!("Выкл", "Off", zh: "关闭", es: "Desactivado", tw: "關閉", uk: "Вимк"), t!("1 с", "1 s", zh: "1 秒", es: "1 s", tw: "1 秒", uk: "1 с"), t!("2 с", "2 s", zh: "2 秒", es: "2 s", tw: "2 秒", uk: "2 с"), t!("5 с", "5 s", zh: "5 秒", es: "5 s", tw: "5 秒", uk: "5 с"), t!("10 с", "10 s", zh: "10 秒", es: "10 s", tw: "10 秒", uk: "10 с")]).width(280.0));
                                if pick != was {
                                    cfg.look = EVERY[pick];
                                }
                            });
                            ui.caption(match cfg.look {
                                0 => t!("Стекло обновляет фон только когда окно появляется, исчезает или двигается под доком.", "The glass looks at what is behind it only when a window comes, goes or moves under the dock.", zh: "仅当停靠栏后方有窗口出现、移开或移动时更新玻璃背景。", es: "El vidrio mira lo que hay detrás solo cuando una ventana aparece, desaparece o se mueve bajo el dock.", tw: "僅在視窗於 Dock 下方開啟、關閉或移動時，液態玻璃才會更新背景。", uk: "Скло оновлює тло лише тоді, коли вікно з'являється, зникає або рухається під доком."),
                                1 => t!("Стекло обновляет фон каждую секунду, пока под доком есть окно, плавно переходя к новому кадру. Больше всего нагружает процессор.", "The glass looks at what is behind it every second while a window lies under the dock, and blends each look into the next: it never stands still. Uses the most processor time.", zh: "停靠栏后方有窗口时，每秒刷新背景并平滑过渡。此模式占用的处理器资源最多。", es: "El vidrio mira lo que hay detrás cada segundo mientras una ventana está bajo el dock y funde cada mirada con la siguiente: nunca se queda quieto. Es lo que más tiempo de procesador usa.", tw: "當 Dock 下方有視窗時，液態玻璃每秒都會更新背景並平滑過渡至下一個畫面，始終保持動態。此模式耗用最多處理器資源。", uk: "Скло оновлює тло щосекунди, поки під доком є вікно, плавно переходячи до нового кадру. Найбільше навантажує процесор."),
                                _ => t!("Как часто стекло обновляет фон, пока под доком есть окно. Каждый новый кадр плавно проявляется за секунду.", "How often the glass looks at what is behind it while a window lies under the dock. Each new look is blended in over a second.", zh: "停靠栏后方有窗口时，按选定间隔刷新背景。每次刷新会在一秒内平滑过渡。", es: "Cada cuánto mira el vidrio lo que hay detrás mientras una ventana está bajo el dock. Cada nueva mirada se funde durante un segundo.", tw: "當 Dock 下方有視窗時，液態玻璃更新背景的頻率。每次新畫面都會在 1 秒內平滑過渡。", uk: "Як часто скло оновлює тло, доки під доком є вікно. Кожен новий кадр плавно проявляється за секунду."),
                            });
                        }
                    });
                    section(ui, t!("Акцент", "Accent", zh: "强调色", es: "Énfasis", tw: "強調色", uk: "Акцент"), |ui| {
                        ui.horizontal(|ui| swatches(ui, &mut accent));
                    });
                    section(ui, t!("Шрифт", "Font", zh: "字体", es: "Fuente", tw: "字型", uk: "Шрифт"), |ui| {
                        ui.add(Segmented::new(&mut font, &["Inter", "Segoe UI Variable", "Segoe UI", t!("Другой", "Other", zh: "其他", es: "Otros", tw: "其他", uk: "Інший")]).fit());
                        if font == 3 {
                            let name = st::custom_ui_font().unwrap_or_default();
                            if name.is_empty() {
                                ui.caption(t!("Выберите шрифт в настройках WinRust (Персонализация → Оформление).", "Choose a custom font in WinRust Settings (Personalization → Appearance).", zh: "请在 WinRust 设置的「个性化 → 外观」中选择自定义字体。", es: "Elija una fuente personalizada en Configuración de WinRust (Personalización → Apariencia).", tw: "請在 WinRust 設定（個人化 → 外觀）中選擇自訂字型。", uk: "Виберіть шрифт у налаштуваннях WinRust (Персоналізація → Оформлення)."));
                            } else {
                                let note = format!("{}: {name}", t!("Выбрано в настройках WinRust", "Selected in WinRust Settings", zh: "已在 WinRust 设置中选择", es: "Seleccionada en Configuración de WinRust", tw: "已於 WinRust 設定中選取", uk: "Вибрано в налаштуваннях WinRust"));
                                ui.caption(&note);
                            }
                        } else {
                            ui.caption(t!("Inter: открытый шрифт, наиболее близкий к шрифту macOS.", "Inter is the open font closest to the Mac's own.", zh: "Inter 是一款接近 macOS 系统字体的开源字体。", es: "Inter es la fuente abierta más похожая a la del Mac.", tw: "Inter 是最接近 macOS 內建字型的開放字型。", uk: "Inter: відкритий шрифт, найближчий до шрифту macOS."));
                        }
                    });
                }
                1 => {
                    section(ui, t!("Док", "Dock", zh: "停靠栏", es: "Dock", tw: "Dock", uk: "Док"), |ui| {
                        ui.spacing = 4.0;
                        let mut height = st::nearest_size(&st::DOCK_HEIGHTS, cfg.dock as f32);
                        SettingsRow::new(t!("Размер дока", "Dock size", zh: "停靠栏大小", es: "Tamaño del dock", tw: "Dock 大小", uk: "Розмір дока")).icon(Icon::Window, Color::TEAL).show(ui, |ui| {
                            ui.add(Segmented::new(&mut height, &["XS", "S", "M", "L", "XL"]).width(230.0));
                        });
                        cfg.dock = st::DOCK_HEIGHTS[height.min(4)];
                        ui.separator();
                        SettingsRow::new(t!("Размер значков", "Icon size", zh: "图标大小", es: "Tamaño de los iconos", tw: "圖示大小", uk: "Розмір значків")).icon(Icon::Grid, Color::BLUE).show(ui, |ui| {
                            ui.add(Segmented::new(&mut icon, &["XS", "S", "M", "L", "XL"]).width(230.0));
                        });
                        ui.caption(t!("Часы и значки состояния подстраиваются под высоту дока. У значков остаётся отступ сверху и снизу, поэтому на небольшом доке они меньше.", "The clock and the status symbols follow the dock size. An icon keeps a little air above and below, so a small dock holds a smaller icon.", zh: "时钟和状态图标会随停靠栏高度调整。图标上下会留出空隙，停靠栏较小时图标也会相应缩小。", es: "El reloj y los símbolos de estado siguen el tamaño del dock. Un icono deja un poco de aire arriba y abajo, así que un dock pequeño lleva un icono más pequeño.", tw: "時鐘與狀態符號會隨 Dock 大小調整。圖示上下會保留間距，因此較小的 Dock 會顯示較小的圖示。", uk: "Годинник і значки стану підлаштовуються під висоту дока. У значків залишається відступ зверху й знизу, тому на невеликому доці вони менші."));
                        ui.separator();
                        SettingsRow::new(t!("Скругление", "Roundness", zh: "圆角大小", es: "Redondeo", tw: "圓角", uk: "Заокруглення")).icon(Icon::Window, Color::PURPLE).show(ui, |ui| {
                            ui.add(Slider::new(&mut round, 0.0..=1.0).width(200.0));
                        });
                    });
                }
                _ => {
                    section(ui, t!("Пуск", "Start", zh: "开始菜单", es: "Iniciar", tw: "開始", uk: "Пуск"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(t!("Быстрый доступ", "Quick access", zh: "快速访问", es: "Acceso rápido", tw: "快速存取", uk: "Швидкий доступ")).icon(Icon::Star, Color::YELLOW).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.favorites));
                        });
                    });
                }
            });
        });
        self.cfg = cfg;
        (self.tint, self.clarity, self.appearance, self.round, self.font, self.icon, self.accent) = (tint, clarity, appearance, round, font, icon, accent);
        (self.search, self.fill, self.float) = (search, fill, float);
        if apps != self.apps {
            st::set_dock_apps(&apps);
            self.apps = apps;
        }

        let area = Rect { min: vec2(main.min.x, main.max.y - preview_h), max: main.max };
        self.preview(ctx, area);
    }
}

