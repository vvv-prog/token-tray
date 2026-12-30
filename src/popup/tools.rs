use super::*;
use crate::cli::{Panel, Progress};
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_LBUTTONUP, WM_MOUSEWHEEL};

const COMIC_ROW: u32 = rgb(24, 24, 33);
const FILTER: i32 = 46;
const STEP: i32 = 57;
const FOOT: i32 = 52;
#[derive(Default)]
pub(super) struct Tools {
    pub active: bool,
    pub panel: Panel,
    catalog: bool,
    page: usize,
    limit: usize,
    top: i32,
    bottom: i32,
}

impl Tools {
    fn total(&self) -> usize {
        if self.catalog {
            self.panel.tools.len() - self.panel.installed()
        } else {
            self.panel.installed()
        }
    }
    fn pages(&self) -> usize {
        self.total().div_ceil(self.limit.max(1)).max(1)
    }
    fn first(&self) -> usize {
        self.page * self.limit
            + if self.catalog {
                self.panel.installed()
            } else {
                0
            }
    }
    fn count(&self) -> usize {
        self.total()
            .saturating_sub(self.page * self.limit)
            .min(self.limit)
    }
    fn foot(&self) -> i32 {
        self.bottom - FOOT
    }
    fn bulk(&self) -> bool {
        !self.panel.busy && !self.catalog && self.panel.bulk_count() >= 2
    }
    pub fn layout(&mut self, quota: i32, dpi: u32, header: i32) -> i32 {
        self.top = (header * 96 + dpi as i32 / 2) / dpi as i32 + FILTER;
        let height = quota.max(scale(self.top + STEP + FOOT, dpi));
        self.bottom = (height * 96 + dpi as i32 / 2) / dpi as i32;
        self.limit = ((self.foot() - self.top) / STEP).max(1) as usize;
        self.page = self.page.min(self.pages() - 1);
        height
    }
    fn stride(&self) -> i32 {
        ((self.foot() - self.top) / self.limit.max(1) as i32).clamp(STEP, 70)
    }
    fn start(&self) -> i32 {
        self.top + (self.stride() - STEP) / 2
    }
    fn action_rect(&self, i: usize, dpi: u32) -> RECT {
        let y = self.start() + i as i32 * self.stride();
        rect(
            scale(276, dpi),
            scale(y + 12, dpi),
            scale(358, dpi),
            scale(27, dpi),
        )
    }

    pub(super) fn hover_target(
        &self,
        pointer: Option<(i32, i32)>,
        dpi: u32,
    ) -> Option<(usize, bool)> {
        let point = pointer?;
        let s = |n| scale(n, dpi);
        for i in 0..self.count() {
            let y = self.start() + i as i32 * self.stride();
            if contains(rect(s(12), s(y), s(372), s(51)), point) {
                return Some((
                    i,
                    !self.panel.busy && contains(self.action_rect(i, dpi), point),
                ));
            }
        }
        if !self.panel.busy && contains(rect(s(12), s(self.foot() + 5), s(372), s(35)), point) {
            return Some((self.count(), self.bulk() && point.0 >= s(197)));
        }
        None
    }

    fn turn(&mut self, forward: bool) {
        self.page = if forward {
            (self.page + 1).min(self.pages() - 1)
        } else {
            self.page.saturating_sub(1)
        };
    }
    pub fn input(&mut self, msg: u32, w: WPARAM, l: LPARAM, dpi: u32, h: i32) -> Option<Action> {
        if msg == WM_KEYDOWN {
            return match w {
                9 => Some(if self.active {
                    Action::Quota
                } else {
                    Action::Tools
                }),
                37 | 39 if self.active => {
                    self.turn(w == 39);
                    None
                }
                116 if self.active && !self.panel.busy => Some(Action::Check),
                _ => None,
            };
        }
        if msg == WM_MOUSEWHEEL {
            if self.active {
                self.turn(((w >> 16) as i16) < 0)
            }
            return None;
        }
        if msg != WM_LBUTTONUP {
            return None;
        }
        let x = (l as i16 as i32) * 96 / dpi as i32;
        let py = (l >> 16) as i16 as i32;
        let y = py * 96 / dpi as i32;
        if py < h {
            return match x {
                12..=134 if self.active => Some(Action::Quota),
                135..=246 if !self.active => Some(Action::Tools),
                _ => None,
            };
        }
        if !self.active {
            return None;
        }
        if y < self.top {
            if !(self.top - FILTER + 4..self.top - FILTER + 36).contains(&y) {
                return None;
            }
            match x {
                12..=108 => {
                    self.catalog = false;
                    self.page = 0;
                }
                109..=199 => {
                    self.catalog = true;
                    self.page = 0;
                }
                245..=284 if self.pages() > 1 => self.turn(false),
                334..=372 if self.pages() > 1 => self.turn(true),
                _ => {}
            }
        } else if y >= self.foot() {
            if !self.panel.busy && (self.foot() + 5..self.foot() + 40).contains(&y) {
                match x {
                    12..=187 if self.bulk() => return Some(Action::Check),
                    197..=372 if self.bulk() => return Some(Action::All),
                    12..=372 if !self.bulk() => return Some(Action::Check),
                    _ => {}
                }
            }
        } else if y >= self.start() && !self.panel.busy {
            let i = ((y - self.start()) / self.stride()) as usize;
            if i < self.count() && contains(self.action_rect(i, dpi), (l as i16 as i32, py)) {
                let index = self.first() + i;
                let (_, _, _, _, status, _) = self.panel.row(index)?;
                if status == "unknown"
                    && (crate::cli::builtin_agy(&self.panel.tools[index])
                        || crate::cli::npm_codex(&self.panel.tools[index]))
                {
                    return Some(Action::Check);
                }
                if status != "up-to-date" {
                    return Some(Action::One(index));
                }
            }
        }
        None
    }
}

fn contains(bounds: RECT, (x, y): (i32, i32)) -> bool {
    (bounds.left..bounds.right).contains(&x) && (bounds.top..bounds.bottom).contains(&y)
}

fn tr<'a>(v: &View, zh: &'a str, en: &'a str) -> &'a str {
    v.config.lang.pair(zh, en)
}
fn status(v: &View) -> String {
    let p = &v.tools.panel;
    if !v.tools.active {
        return summary(v);
    }
    if p.busy {
        return match &*p.progress.lock().unwrap_or_else(|e| e.into_inner()) {
            Progress::Tool { index, total, .. } => {
                format!("{} {index}/{total}", tr(v, "任务", "Task"))
            }
            Progress::Scan => tr(v, "检查中", "Checking").into(),
            Progress::Verify => tr(v, "复查中", "Verifying").into(),
        };
    }
    if p.failed {
        return tr(v, "操作失败", "Failed").into();
    }
    if let Some((_, failed)) = p.report {
        if failed > 0 {
            return format!("{} {}", failed, tr(v, "项失败", "failed"));
        }
    }
    if let Some((n, 0)) = p.report {
        if p.updates() == 0 {
            return format!("{} {}", n, tr(v, "项完成", "done"));
        }
    }
    if p.updates() == 1 {
        tr(v, "1 项可更新", "1 update").into()
    } else {
        format!("{} {}", p.updates(), tr(v, "项可更新", "updates"))
    }
}
pub(super) fn comic_tabs(c: &mut Canvas, v: &View) {
    let s = |n| scale(n, v.dpi);
    let m = v.metrics;
    let (x, r) = if v.tools.active {
        (134, 242)
    } else {
        (12, 139)
    };
    let shape = |x, r, y| rect(s(x), m.plate_y(y), s(r), m.plate_y(43) - m.plate_y(7));
    c.slash(CRIMSON, shape(x + 3, r + 3, 12), scale_f32(12., v.dpi), 1.);
    c.slash(PAPER, shape(x, r, 7), scale_f32(12., v.dpi), 1.);
    c.slash(
        YELLOW,
        rect(s(253), m.plate_y(12), s(372), m.plate_y(40) - m.plate_y(12)),
        scale_f32(10., v.dpi),
        1.,
    );
}
pub(super) unsafe fn header(dc: HDC, v: &View, title: *mut c_void, detail: *mut c_void) {
    let s = |n| scale(n, v.dpi);
    let comic = v.config.theme == Theme::PhantomComic;
    let h = v.metrics.header_h;
    let active = v.tools.active;
    let n = v.tools.panel.updates();
    let mut cli = tr(v, "CLI 管理", "CLI").to_string();
    if !active && n > 0 {
        cli.push_str(&format!(" · {n}"))
    }
    for (on, name, x, r) in [
        (!active, window_title(v.config), 12, 138),
        (active, cli.as_str(), 136, 242),
    ] {
        let font = if on { title } else { detail };
        SelectObject(dc, font);
        let color = if on {
            if comic {
                INK
            } else {
                TITLE
            }
        } else {
            MUTED
        };
        let y = if comic && on { -s(2) } else { 0 };
        draw_text(
            dc,
            name,
            rect(s(x + 4), y, s(r - 4), h),
            v.ink(color),
            DT_CENTER,
        );
        if on && v.high_contrast {
            windows_sys::Win32::Graphics::Gdi::DrawFocusRect(
                dc,
                &rect(s(x + 4), s(3), s(r - 4), h - s(6)),
            );
        }
        if on && !comic {
            let center = s((x + r) / 2);
            let half = (text_width(dc, name) / 2).min(s(49));
            rounded(
                dc,
                rect(center - half, h - s(6), center + half, s(2)),
                s(2),
                v.ink(FILL),
            );
        }
    }
    SelectObject(dc, detail);
    draw_text(
        dc,
        &status(v),
        rect(s(259), 0, s(365), h),
        if comic {
            INK
        } else {
            let panel = &v.tools.panel;
            let failed =
                active && !panel.busy && (panel.failed || panel.report.is_some_and(|(_, n)| n > 0));
            let low = if active {
                None
            } else {
                v.cards
                    .iter()
                    .filter_map(|c| c.snap.low_quota().map(|v| v.2))
                    .min_by(f64::total_cmp)
            };
            header_color(v, active, failed, low)
        },
        if comic { DT_CENTER } else { DT_RIGHT },
    );
}
pub(super) fn header_color(v: &View, active: bool, failed: bool, low: Option<f64>) -> u32 {
    v.ink(if failed || (!active && balance_alert(v)) {
        CORAL
    } else {
        low.map_or(MUTED, |pct| quota_color(pct, true))
    })
}
fn indicator_x(elapsed: u64) -> i32 {
    let ms = elapsed % 1800;
    22 + ((1. - (ms as f64 * std::f64::consts::TAU / 1800.).cos()) * 130.) as i32
}
fn controls(
    t: &Tools,
    comic: bool,
    reduced_motion: bool,
    mut fill: impl FnMut(i32, i32, i32, i32, u32),
) {
    let (x, r) = if t.catalog { (109, 199) } else { (12, 108) };
    fill(
        x,
        t.top - FILTER + 4,
        r,
        32,
        if comic { CYAN } else { GLASS_FILTER },
    );
    let y = t.foot() + 5;
    fill(12, y, if t.bulk() { 187 } else { 372 }, 35, GLASS_BUTTON);
    if t.panel.busy {
        // External package managers do not provide reliable byte counts.
        let x = if reduced_motion {
            152
        } else {
            indicator_x(crate::model::now_ms())
        };
        fill(x, y + 31, x + 80, 3, if comic { YELLOW } else { FILL });
    }
    if t.bulk() {
        fill(
            197,
            y,
            372,
            35,
            if t.panel.busy {
                GLASS_BUTTON
            } else if comic {
                YELLOW
            } else {
                GLASS_ACTION
            },
        );
    }
}
pub(super) fn comic_rows(c: &mut Canvas, v: &View) {
    let s = |n| scale(n, v.dpi);
    let t = &v.tools;
    controls(t, true, false, |x, y, r, h, col| {
        c.slash(col, rect(s(x), s(y), s(r), s(h)), s(7.min(h)) as f32, 1.)
    });
    for i in 0..t.count() {
        let y = t.start() + i as i32 * t.stride();
        let update = t.panel.row(t.first() + i).is_some_and(|r| r.5);
        c.slash(COMIC_ROW, rect(s(12), s(y), s(372), s(51)), s(9) as f32, 1.);
        if update || t.catalog {
            c.slash(
                if update { YELLOW } else { CYAN },
                rect(s(276), s(y + 13), s(358), s(25)),
                s(8) as f32,
                1.,
            );
        }
    }
}
pub(super) unsafe fn draw_body(dc: HDC, v: &View) {
    let ink = |c| v.ink(c);
    let s = |n| scale(n, v.dpi);
    let title = make_font(v.config.lang, -v.metrics.title, 700);
    let heading = make_font(v.config.lang, -s(14), 700);
    let detail = make_font(v.config.lang, -s(12), 400);
    let old = SelectObject(dc, title);
    SetDCBrushColor(dc, ink(GLASS_BG));
    FillRect(
        dc,
        &rect(0, 0, v.width(), v.height),
        GetStockObject(DC_BRUSH),
    );
    header(dc, v, title, detail);
    let t = &v.tools;
    let hot = |bounds| v.pointer.is_some_and(|p| contains(bounds, p));
    let button = |bounds: RECT, fill| {
        if !t.panel.busy && bounds.top >= s(t.foot()) && hot(bounds) {
            mix(ink(fill), ink(FILL), 0.16)
        } else {
            ink(fill)
        }
    };
    controls(t, false, v.reduced_motion, |x, y, r, h, col| {
        let bounds = rect(s(x), s(y), s(r), s(h));
        rounded(dc, bounds, s(14.min(h)), button(bounds, col));
    });
    for i in 0..t.count() {
        let y = t.start() + i as i32 * t.stride();
        let Some((_, _, _, _, state, update)) = t.panel.row(t.first() + i) else {
            continue;
        };
        let row = rect(s(12), s(y), s(372), s(51));
        let surface = ink(if hot(row) { HOVER } else { GLASS_ROW });
        rounded(dc, row, s(22), surface);
        marks::draw(
            dc,
            &t.panel.tools[t.first() + i].definition.id,
            s(20),
            s(y + 17),
            s(16),
            ink(if update { FILL } else { MUTED }),
            surface,
        );
        if state != "up-to-date" {
            let bounds = t.action_rect(i, v.dpi);
            let fill = if t.panel.busy {
                GLASS_BUTTON
            } else if update {
                GLASS_ACTION
            } else {
                GLASS_INSTALL
            };
            let color = if !t.panel.busy && hot(bounds) {
                mix(ink(fill), ink(FILL), 0.14)
            } else {
                ink(fill)
            };
            rounded(dc, bounds, s(14), color);
        }
    }
    body_text(dc, v, heading, detail);
    SelectObject(dc, old);
    for f in [title, heading, detail] {
        DeleteObject(f);
    }
}
pub(super) unsafe fn body_text(dc: HDC, v: &View, heading: *mut c_void, detail: *mut c_void) {
    let t = &v.tools;
    let p = &t.panel;
    let s = |n| scale(n, v.dpi);
    let comic = v.config.theme == Theme::PhantomComic;
    let accent = if comic { YELLOW } else { EMERALD };
    let secondary = if comic { COMIC_MUTED } else { MUTED };
    let text = |font, x, y, r, h, color, align, txt: &str| {
        SelectObject(dc, font);
        if !comic
            && font == heading
            && align == DT_CENTER
            && text_width(dc, txt) > s(r) - s(x) - s(4)
        {
            SelectObject(dc, detail);
        }
        draw_text(dc, txt, rect(s(x), s(y), s(r), s(h)), v.ink(color), align);
    };
    let filter_y = t.top - FILTER + 4;
    let installed = format!("{}  {}", tr(v, "已安装", "Installed"), p.installed());
    text(
        heading,
        12,
        filter_y,
        108,
        32,
        if t.catalog {
            secondary
        } else if comic {
            INK
        } else {
            TITLE
        },
        DT_CENTER,
        &installed,
    );
    text(
        heading,
        109,
        filter_y,
        199,
        32,
        if !t.catalog {
            secondary
        } else if comic {
            INK
        } else {
            TITLE
        },
        DT_CENTER,
        tr(v, "工具库", "Catalog"),
    );
    if t.pages() > 1 {
        text(
            heading,
            245,
            filter_y,
            284,
            32,
            if t.page > 0 { TITLE } else { secondary },
            DT_CENTER,
            "‹",
        );
        text(
            detail,
            284,
            filter_y,
            334,
            32,
            BODY,
            DT_CENTER,
            &format!("{} / {}", t.page + 1, t.pages()),
        );
        text(
            heading,
            334,
            filter_y,
            372,
            32,
            if t.page + 1 < t.pages() {
                TITLE
            } else {
                secondary
            },
            DT_CENTER,
            "›",
        );
    }
    if t.count() == 0 {
        let label = if p.busy {
            tr(v, "正在检查本机工具与版本…", "Checking tools and versions…")
        } else if !p.checked {
            tr(
                v,
                "点击「检查更新」开始扫描",
                "Select Check to scan for tools",
            )
        } else if t.catalog {
            tr(v, "工具均已安装", "All tools installed")
        } else {
            tr(
                v,
                "未检测到工具，打开工具库查看",
                "No tools found. Open Catalog to browse.",
            )
        };
        text(
            heading,
            16,
            t.top,
            368,
            t.foot() - t.top,
            secondary,
            DT_CENTER,
            label,
        );
    }
    for i in 0..t.count() {
        let Some((name, source, current, latest, state, update)) = p.row(t.first() + i) else {
            continue;
        };
        let y = t.start() + i as i32 * t.stride();
        let tool = &p.tools[t.first() + i];
        let codex = crate::cli::npm_codex(tool);
        let managed = crate::cli::builtin_agy(tool) || codex;
        let version = if t.catalog {
            let label = tr(v, "未安装", "Not installed");
            let packages = &tool.definition.packages;
            if comic {
                label.into()
            } else if packages.npm.is_some() {
                format!("{label}  ·  npm")
            } else if packages.pypi.is_some() {
                format!("{label}  ·  PyPI")
            } else {
                label.into()
            }
        } else {
            let curr = current.unwrap_or("—");
            if !tool.definition.custom && tool.definition.id == "zcode" {
                format!("{curr}  ·  {}", tr(v, "仅本地版本", "Local version only"))
            } else if managed {
                let installed = tr(v, "已安装", "Installed");
                if state == "outdated" {
                    format!("{installed} {curr}  →  {}", latest.unwrap_or("—"))
                } else if state == "unknown" {
                    format!(
                        "{installed} {curr} · {}",
                        tr(v, "未核实新版", "Not checked")
                    )
                } else {
                    if codex {
                        format!("{installed} {curr}  ·  npm")
                    } else {
                        format!("{installed} {curr}")
                    }
                }
            } else if state == "outdated" {
                format!("{curr}  →  {}   ·   {source}", latest.unwrap_or("—"))
            } else {
                format!("{curr}   ·   {source}")
            }
        };
        if comic {
            marks::draw(
                dc,
                &tool.definition.id,
                s(20),
                s(y + 17),
                s(16),
                if update { YELLOW } else { CYAN },
                COMIC_ROW,
            );
        }
        text(heading, 42, y + 5, 272, 23, TITLE, DT_LEFT, name);
        text(
            detail,
            42,
            y + 26,
            272,
            19,
            if update { accent } else { secondary },
            DT_LEFT,
            &version,
        );
        let (label, color) = if update && state == "unknown" {
            (
                tr(v, "检查并更新", "Run updater"),
                if comic { INK } else { EMERALD },
            )
        } else if update {
            (tr(v, "更新", "Update"), if comic { INK } else { EMERALD })
        } else if t.catalog {
            (
                if p.tools[t.first() + i].definition.packages.npm.is_none()
                    && p.tools[t.first() + i].definition.packages.pypi.is_none()
                {
                    tr(v, "安装说明", "Details")
                } else {
                    tr(v, "安装", "Install")
                },
                if comic { INK } else { GLASS_LINK },
            )
        } else if managed && state == "unknown" {
            (tr(v, "重新检查", "Retry"), accent)
        } else if state == "up-to-date" {
            (tr(v, "已是最新", "Current"), secondary)
        } else if state == "outdated" {
            (tr(v, "更新说明", "Details"), accent)
        } else {
            (tr(v, "详情", "Details"), secondary)
        };
        let (label, color) = if p.busy && (update || t.catalog || (!comic && state != "up-to-date"))
        {
            let current = matches!(&*p.progress.lock().unwrap_or_else(|e|e.into_inner()),Progress::Tool{name:active,..} if active==name);
            let busy_label = if current {
                tr(v, "进行中", "Running")
            } else {
                label
            };
            (
                busy_label,
                if comic {
                    INK
                } else if current {
                    accent
                } else {
                    secondary
                },
            )
        } else {
            (label, color)
        };
        if comic {
            text(detail, 273, y, 361, 51, color, DT_CENTER, label);
        } else {
            SelectObject(dc, detail);
            draw_text(dc, label, t.action_rect(i, v.dpi), v.ink(color), DT_CENTER);
        }
    }
    let y = t.foot() + 5;
    if p.busy {
        let label = match &*p.progress.lock().unwrap_or_else(|e| e.into_inner()) {
            Progress::Scan => tr(v, "正在检查工具版本…", "Checking tool versions…").to_owned(),
            Progress::Verify => {
                tr(v, "正在复查安装结果…", "Verifying installed versions…").to_owned()
            }
            Progress::Tool { name, install, .. } => {
                let action = if *install {
                    tr(v, "正在安装", "Installing")
                } else {
                    tr(v, "正在更新", "Updating")
                };
                format!("{action}  {name}")
            }
        };
        text(heading, 22, y, 362, 30, TITLE, DT_CENTER, &label);
        return;
    }
    let check = if t.catalog {
        tr(v, "重新扫描", "Rescan")
    } else {
        tr(v, "检查更新", "Check for updates")
    };
    text(
        heading,
        12,
        y,
        if t.bulk() { 187 } else { 372 },
        35,
        TITLE,
        DT_CENTER,
        check,
    );
    if t.bulk() {
        let label = format!("{}  ({})", tr(v, "全部更新", "Update all"), p.bulk_count());
        text(
            heading,
            197,
            y,
            372,
            35,
            if p.busy {
                secondary
            } else if comic {
                INK
            } else {
                accent
            },
            DT_CENTER,
            &label,
        );
    }
}

#[test]
fn tab_and_row_targets_follow_dpi_and_paging() {
    for factor in [2, 3, 4] {
        let dpi = (factor * 48) as u32;
        let mut t = Tools {
            panel: crate::cli::sample_panel(),
            ..Tools::default()
        };
        let click = |t: &mut Tools, x: i32, y: i32| {
            t.input(
                WM_LBUTTONUP,
                0,
                (((y * factor / 2) << 16) | (x * factor / 2)) as isize,
                dpi,
                scale(54, dpi),
            )
        };
        let h = t.layout(360 * factor / 2, dpi, scale(54, dpi));
        assert_eq!(click(&mut t, 175, 26), Some(Action::Tools));
        t.active = true;
        assert_eq!(click(&mut t, 300, 120), Some(Action::One(0)));
        assert_eq!(click(&mut t, 270, 120), None);
        assert_eq!(click(&mut t, 300, 107), None);
        assert_eq!(click(&mut t, 316, 70), None);
        let bottom = t.foot() + 15;
        assert_eq!(click(&mut t, 310, bottom), Some(Action::All));
        assert_eq!(click(&mut t, 90, bottom), Some(Action::Check));
        click(&mut t, 350, 70);
        assert_eq!(t.first(), 3);
        click(&mut t, 150, 70);
        assert_eq!(click(&mut t, 310, bottom), Some(Action::Check));
        assert_eq!(h, t.layout(360 * factor / 2, dpi, scale(54, dpi)));
        assert_eq!(click(&mut t, 300, 120), Some(Action::One(7)));
        t.panel.busy = true;
        assert_eq!(t.input(WM_KEYDOWN, 116, 0, dpi, 0), None);
        assert_eq!(click(&mut t, 300, 120), None);
        assert_eq!(click(&mut t, 61, 26), Some(Action::Quota));
    }
}

#[test]
fn progress_is_bounded_and_replaces_actions() {
    let mut t = Tools {
        active: true,
        panel: crate::cli::sample_panel(),
        ..Default::default()
    };
    t.layout(360, 96, 44);
    assert!(t.bulk());
    t.panel.busy = true;
    assert!(!t.bulk());
    for ms in 0..1800 {
        assert!((22..=282).contains(&indicator_x(ms)));
    }
    assert_eq!(indicator_x(0), indicator_x(1800));
    assert_ne!(indicator_x(0), indicator_x(900));
    assert_eq!(
        t.input(WM_LBUTTONUP, 0, ((325 << 16) | 300) as isize, 96, 44),
        None
    );
}
