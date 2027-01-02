//! Page selection, table and form navigation state.
use super::*;

pub struct Ui {
    pub page: Page,
    pub nav_open: bool,
    pub form_focus: Option<usize>,
    pub row_focus: bool,
    pub th: Theme,
    pub last_style: winrust_common::style::Style,
    pub last_theme_fixed: bool,
    pub rows: Vec<Row>,
    pub sel: Option<String>,
    /// Row order held while the pointer is over the list (see `keep_order`).
    pub hold: Option<Vec<String>>,
    pub hover_list: bool,
    pub expanded: HashSet<String>,
    pub sorts: HashMap<Page, (usize, bool)>,
    pub search: String,
    pub search_open: bool,
    pub speed_action_focus: bool,
    pub reveal_speed: bool,
    pub hit: Hit,
    pub mouse: (i32, i32),
    pub scroll: f64,
    pub drag: Option<(i32, f64)>,
    /// Sideways position of a table, and the drag of its bar: (x of the press, the position then).
    pub hscroll: f64,
    pub hdrag: Option<(i32, f64)>,
    pub perf_sel: PerfKind,
    pub toast: Option<(String, Instant)>,
    pub tip: Option<(String, (i32, i32))>,
    pub lay: Option<Lay>,
    pub last_click: Option<(Instant, String)>,
    /// Перетаскивание границы колонки: (граница i, x нажатия, ширина колонки i-1 в начале).
    pub col_drag: Option<(usize, i32, f64)>,
    pub head_drag: Option<HeadDrag>,
    /// Открыто ли окно «Запустить новую задачу» (текст живёт в настоящем поле ввода).
    pub run: bool,
}

impl Ui {
    pub fn new(page: Page, cfg: &store::Settings) -> Self {
        Self {
            page,
            nav_open: cfg.size.0 >= (tok::SIDE + tok::COL_MAX + 2 * tok::space::PAGE) as u32,
            form_focus: None,
            row_focus: false,
            th: current_theme(true),
            last_style: winrust_common::style::style(),
            last_theme_fixed: theme_fixed(),
            rows: vec![],
            sel: None,
            hold: None,
            hover_list: false,
            expanded: HashSet::new(),
            sorts: HashMap::from([(Page::Processes, (cfg.sort.min(7), cfg.desc))]),
            search: String::new(),
            search_open: false,
            speed_action_focus: false,
            reveal_speed: false,
            hit: Hit::None,
            mouse: (0, 0),
            scroll: 0.0,
            drag: None,
            hscroll: 0.0,
            hdrag: None,
            perf_sel: PerfKind::Cpu,
            toast: None,
            tip: None,
            lay: None,
            last_click: None,
            col_drag: None,
            head_drag: None,
            run: false,
        }
    }

    pub fn sort_of(&self, p: Page) -> (usize, bool) {
        self.sorts.get(&p).copied().unwrap_or_else(|| default_sort(p))
    }
    pub fn page_has_search(&self) -> bool {
        matches!(self.page, Page::Processes | Page::Users | Page::Details | Page::Services | Page::Startup | Page::History | Page::Rules)
    }
    pub fn has_table(&self) -> bool {
        self.page_has_search()
    }
    pub fn has_rows(&self) -> bool {
        self.has_table() || self.page == Page::Boost
    }
}
