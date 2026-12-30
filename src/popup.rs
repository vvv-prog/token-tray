use crate::config::{AppConfig, Lang, QuotaMode, Theme};
use crate::dpi::{monitor_dpi, scale, scale_f32, scale_f64, BASE_DPI};
use crate::model::{
    fmt_reset, fmt_reset_lang, is_low, localize_label, localize_note, localize_secondary,
    localize_value_text, ProviderSnapshot, ProviderStatus, QuotaLine,
};
use crate::tray::to_wide;
use std::ffi::c_void;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMWA_SYSTEMBACKDROP_TYPE, DWMWA_USE_IMMERSIVE_DARK_MODE,
    DWMWA_WINDOW_CORNER_PREFERENCE,
};
use windows_sys::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, CreateFontW,
    DeleteDC, DeleteObject, DrawTextW, EndPaint, FillRect, GdiFlush, GetStockObject,
    InvalidateRect, RoundRect, SelectObject, SetBkMode, SetDCBrushColor, SetDCPenColor,
    SetTextColor, SetViewportOrgEx, StretchDIBits, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DC_BRUSH,
    DC_PEN, DIB_RGB_COLORS, DT_CENTER, DT_END_ELLIPSIS, DT_LEFT, DT_NOPREFIX, DT_RIGHT,
    DT_SINGLELINE, DT_VCENTER, FW_BOLD, FW_NORMAL, HDC, PAINTSTRUCT, SRCCOPY, TRANSPARENT,
};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, GetClientRect, GetCursorPos, KillTimer,
    LoadCursorW, RegisterClassW, SetCursor, SetForegroundWindow, SetLayeredWindowAttributes,
    SetTimer, SetWindowPos, SetWindowTextW, ShowWindow, SystemParametersInfoW, HWND_TOPMOST,
    IDC_ARROW, LWA_ALPHA, SPI_GETWORKAREA, SWP_NOACTIVATE, SW_HIDE, SW_SHOW, WA_INACTIVE,
    WM_ACTIVATE, WM_CLOSE, WM_ERASEBKGND, WM_KEYDOWN, WM_MOUSEMOVE, WM_NCDESTROY, WM_PAINT,
    WM_SETCURSOR, WM_TIMER, WNDCLASSW, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};

const POPUP_WIDTH: i32 = 384;
const INSET: i32 = 12;
const LEFT: i32 = INSET + 16;
const RIGHT: i32 = POPUP_WIDTH - LEFT;
const EMPTY_H: i32 = 46;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Density {
    Normal,
    Compact,
    Dense,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct LayoutMetrics {
    header_h: i32,
    card_gap: i32,
    card_header_h: i32,
    card_bottom: i32,
    row_gap: i32,
    text_h: i32,
    bar_h: i32,
    title: i32,
    heading: i32,
    hero: i32,
    label: i32,
}

impl Density {
    fn for_snapshots(snaps: &[ProviderSnapshot]) -> Self {
        let rows = snaps.iter().map(|snap| snap.lines.len()).sum::<usize>();
        match (snaps.len(), rows) {
            (4.., _) | (_, 6..) => Self::Dense,
            (3, _) | (_, 4..=5) => Self::Compact,
            _ => Self::Normal,
        }
    }

    fn metrics(self, theme: Theme) -> LayoutMetrics {
        let (header_h, card_gap, card_header_h, card_bottom, row_gap, text_h, bar_h) = match self {
            Self::Normal => (54, 12, 38, 14, 12, 30, 5),
            Self::Compact => (44, 8, 30, 10, 8, 24, 4),
            Self::Dense => (38, 6, 26, 8, 6, 21, 4),
        };
        let (title, heading, hero, label) = match (theme, self) {
            (Theme::Glass | Theme::GlassLight, Self::Normal) => (18, 15, 22, 13),
            (Theme::Glass | Theme::GlassLight, Self::Compact) => (15, 14, 18, 12),
            (Theme::Glass | Theme::GlassLight, Self::Dense) => (14, 13, 16, 12),
            (Theme::PhantomComic, Self::Normal) => (21, 16, 21, 13),
            (Theme::PhantomComic, Self::Compact) => (17, 14, 17, 12),
            (Theme::PhantomComic, Self::Dense) => (16, 13, 16, 12),
        };
        LayoutMetrics {
            header_h,
            card_gap,
            card_header_h,
            card_bottom,
            row_gap,
            text_h,
            bar_h,
            title,
            heading,
            hero,
            label,
        }
    }
}

impl LayoutMetrics {
    fn scaled(self, dpi: u32) -> Self {
        if dpi == BASE_DPI {
            return self;
        }
        Self {
            header_h: scale(self.header_h, dpi),
            card_gap: scale(self.card_gap, dpi),
            card_header_h: scale(self.card_header_h, dpi),
            card_bottom: scale(self.card_bottom, dpi),
            row_gap: scale(self.row_gap, dpi),
            text_h: scale(self.text_h, dpi),
            bar_h: scale(self.bar_h, dpi).max(1),
            title: scale(self.title, dpi).max(1),
            heading: scale(self.heading, dpi).max(1),
            hero: scale(self.hero, dpi).max(1),
            label: scale(self.label, dpi).max(1),
        }
    }

    fn for_row(self, row: &Row, dpi: u32) -> Self {
        if row.wrapped {
            Self {
                text_h: scale(30, dpi),
                ..self
            }
        } else {
            self
        }
    }

    fn row_height(self, line: &QuotaLine, dpi: u32) -> i32 {
        if line.value_text.is_some() {
            self.text_h
        } else {
            self.text_h + scale(5, dpi) + self.bar_h
        }
    }

    fn card_height(self, snap: &ProviderSnapshot, rows: &[Row], dpi: u32) -> i32 {
        let body = if snap.lines.is_empty() {
            self.text_h
        } else {
            snap.lines
                .iter()
                .zip(rows)
                .map(|(line, row)| self.for_row(row, dpi).row_height(line, dpi))
                .sum::<i32>()
                + (snap.lines.len() as i32 - 1) * self.row_gap
        };
        self.card_header_h + body + self.card_bottom
    }

    // Scale the original 54px artwork and its text rectangles together.
    fn plate_y(self, y: i32) -> i32 {
        (y * self.header_h + 27) / 54
    }

    fn comic_bar(self, y: i32, line: &QuotaLine, dpi: u32) -> RECT {
        let bottom = y + self.row_height(line, dpi);
        let height = if self.bar_h == scale(5, dpi) {
            scale(7, dpi)
        } else {
            self.bar_h
        };
        rect(scale(LEFT, dpi), bottom - height, scale(RIGHT, dpi), height)
    }
}

// The KeyboardAndMouse feature is not enabled in this crate.
#[repr(C)]
struct TrackMouse {
    size: u32,
    flags: u32,
    hwnd: HWND,
    hover_time: u32,
}
#[link(name = "user32")]
extern "system" {
    fn TrackMouseEvent(event: *mut TrackMouse) -> i32;
}
const WM_MOUSELEAVE: u32 = 0x02A3;
const TME_LEAVE: u32 = 2;
const TIMER: usize = 1;

#[derive(Clone, Copy)]
struct Tween {
    start: Instant,
    ms: u64,
    from: f64,
    to: f64,
}

impl Tween {
    fn new(start: Instant, ms: u64, from: f64, to: f64) -> Self {
        Self {
            start,
            ms,
            from,
            to,
        }
    }

    fn progress(self, now: Instant) -> f64 {
        if self.ms == 0 {
            return 1.0;
        }
        (now.saturating_duration_since(self.start).as_secs_f64() * 1000.0 / self.ms as f64).min(1.0)
    }

    fn active(self, now: Instant) -> bool {
        self.from != self.to && self.progress(now) < 1.0
    }

    fn value(self, now: Instant) -> f64 {
        let t = self.progress(now);
        self.from + (self.to - self.from) * (1.0 - (1.0 - t).powi(4))
    }
}

struct Row {
    wrapped: bool,
    width: Tween,
    rise: Tween,
}

struct Card {
    entrance: Tween,
    snap: ProviderSnapshot,
    rows: Vec<Row>,
    top: i32,
    height: i32,
    hover: Tween,
}

#[derive(Clone, Copy, PartialEq)]
enum Phase {
    Hidden,
    Opening,
    Open,
    Closing,
}

mod marks;
mod tools;
use crate::cli::Action;
struct View {
    scroll: i32,
    max_scroll: i32,
    pointer: Option<(i32, i32)>,
    high_contrast: bool,
    reduced_motion: bool,
    tools: tools::Tools,
    star: bool,
    dpi: u32,
    metrics: LayoutMetrics,
    comic_buffer: std::cell::RefCell<Option<ComicBuffer>>,
    config: AppConfig,
    phase: Phase,
    alpha: Tween,
    offset: Tween,
    cards: Vec<Card>,
    x: i32,
    y: i32,
    height: i32,
    tracking: bool,
    ticking: bool,
}

impl View {
    fn new(config: AppConfig) -> Self {
        let zero = Tween::new(Instant::now(), 1, 0.0, 0.0);
        Self {
            scroll: 0,
            max_scroll: 0,
            pointer: None,
            high_contrast: false,
            reduced_motion: false,
            tools: tools::Tools::default(),
            star: false,
            dpi: BASE_DPI,
            metrics: Density::Normal.metrics(config.theme),
            comic_buffer: std::cell::RefCell::new(None),
            config,
            phase: Phase::Hidden,
            alpha: zero,
            offset: zero,
            cards: Vec::new(),
            x: 0,
            y: 0,
            height: 0,
            tracking: false,
            ticking: false,
        }
    }

    unsafe fn read_preferences(&mut self) {
        use windows_sys::Win32::UI::{
            Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW},
            WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SPI_GETHIGHCONTRAST},
        };
        let mut hc: HIGHCONTRASTW = std::mem::zeroed();
        hc.cbSize = std::mem::size_of::<HIGHCONTRASTW>() as u32;
        let mut animate = 1i32;
        let glass = self.config.theme != Theme::PhantomComic;
        self.high_contrast = glass
            && SystemParametersInfoW(
                SPI_GETHIGHCONTRAST,
                hc.cbSize,
                (&mut hc as *mut HIGHCONTRASTW).cast(),
                0,
            ) != 0
            && hc.dwFlags & HCF_HIGHCONTRASTON != 0;
        self.reduced_motion = glass
            && SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut animate as *mut i32).cast(),
                0,
            ) != 0
            && animate == 0;
    }

    fn ink(&self, color: u32) -> u32 {
        use windows_sys::Win32::Graphics::Gdi::{
            GetSysColor, COLOR_GRAYTEXT, COLOR_WINDOW, COLOR_WINDOWTEXT,
        };
        if !self.high_contrast {
            return tone(self.config.theme, color);
        }
        let index = match color {
            GLASS_ROW | GLASS_BG | GLASS_ACTION | GLASS_INSTALL | GLASS_BUTTON | GLASS_FILTER
            | HOVER => COLOR_WINDOW,
            TRACK => COLOR_GRAYTEXT,
            _ => COLOR_WINDOWTEXT,
        };
        unsafe { GetSysColor(index) }
    }

    fn star_height(&self) -> i32 {
        if self.star && !self.tools.active {
            scale(36, self.dpi)
        } else {
            0
        }
    }
    fn width(&self) -> i32 {
        scale(POPUP_WIDTH, self.dpi)
    }

    fn position(&self, now: Instant) -> (f64, f64) {
        if self.phase == Phase::Closing {
            let t = self.alpha.progress(now).powi(2);
            (
                self.alpha.from * (1.0 - t),
                self.offset.from + (self.offset.to - self.offset.from) * t,
            )
        } else {
            (self.alpha.value(now), self.offset.value(now))
        }
    }

    fn update(&mut self, snaps: Vec<ProviderSnapshot>, work: RECT, now: Instant) {
        let comic = self.config.theme == Theme::PhantomComic;
        let dpi = self.dpi;
        let m = Density::for_snapshots(&snaps)
            .metrics(self.config.theme)
            .scaled(dpi);
        self.metrics = m;
        let mut top = m.header_h;
        let mut delay = 0;
        let mut cards = Vec::new();
        for snap in snaps {
            let old = self.cards.iter().find(|c| c.snap.id == snap.id);
            let arrival = now + Duration::from_millis(cards.len() as u64 * 35);
            let entrance = old.map_or_else(
                || Tween::new(arrival, 180, if comic { 1.0 } else { 0.0 }, 0.0),
                |c| c.entrance,
            );
            let mut rows = Vec::new();
            for line in &snap.lines {
                let target =
                    if line.value_text.is_some() || !(0.0..=100.).contains(&line.remaining_pct) {
                        0.0
                    } else {
                        self.config.quota_mode.percent(line.remaining_pct)
                    };
                let previous = old.and_then(|c| {
                    c.snap
                        .lines
                        .iter()
                        .zip(&c.rows)
                        .find(|(l, _)| {
                            l.label == line.label
                                && l.value_text.is_some() == line.value_text.is_some()
                        })
                        .map(|(_, row)| row)
                });
                let row = if let Some(prev) = previous {
                    let width = if target == prev.width.to {
                        prev.width
                    } else {
                        Tween::new(
                            now,
                            if comic { 280 } else { 260 },
                            prev.width.value(now),
                            target,
                        )
                    };
                    Row {
                        wrapped: false,
                        width,
                        rise: prev.rise,
                    }
                } else if comic {
                    let start = if old.is_some() { now } else { arrival };
                    Row {
                        wrapped: false,
                        width: Tween::new(start, 280, 0.0, target),
                        rise: Tween::new(start, 0, 0.0, 0.0),
                    }
                } else {
                    let start = now + Duration::from_millis(delay);
                    delay += 45;
                    Row {
                        wrapped: false,
                        width: Tween::new(start, 320, target * 0.12, target),
                        rise: Tween::new(start, 320, 4.0, 0.0),
                    }
                };
                rows.push(row);
            }
            let hover = old.map_or(Tween::new(now, 1, 0.0, 0.0), |c| c.hover);
            cards.push(Card {
                entrance,
                snap,
                rows,
                top: 0,
                height: 0,
                hover,
            });
        }
        measure_captions(&mut cards, self.config, m, dpi);
        for card in &mut cards {
            card.top = top;
            card.height = m.card_height(&card.snap, &card.rows, dpi);
            top += card.height + m.card_gap;
        }
        let inset = scale(INSET, dpi);
        let width = self.width();
        let margin = scale(10, dpi);
        self.height = if cards.is_empty() {
            m.header_h + scale(EMPTY_H, dpi)
        } else {
            top - m.card_gap
        } + inset;
        // Both tabs use the quota layout as their shared window bounds.
        self.height += self.star_height();
        let content = self.height;
        if !comic {
            self.height = self
                .height
                .min((work.bottom - work.top - 2 * margin).max(0));
        }
        self.height = self.tools.layout(self.height, dpi, m.header_h);
        self.max_scroll = (content - self.height).max(0);
        self.scroll = self.scroll.min(self.max_scroll);
        self.cards = cards;
        if let Some((x, y)) = self.pointer {
            self.hover(x, y, now);
        }
        self.x = (work.right - width - margin).max(work.left);
        self.y = (work.bottom - self.height - margin).max(work.top);
    }

    fn scroll_input(&mut self, msg: u32, key: WPARAM) -> bool {
        if self.tools.active || self.max_scroll == 0 {
            return false;
        }
        let step = scale(48, self.dpi);
        let delta = match (msg, key) {
            (WM_KEYDOWN, 38) => -step,
            (WM_KEYDOWN, 40) => step,
            (WM_KEYDOWN, 33) => self.metrics.header_h - self.height,
            (WM_KEYDOWN, 34) => self.height - self.metrics.header_h,
            (windows_sys::Win32::UI::WindowsAndMessaging::WM_MOUSEWHEEL, _) => {
                -((key >> 16) as i16 as i32) * step / 120
            }
            _ => return false,
        };
        self.scroll = (self.scroll + delta).clamp(0, self.max_scroll);
        if let Some((x, y)) = self.pointer {
            self.hover(x, y, Instant::now());
        }
        true
    }

    fn card_at(&self, x: i32, y: i32) -> Option<usize> {
        if self.tools.active || y < self.metrics.header_h || y >= self.height {
            return None;
        }
        let inset = scale(INSET, self.dpi);
        if !(inset..self.width() - inset).contains(&x) {
            return None;
        }
        let y = y + self.scroll;
        self.cards
            .iter()
            .position(|card| (card.top..card.top + card.height).contains(&y))
    }

    fn hover(&mut self, x: i32, y: i32, now: Instant) -> bool {
        let pointer = (x >= 0 && y >= 0).then_some((x, y));
        let mut changed = self.tools.active
            && self.config.theme != Theme::PhantomComic
            && self.tools.hover_target(self.pointer, self.dpi)
                != self.tools.hover_target(pointer, self.dpi);
        self.pointer = pointer;
        let hit = self.card_at(x, y);
        for (index, card) in self.cards.iter_mut().enumerate() {
            let target = if hit == Some(index) { 1.0 } else { 0.0 };
            if card.hover.to != target {
                card.hover = Tween::new(now, 120, card.hover.value(now), target);
                changed = true;
            }
        }
        changed
    }

    fn finish_transitions(&mut self) {
        self.alpha.ms = 0;
        self.offset.ms = 0;
        for card in &mut self.cards {
            card.entrance.ms = 0;
            card.hover.ms = 0;
            for row in &mut card.rows {
                row.width.ms = 0;
                row.rise.ms = 0;
            }
        }
    }

    fn content_active(&self, now: Instant) -> bool {
        self.cards.iter().any(|c| {
            c.entrance.active(now)
                || c.hover.active(now)
                || c.rows
                    .iter()
                    .any(|r| r.width.active(now) || r.rise.active(now))
        })
    }
}

pub struct PopupWindow {
    config: Arc<Mutex<AppConfig>>,
    hwnd: HWND,
    state: Arc<Mutex<Vec<ProviderSnapshot>>>,
}

impl PopupWindow {
    pub fn ready(&self) -> bool {
        !self.hwnd.is_null()
    }

    pub fn new(state: Arc<Mutex<Vec<ProviderSnapshot>>>, config: Arc<Mutex<AppConfig>>) -> Self {
        let initial = *config.lock().unwrap_or_else(|e| e.into_inner());
        let class_name = to_wide("TokenTrayPopupClass");
        unsafe {
            let hinst = GetModuleHandleW(std::ptr::null());
            let wc = WNDCLASSW {
                style: 0,
                lpfnWndProc: Some(popup_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: crate::tray::app_icon(hinst),
                hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW),
                hbrBackground: std::ptr::null_mut(),
                lpszMenuName: std::ptr::null(),
                lpszClassName: class_name.as_ptr(),
            };
            RegisterClassW(&wc);

            let hwnd = CreateWindowExW(
                WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED,
                class_name.as_ptr(),
                to_wide(window_title(initial)).as_ptr(),
                WS_POPUP,
                0,
                0,
                POPUP_WIDTH,
                140,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                hinst,
                std::ptr::null(),
            );

            if hwnd.is_null() {
                return Self {
                    hwnd,
                    state,
                    config,
                };
            }
            VIEWS.with(|views| {
                views
                    .borrow_mut()
                    .insert(hwnd, Rc::new(RefCell::new(View::new(initial))))
            });
            SetLayeredWindowAttributes(hwnd, 0, 0, LWA_ALPHA);
            let dark: i32 = (initial.theme != Theme::GlassLight) as i32;
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &dark as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let corner: i32 = 2; // DWMWCP_ROUND
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                &corner as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );
            let backdrop: i32 = 3; // DWMSBT_TRANSIENTWINDOW (Acrylic on Win11 22H2+)
            let _ = DwmSetWindowAttribute(
                hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE as u32,
                &backdrop as *const i32 as *const c_void,
                std::mem::size_of::<i32>() as u32,
            );

            Self {
                hwnd,
                state,
                config,
            }
        }
    }

    pub fn apply_config(&self) {
        let config = *self.config.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let Some(cell) = lookup(self.hwnd) else {
                return;
            };
            let Ok(mut view) = cell.try_borrow_mut() else {
                return;
            };
            let theme_changed = view.config.theme != config.theme;
            view.config = config;
            let replay = matches!(view.phase, Phase::Opening | Phase::Open);
            drop(view);
            let dark = (config.theme != Theme::GlassLight) as i32;
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                &dark as *const i32 as *const c_void,
                4,
            );
            SetWindowTextW(self.hwnd, to_wide(window_title(config)).as_ptr());
            if replay {
                self.present(if theme_changed {
                    Presentation::Replay
                } else {
                    Presentation::Refresh
                });
            }
        }
    }

    pub fn cli_view(&self, action: Action, panel: crate::cli::Panel) {
        let Some(cell) = lookup(self.hwnd) else {
            return;
        };
        let Ok(mut view) = cell.try_borrow_mut() else {
            return;
        };
        if !matches!(action, Action::Tick | Action::Finish) {
            view.tools.active = action != Action::Quota;
        }
        view.tools.panel = panel;
        let activate = !matches!(action, Action::Tick | Action::Finish);
        drop(view);
        if activate {
            self.show_details()
        } else {
            self.refresh_if_visible()
        }
    }

    pub fn show_details(&self) {
        unsafe {
            self.present(Presentation::Activate);
        }
    }

    pub fn toggle(&self) {
        unsafe {
            if visible(self.hwnd) {
                close(self.hwnd);
            } else {
                if let Some(cell) = lookup(self.hwnd) {
                    if let Ok(mut v) = cell.try_borrow_mut() {
                        v.star = crate::star::on_open(!v.tools.active);
                    }
                }
                self.show_details();
            }
        }
    }

    pub fn refresh_if_visible(&self) {
        unsafe {
            if visible(self.hwnd) {
                self.present(Presentation::Refresh);
            }
        }
    }

    unsafe fn present(&self, mode: Presentation) {
        let snaps = self.state.lock().unwrap_or_else(|e| e.into_inner()).clone();
        let mut work = RECT {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1040,
        };
        let mut pt = POINT { x: 0, y: 0 };
        let monitor = if mode == Presentation::Activate && GetCursorPos(&mut pt) != 0 {
            MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST)
        };
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(monitor, &mut info) != 0 {
            work = info.rcWork;
        } else {
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut work as *mut RECT as *mut c_void, 0);
        }
        let dpi = monitor_dpi(monitor, self.hwnd);
        let now = Instant::now();
        let Some(cell) = lookup(self.hwnd) else {
            return;
        };
        let Ok(mut view) = cell.try_borrow_mut() else {
            return;
        };
        if view.dpi != dpi {
            view.dpi = dpi;
            view.comic_buffer.borrow_mut().take();
        }
        view.read_preferences();
        if mode == Presentation::Replay {
            view.pointer = None;
            view.cards.clear();
        }
        if mode != Presentation::Refresh {
            let (alpha, offset) = if mode == Presentation::Replay || view.phase == Phase::Hidden {
                (0.0, scale_f64(12.0, dpi))
            } else {
                view.position(now)
            };
            view.phase = Phase::Opening;
            let (ms, opacity) = match view.config.theme {
                Theme::Glass | Theme::GlassLight => (220, 255.0),
                Theme::PhantomComic => (180, 238.0),
            };
            view.alpha = Tween::new(now, ms, alpha, opacity);
            view.offset = Tween::new(now, ms, offset, 0.0);
        }
        view.update(snaps, work, now);
        drop(view);
        frame(self.hwnd, now, true);
        if mode == Presentation::Activate {
            ShowWindow(self.hwnd, SW_SHOW);
            SetForegroundWindow(self.hwnd);
        }
    }
}

#[derive(PartialEq)]
enum Presentation {
    Activate,
    Replay,
    Refresh,
}

impl Drop for PopupWindow {
    fn drop(&mut self) {
        unsafe {
            if lookup(self.hwnd).is_some() {
                DestroyWindow(self.hwnd);
            }
        }
    }
}

// Nested dispatch can destroy the window. Each handler holds its own strong reference.
thread_local! {
    static VIEWS: RefCell<HashMap<HWND, Rc<RefCell<View>>>> = RefCell::new(HashMap::new());
}
fn lookup(hwnd: HWND) -> Option<Rc<RefCell<View>>> {
    VIEWS.with(|views| views.borrow().get(&hwnd).cloned())
}
fn visible(hwnd: HWND) -> bool {
    lookup(hwnd).is_some_and(|cell| {
        cell.try_borrow()
            .is_ok_and(|view| matches!(view.phase, Phase::Opening | Phase::Open))
    })
}

unsafe fn close(hwnd: HWND) {
    let Some(cell) = lookup(hwnd) else {
        return;
    };
    let Ok(mut view) = cell.try_borrow_mut() else {
        return;
    };
    if !matches!(view.phase, Phase::Opening | Phase::Open) {
        return;
    }
    let now = Instant::now();
    let (alpha, offset) = view.position(now);
    view.phase = Phase::Closing;
    let ms = if view.config.theme == Theme::PhantomComic {
        110
    } else {
        130
    };
    view.alpha = Tween::new(now, ms, alpha, 0.0);
    view.offset = Tween::new(now, ms, offset, offset + scale_f64(8.0, view.dpi));
    drop(view);
    frame(hwnd, now, false);
}

// Release the View borrow before window operations that can dispatch messages synchronously.
unsafe fn frame(hwnd: HWND, now: Instant, layout: bool) {
    let Some(cell) = lookup(hwnd) else {
        return;
    };
    let Ok(mut view) = cell.try_borrow_mut() else {
        return;
    };
    if view.phase == Phase::Hidden {
        return;
    }
    if view.reduced_motion {
        view.finish_transitions();
    }
    let moving = view.phase != Phase::Open;
    let (alpha, offset) = view.position(now);
    let (x, y, width, height) = (
        view.x,
        view.y + offset.round() as i32,
        view.width(),
        view.height,
    );
    if moving && view.alpha.progress(now) >= 1.0 {
        if view.phase == Phase::Closing {
            view.phase = Phase::Hidden;
            view.star = false;
            view.cards.clear();
            view.tracking = false;
            view.pointer = None;
            view.scroll = 0;
        } else {
            view.phase = Phase::Open;
        }
    }
    let hide = view.phase == Phase::Hidden;
    let animating_cli = !view.reduced_motion && view.tools.active && view.tools.panel.busy;
    let active = !hide && (view.phase != Phase::Open || view.content_active(now) || animating_cli);
    if active && !view.ticking {
        view.ticking = SetTimer(hwnd, TIMER, if animating_cli { 33 } else { 16 }, None) != 0;
        if !view.ticking {
            if animating_cli && view.phase == Phase::Open && !view.content_active(now) {
                drop(view);
                InvalidateRect(hwnd, std::ptr::null(), 0);
                return;
            }
            // If timer allocation fails, complete the transition synchronously.
            view.finish_transitions();
            drop(view);
            frame(hwnd, now, true);
            return;
        }
    } else if !active && view.ticking {
        KillTimer(hwnd, TIMER);
        view.ticking = false;
    }
    drop(view);
    if moving || layout {
        SetLayeredWindowAttributes(hwnd, 0, alpha.round() as u8, LWA_ALPHA);
        SetWindowPos(hwnd, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE);
    }
    if hide {
        ShowWindow(hwnd, SW_HIDE);
    } else {
        InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

unsafe extern "system" fn popup_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_ERASEBKGND => 1,
        windows_sys::Win32::UI::WindowsAndMessaging::WM_LBUTTONUP
        | windows_sys::Win32::UI::WindowsAndMessaging::WM_MOUSEWHEEL
        | WM_KEYDOWN
            if wparam != 0x1b =>
        {
            if let Some(cell) = lookup(hwnd) {
                let action = {
                    let Ok(mut view) = cell.try_borrow_mut() else {
                        return 0;
                    };
                    let dpi = view.dpi;
                    let h = view.metrics.header_h;
                    if msg == windows_sys::Win32::UI::WindowsAndMessaging::WM_LBUTTONUP
                        && view.star_height() > 0
                    {
                        let x = lparam as i16 as i32;
                        let y = (lparam >> 16) as i16 as i32;
                        if y >= view.height - view.star_height() && y < view.height {
                            if x >= scale(190, dpi) && x < view.width() {
                                let open = x < scale(344, dpi);
                                view.star = false;
                                drop(view);
                                crate::refresh_popup();
                                crate::star::dismiss(open);
                            }
                            return 0;
                        }
                    }
                    if view.scroll_input(msg, wparam) {
                        drop(view);
                        frame(hwnd, Instant::now(), false);
                        return 0;
                    }
                    view.tools.input(msg, wparam, lparam, dpi, h)
                };
                if let Some(action) = action {
                    crate::cli_action(action)
                } else {
                    InvalidateRect(hwnd, std::ptr::null(), 0);
                }
            }
            0
        }
        WM_SETCURSOR => {
            SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_ARROW));
            1
        }

        WM_ACTIVATE if (wparam & 0xffff) as u32 == WA_INACTIVE => {
            close(hwnd);
            0
        }
        WM_KEYDOWN if wparam == 0x1b => {
            close(hwnd);
            0
        }
        WM_TIMER if wparam == TIMER => {
            frame(hwnd, Instant::now(), false);
            0
        }
        WM_MOUSEMOVE | WM_MOUSELEAVE => {
            let Some(cell) = lookup(hwnd) else {
                return 0;
            };
            let Ok(mut view) = cell.try_borrow_mut() else {
                return 0;
            };
            let (x, y) = if msg == WM_MOUSELEAVE {
                view.tracking = false;
                (-1, -1)
            } else {
                if !view.tracking {
                    let mut event = TrackMouse {
                        size: std::mem::size_of::<TrackMouse>() as u32,
                        flags: TME_LEAVE,
                        hwnd,
                        hover_time: 0,
                    };
                    view.tracking = TrackMouseEvent(&mut event) != 0;
                }
                (lparam as i16 as i32, (lparam >> 16) as i16 as i32)
            };
            let now = Instant::now();
            if view.hover(x, y, now) {
                drop(view);
                frame(hwnd, now, false);
            }
            0
        }
        WM_CLOSE => {
            close(hwnd);
            0
        }
        WM_NCDESTROY => {
            VIEWS.with(|views| views.borrow_mut().remove(&hwnd));
            DefWindowProcW(hwnd, msg, wparam, lparam)
        }
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut client = std::mem::zeroed();
            if !hdc.is_null() && GetClientRect(hwnd, &mut client) != 0 {
                if let Some(cell) = lookup(hwnd) {
                    if let Ok(view) = cell.try_borrow_mut() {
                        paint_card(hdc, &client, &view);
                        if view.star_height() > 0 {
                            draw_star(hdc, &view);
                        }
                    }
                }
            }
            EndPaint(hwnd, &ps);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}
const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    (r as u32) | ((g as u32) << 8) | ((b as u32) << 16)
}

fn quota_color(remaining: f64, fresh: bool) -> u32 {
    if !fresh || !(0.0..=100.).contains(&remaining) {
        MUTED
    } else if remaining < 5. {
        CORAL
    } else if is_low(remaining) {
        APRICOT
    } else {
        EMERALD
    }
}

fn panel_pct(mode: QuotaMode, remaining: f64) -> String {
    if !(0.0..=100.).contains(&remaining) {
        return "—".into();
    }
    if remaining < 5. && (remaining * 10.).round() == 50. {
        return if mode == QuotaMode::Used {
            ">95%"
        } else {
            "<5%"
        }
        .into();
    }
    mode.format_pct(remaining)
}

unsafe fn make_font(lang: Lang, height: i32, weight: i32) -> *mut c_void {
    let face = to_wide(match lang {
        Lang::Zh => "Microsoft YaHei UI",
        Lang::Hant => "Microsoft JhengHei UI",
        Lang::Ja => "Yu Gothic UI",
        Lang::Ko => "Malgun Gothic",
        _ => "Segoe UI",
    });
    CreateFontW(
        height,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1, // DEFAULT_CHARSET
        0,
        0,
        5, // CLEARTYPE_QUALITY
        0,
        face.as_ptr(),
    )
}

const TITLE: u32 = rgb(246, 249, 255);
const BODY: u32 = rgb(186, 194, 207);
const MUTED: u32 = rgb(146, 157, 175);
const EMERALD: u32 = rgb(52, 211, 153);

const APRICOT: u32 = rgb(255, 185, 136);
const CORAL: u32 = rgb(255, 116, 114);

const CREDIT: u32 = rgb(85, 212, 242);
const GLASS_BG: u32 = rgb(14, 16, 21);
const GLASS_ROW: u32 = rgb(23, 27, 36);
const GLASS_FILTER: u32 = rgb(42, 49, 61);
const GLASS_BUTTON: u32 = rgb(36, 43, 55);
const GLASS_ACTION: u32 = rgb(25, 65, 59);
const GLASS_INSTALL: u32 = rgb(36, 50, 71);
const GLASS_LINK: u32 = rgb(150, 204, 255);
const HOVER: u32 = rgb(32, 70, 71);
const TRACK: u32 = rgb(175, 201, 234);
const FILL: u32 = rgb(114, 239, 206);

fn mix(bg: u32, fg: u32, amount: f64) -> u32 {
    let channel = |shift: u32| {
        let a = ((bg >> shift) & 255) as f64;
        let b = ((fg >> shift) & 255) as f64;
        (a + (b - a) * amount).round() as u8
    };
    rgb(channel(0), channel(8), channel(16))
}

// Keep the comic palette intact. GDI composites each surface over an opaque panel.
fn tone(theme: Theme, color: u32) -> u32 {
    if theme == Theme::PhantomComic {
        return color;
    }
    let light = theme == Theme::GlassLight;
    let pair = |dark, day| if light { day } else { dark };
    let bg = pair(rgb(16, 30, 54), rgb(244, 248, 252));
    match color {
        GLASS_BG => bg,
        GLASS_ROW => mix(bg, pair(rgb(38, 55, 82), rgb(255, 255, 255)), 0.64),
        HOVER => mix(bg, pair(HOVER, rgb(217, 244, 236)), 0.88),
        TRACK => pair(TRACK, rgb(98, 120, 147)),
        GLASS_BUTTON => pair(rgb(42, 62, 89), rgb(225, 235, 245)),
        GLASS_FILTER | GLASS_ACTION | GLASS_INSTALL => pair(rgb(28, 76, 76), rgb(205, 241, 231)),
        EMERALD | GLASS_LINK => pair(FILL, rgb(0, 98, 79)),
        FILL | CREDIT => pair(FILL, rgb(0, 133, 105)),
        TITLE => pair(rgb(244, 248, 255), rgb(20, 36, 59)),
        BODY | MUTED => pair(rgb(183, 198, 220), rgb(73, 92, 112)),
        APRICOT => pair(rgb(255, 181, 110), rgb(164, 75, 0)),
        CORAL => pair(rgb(255, 129, 138), rgb(180, 35, 53)),
        _ => color,
    }
}

#[test]
fn glass_text_contrast() {
    fn luminance(c: u32) -> f64 {
        let channel = |shift: u32| {
            let x = ((c >> shift) & 255) as f64 / 255.;
            if x <= 0.04045 {
                x / 12.92
            } else {
                ((x + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * channel(0) + 0.7152 * channel(8) + 0.0722 * channel(16)
    }
    for theme in [Theme::Glass, Theme::GlassLight] {
        for (fg, bg) in [
            (CORAL, HOVER),
            (APRICOT, HOVER),
            (MUTED, HOVER),
            (CORAL, GLASS_ROW),
            (MUTED, GLASS_BUTTON),
            (TITLE, GLASS_FILTER),
            (TITLE, GLASS_BUTTON),
            (BODY, GLASS_ROW),
            (MUTED, GLASS_BG),
            (MUTED, GLASS_ACTION),
            (APRICOT, GLASS_ROW),
            (EMERALD, GLASS_ACTION),
            (GLASS_LINK, GLASS_INSTALL),
        ] {
            let a = luminance(tone(theme, bg)) + 0.05;
            let b = luminance(tone(theme, fg)) + 0.05;
            let ratio = a.max(b) / a.min(b);
            assert!(ratio >= 4.5, "{fg:x} against {bg:x}: {ratio}");
        }
    }
}

fn rect(left: i32, top: i32, right: i32, height: i32) -> RECT {
    RECT {
        left,
        top,
        right,
        bottom: top + height,
    }
}

unsafe fn draw_text(hdc: HDC, text: &str, mut bounds: RECT, color: u32, align: u32) {
    SetTextColor(hdc, color);
    let wide = to_wide(text);
    DrawTextW(
        hdc,
        wide.as_ptr(),
        (wide.len() - 1) as i32,
        &mut bounds,
        DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align,
    );
}

// The stock DC pen is a one-pixel cosmetic pen. Match it to the fill for solid pills.
unsafe fn rounded(hdc: HDC, bounds: RECT, diameter: i32, fill: u32) {
    SetDCBrushColor(hdc, fill);
    SetDCPenColor(hdc, fill);
    RoundRect(
        hdc,
        bounds.left,
        bounds.top,
        bounds.right,
        bounds.bottom,
        diameter,
        diameter,
    );
}

unsafe fn draw_star(dc: HDC, v: &View) {
    let s = |x| scale(x, v.dpi);
    let h = v.star_height();
    let y = v.height - h;
    let lang = v.config.lang;
    let font = make_font(lang, -s(13), FW_NORMAL as i32);
    let old = SelectObject(dc, font);
    SetBkMode(dc, TRANSPARENT as i32);
    SetDCBrushColor(dc, v.ink(GLASS_BG));
    FillRect(dc, &rect(0, y, v.width(), h), GetStockObject(DC_BRUSH));
    SetDCBrushColor(dc, v.ink(GLASS_FILTER));
    FillRect(dc, &rect(s(14), y, s(370), 1), GetStockObject(DC_BRUSH));
    draw_text(
        dc,
        lang.pair("TokenTray 对你有帮助吗？", "Enjoying TokenTray?"),
        rect(s(16), y, s(190), h),
        v.ink(MUTED),
        DT_LEFT,
    );
    let link = format!("☆ {} ↗", lang.pair("在 GitHub 点个 Star", "Star on GitHub"));
    draw_text(
        dc,
        &link,
        rect(s(190), y, s(344), h),
        v.ink(GLASS_LINK),
        DT_CENTER,
    );
    draw_text(
        dc,
        "×",
        rect(s(344), y, v.width(), h),
        v.ink(MUTED),
        DT_CENTER,
    );
    SelectObject(dc, old);
    DeleteObject(font);
}
unsafe fn paint_card(target: HDC, client: &RECT, view: &View) {
    // A partial invalidation still needs the same layout origin as a full repaint.
    let (w, h) = (client.right, client.bottom);
    if w <= 0 || h <= 0 {
        return;
    }
    if view.config.theme == Theme::PhantomComic {
        return paint_comic(target, w, h, view);
    }
    let dc = CreateCompatibleDC(target);
    if !dc.is_null() {
        let bitmap = CreateCompatibleBitmap(target, w, h);
        if !bitmap.is_null() {
            let previous = SelectObject(dc, bitmap);
            if !previous.is_null() {
                draw_glass_content(dc, client, view);
                let copied = BitBlt(target, 0, 0, w, h, dc, 0, 0, SRCCOPY);
                SelectObject(dc, previous);
                DeleteObject(bitmap);
                DeleteDC(dc);
                if copied == 0 {
                    draw_glass_content(target, client, view);
                }
                return;
            }
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
    }
    // Keep the flyout usable under GDI resource pressure.
    draw_glass_content(target, client, view);
}

unsafe fn draw_glass_content(hdc: HDC, client: &RECT, view: &View) {
    let brush = GetStockObject(DC_BRUSH);
    let old_brush = SelectObject(hdc, brush);
    let old_pen = SelectObject(hdc, GetStockObject(DC_PEN));

    SetBkMode(hdc, TRANSPARENT as i32);
    if view.tools.active {
        tools::draw_body(hdc, view);
    } else {
        draw_glass(hdc, client, view);
    }
    SelectObject(hdc, old_pen);
    SelectObject(hdc, old_brush);
}

unsafe fn draw_glass(hdc: HDC, client: &RECT, view: &View) {
    let ink = |c| view.ink(c);
    let cards = &view.cards;
    let m = view.metrics;
    let lang = view.config.lang;
    let dpi = view.dpi;
    let s = |v: i32| scale(v, dpi);
    let left = s(LEFT);
    let right = s(RIGHT);
    let inset = s(INSET);
    let popup_w = s(POPUP_WIDTH);
    SetDCBrushColor(hdc, ink(GLASS_BG));
    FillRect(hdc, client, GetStockObject(DC_BRUSH));

    let title = make_font(lang, -m.title, FW_BOLD as i32);
    let heading = make_font(lang, -m.heading, FW_BOLD as i32);
    let hero = make_font(lang, -m.hero, FW_BOLD as i32);
    let label = make_font(lang, -m.label, FW_NORMAL as i32);
    let detail = make_font(lang, -s(12).max(1), FW_NORMAL as i32);
    let old_font = SelectObject(hdc, title);
    if old_font.is_null() {
        for font in [title, heading, hero, label, detail] {
            if !font.is_null() {
                DeleteObject(font);
            }
        }
        return;
    }
    tools::header(hdc, view, title, detail);
    SelectObject(hdc, detail);
    if cards.is_empty() {
        draw_text(
            hdc,
            no_data(lang),
            rect(left, m.header_h, right, s(EMPTY_H)),
            ink(MUTED),
            DT_CENTER,
        );
    }
    use windows_sys::Win32::Graphics::Gdi::{IntersectClipRect, RestoreDC, SaveDC};
    let saved = SaveDC(hdc);
    IntersectClipRect(
        hdc,
        0,
        m.header_h,
        popup_w,
        view.height - view.star_height(),
    );
    if view.max_scroll > 0 {
        let viewport = view.height - m.header_h - view.star_height();
        let thumb = viewport * viewport / (viewport + view.max_scroll);
        let offset = (viewport - thumb) * view.scroll / view.max_scroll;
        rounded(
            hdc,
            rect(popup_w - s(7), m.header_h + offset, popup_w - s(4), thumb),
            s(3),
            ink(MUTED),
        );
    }
    let now = Instant::now();
    for card in cards {
        let snap = &card.snap;
        let top = card.top - view.scroll;
        if top + card.height <= m.header_h || top >= view.height {
            continue;
        }
        let surface = mix(ink(GLASS_ROW), ink(HOVER), card.hover.value(now));
        let fresh = snap.status == ProviderStatus::Ok;
        rounded(
            hdc,
            rect(inset, top, popup_w - inset, card.height),
            s(24),
            surface,
        );
        let status = match snap.status {
            ProviderStatus::Ok => ink(FILL),
            ProviderStatus::Stale => ink(MUTED),
            ProviderStatus::NeedsAuth | ProviderStatus::Error => ink(CORAL),
        };
        let dot = s(6);
        let center = top + m.card_header_h / 2 + s(2);
        marks::draw(hdc, snap.id, left, center, s(16), status, surface);
        SelectObject(hdc, heading);
        draw_text(
            hdc,
            snap.display_name(lang),
            rect(s(LEFT + 22), top + s(2), s(LEFT + 134), m.card_header_h),
            ink(TITLE),
            DT_LEFT,
        );
        SelectObject(hdc, detail);
        draw_text(
            hdc,
            &card_note(snap, lang),
            rect(s(LEFT + 138), top + s(2), right, m.card_header_h),
            ink(MUTED),
            DT_RIGHT,
        );
        let mut base = top + m.card_header_h;
        if snap.lines.is_empty() {
            draw_text(
                hdc,
                no_data(lang),
                rect(left, base, right, m.text_h),
                ink(MUTED),
                DT_LEFT,
            );
        }
        for (line, row) in snap.lines.iter().zip(&card.rows) {
            let m = m.for_row(row, dpi);
            let y = base + scale_f64(row.rise.value(now), dpi).round() as i32;
            base += m.row_height(line, dpi) + m.row_gap;
            draw_caption(
                hdc,
                line,
                view,
                m,
                dpi,
                y,
                (label, detail),
                snap.status == ProviderStatus::Ok,
            );
            if let Some(value) = &line.value_text {
                let value = localize_value_text(value, lang);
                SelectObject(hdc, hero);
                draw_text(
                    hdc,
                    &value,
                    rect(s(LEFT + 84), y, s(RIGHT - 14), m.text_h),
                    ink(if !fresh {
                        MUTED
                    } else if line.low_balance() {
                        CORAL
                    } else {
                        TITLE
                    }),
                    DT_RIGHT,
                );
                rounded(
                    hdc,
                    rect(right - dot, y + m.text_h / 2 - dot / 2, right, dot),
                    dot,
                    ink(if !fresh {
                        MUTED
                    } else if line.low_balance() {
                        CORAL
                    } else {
                        CREDIT
                    }),
                );
                continue;
            }
            SelectObject(hdc, hero);
            let risk = quota_color(line.remaining_pct, fresh);
            let reading = panel_pct(view.config.quota_mode, line.remaining_pct);
            let mark_end = right - text_width(hdc, &reading) - s(5);
            draw_text(
                hdc,
                &reading,
                rect(s(RIGHT - 76), y, right, m.text_h),
                ink(if risk == EMERALD { TITLE } else { risk }),
                DT_RIGHT,
            );
            if !(0.0..=100.).contains(&line.remaining_pct) {
                continue;
            }
            if is_low(line.remaining_pct) && fresh {
                let size = s(13);
                let badge = rect(mark_end - size, y + (m.text_h - size) / 2, mark_end, size);
                rounded(hdc, badge, size, ink(risk));
                SelectObject(hdc, detail);
                draw_text(hdc, "!", badge, surface, DT_CENTER);
            }
            let bar_y = y + m.row_height(line, dpi) - m.bar_h;
            rounded(
                hdc,
                rect(left, bar_y, right, m.bar_h),
                m.bar_h,
                if view.high_contrast {
                    ink(TRACK)
                } else {
                    mix(surface, ink(TRACK), 0.25)
                },
            );
            let pct = row.width.value(now);
            if pct > 0.0 {
                let width = ((right - left) as f64 * pct / 100.0).round() as i32;
                rounded(
                    hdc,
                    rect(left, bar_y, left + width.max(s(2)), m.bar_h),
                    m.bar_h,
                    ink(if risk == EMERALD { FILL } else { risk }),
                );
            }
        }
    }
    RestoreDC(hdc, saved);
    SelectObject(hdc, old_font);
    for font in [title, heading, hero, label, detail] {
        DeleteObject(font);
    }
}

fn window_title(config: AppConfig) -> &'static str {
    match (config.lang, config.theme, config.quota_mode) {
        (Lang::En, Theme::PhantomComic, QuotaMode::Remaining) => "REMAINING",
        (Lang::En, Theme::PhantomComic, QuotaMode::Used) => "USED",
        _ => config.quota_mode.label(config.lang),
    }
}

fn balance_alert(view: &View) -> bool {
    view.cards.iter().any(|c| c.snap.low_balance())
}
fn summary(view: &View) -> String {
    if balance_alert(view) {
        return view.config.lang.pair("余额低", "Low balance").into();
    }
    let low = view
        .cards
        .iter()
        .filter(|c| c.snap.low_quota().is_some())
        .count();
    if low > 0 {
        if view.config.quota_mode == QuotaMode::Used {
            return match view.config.lang {
                Lang::Zh => format!("{low} 项用量高"),
                lang => format!("{low} {}", lang.t("high")),
            };
        }
        return match view.config.lang {
            Lang::Zh => format!("{low} 项偏低"),
            lang => format!("{low} {}", lang.t("low")),
        };
    }
    let n = view.cards.len();
    let healthy = view
        .cards
        .iter()
        .filter(|c| c.snap.status == ProviderStatus::Ok)
        .count();
    match (view.config.lang, n) {
        (Lang::Zh, 0) => "暂无数据".into(),
        (lang, 0) => lang.t("No data").into(),
        (Lang::Zh, _) if healthy == n => format!("{n} 项正常"),
        (Lang::Zh, _) => format!("{healthy}/{n} 正常"),
        (lang, _) if healthy == n => format!("{n} {}", lang.t("active")),
        (Lang::En, _) => format!("{healthy} of {n} active"),
        (lang, _) => format!("{healthy}/{n} {}", lang.t("active")),
    }
}

fn no_data(lang: Lang) -> &'static str {
    match lang {
        Lang::Zh => "暂无额度信息",
        _ => lang.t("No usage data yet"),
    }
}

fn card_note(snap: &ProviderSnapshot, lang: Lang) -> String {
    if snap.note.is_empty() {
        match snap.status {
            ProviderStatus::Stale => return lang.pair("缓存", "Cached").into(),
            ProviderStatus::Error => return lang.pair("查询失败", "Failed").into(),
            ProviderStatus::NeedsAuth => return lang.pair("需要登录", "Sign in required").into(),
            ProviderStatus::Ok => {}
        }
    }
    let note = &snap.note;
    let text = localize_note(note, lang);
    // The bridge can wrap a dynamic CLI error in a cache notice.
    if lang != Lang::Zh {
        text.replace("缓存 (", lang.t("Cached ("))
            .replace("启动 agy 失败", lang.t("Failed to start agy"))
            .replace("解析 agy 输出失败", lang.t("Failed to parse agy output"))
    } else {
        text
    }
}

unsafe fn text_width(dc: HDC, text: &str) -> i32 {
    use windows_sys::Win32::Graphics::Gdi::DT_CALCRECT;
    let wide = to_wide(text);
    let mut bounds = rect(0, 0, 0, 0);
    DrawTextW(
        dc,
        wide.as_ptr(),
        -1,
        &mut bounds,
        DT_SINGLELINE | DT_NOPREFIX | DT_CALCRECT,
    );
    bounds.right
}

fn caption_end(theme: Theme, dpi: u32) -> i32 {
    scale(
        match theme {
            Theme::Glass | Theme::GlassLight => RIGHT - 94,
            Theme::PhantomComic => RIGHT - 78,
        },
        dpi,
    )
}

// Measure once per refresh, before fixing the card positions and DIB size.
fn measure_captions(cards: &mut [Card], config: AppConfig, m: LayoutMetrics, dpi: u32) {
    if m.text_h >= scale(30, dpi) {
        return;
    }
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let weight = if config.theme != Theme::PhantomComic {
            FW_NORMAL
        } else {
            FW_BOLD
        };
        let label = make_font(config.lang, -m.label, weight as i32);
        let detail = make_font(config.lang, -scale(12, dpi).max(1), FW_NORMAL as i32);
        let left = scale(LEFT, dpi);
        let gap = scale(6, dpi);
        let end = caption_end(config.theme, dpi);
        for card in cards {
            for (line, row) in card.snap.lines.iter().zip(&mut card.rows) {
                if line.value_text.is_some() {
                    continue;
                }
                if dc.is_null() || label.is_null() || detail.is_null() {
                    row.wrapped = true;
                    continue;
                }
                SelectObject(dc, label);
                let split =
                    left + text_width(
                        dc,
                        &localize_label(&line.label, config.lang, config.quota_mode),
                    ) + gap;
                SelectObject(dc, detail);
                row.wrapped = split + text_width(dc, &metadata(line, config)) > end;
            }
        }
        DeleteDC(dc);
        DeleteObject(label);
        DeleteObject(detail);
    }
}

unsafe fn draw_caption(
    dc: HDC,
    line: &QuotaLine,
    view: &View,
    m: LayoutMetrics,
    dpi: u32,
    y: i32,
    (label, detail): (*mut c_void, *mut c_void),
    fresh: bool,
) {
    let s = |v: i32| scale(v, dpi);
    let left = s(LEFT);
    let config = view.config;
    let (body, muted) = if config.theme == Theme::PhantomComic {
        (PAPER, COMIC_MUTED)
    } else {
        (view.ink(BODY), view.ink(MUTED))
    };
    let end = caption_end(config.theme, dpi);
    let name = localize_label(&line.label, config.lang, config.quota_mode);
    SelectObject(dc, label);
    if line.value_text.is_some() {
        draw_text(
            dc,
            &name,
            rect(left, y, s(LEFT + 84), m.text_h),
            body,
            DT_LEFT,
        );
        return;
    }
    let split = left + text_width(dc, &name) + s(6);
    let meta = metadata(line, config);
    SelectObject(dc, detail);
    let meta_width = text_width(dc, &meta);
    let wrapped = split + meta_width > end && m.text_h >= s(30);
    let split = split.min(end - meta_width.min(end - left - s(64)));
    let (x, top, height) = if wrapped {
        (left, y + s(16), s(16))
    } else {
        ((end - meta_width).max(split), y, m.text_h)
    };
    // Accent only the affected window. Reset time belongs to the whole row.
    if let Some(remaining) = line
        .secondary_remaining_pct
        .filter(|&pct| fresh && is_low(pct) && line.secondary_label.is_some())
    {
        let window = meta.split('·').next().unwrap_or_default().trim_end();
        let right = (x + text_width(dc, window)).min(end);
        let accent = if config.theme != Theme::PhantomComic {
            view.ink(quota_color(remaining, true))
        } else {
            YELLOW
        };
        draw_text(dc, window, rect(x, top, right, height), accent, DT_LEFT);
        let rest = &meta[window.len()..];
        if right < end && !rest.is_empty() {
            draw_text(dc, rest, rect(right, top, end, height), muted, DT_LEFT);
        }
        let baseline = top + height / 2 + s(8);
        SetDCBrushColor(dc, accent);
        FillRect(
            dc,
            &rect(x, baseline, right, s(1).max(1)),
            GetStockObject(DC_BRUSH),
        );
    } else {
        draw_text(dc, &meta, rect(x, top, end, height), muted, DT_LEFT);
    }
    SelectObject(dc, label);
    let bounds = if wrapped {
        rect(left, y, end, s(16))
    } else {
        rect(left, y, split, m.text_h)
    };
    draw_text(dc, &name, bounds, body, DT_LEFT);
}

fn metadata(line: &QuotaLine, config: AppConfig) -> String {
    let lang = config.lang;
    let mode = config.quota_mode;
    let reset = match lang {
        Lang::Zh => fmt_reset(line.resets_at_ms),
        _ => fmt_reset_lang(line.resets_at_ms, lang),
    };
    if let (Some(name), Some(pct)) = (&line.secondary_label, line.secondary_remaining_pct) {
        let name = localize_secondary(name, lang);
        let reading = if config.theme == Theme::PhantomComic {
            mode.format_pct(pct)
        } else {
            panel_pct(mode, pct)
        };
        let secondary = format!("{} {}", name.trim_end(), reading);
        if reset.is_empty() {
            secondary
        } else if lang == Lang::Zh {
            format!("{secondary}   ·   {reset}")
        } else {
            format!("{secondary} · {reset}")
        }
    } else {
        reset
    }
}

const INK: u32 = rgb(12, 12, 15);
const PAPER: u32 = rgb(250, 250, 250);
const COMIC_MUTED: u32 = rgb(174, 175, 190);
const RED: u32 = rgb(230, 0, 18);
const CRIMSON: u32 = rgb(200, 0, 16);
const YELLOW: u32 = rgb(255, 214, 0);
const MINT: u32 = rgb(0, 230, 118);
const CYAN: u32 = rgb(0, 216, 255);

// COLORREF stores red in the low byte. A top-down BI_RGB DIB stores blue there.
// The popup uses constant window alpha, so composite onto an opaque backdrop.
fn bgra(color: u32) -> u32 {
    0xff00_0000 | (color & 0xff00) | ((color & 255) << 16) | (color >> 16)
}

fn blend(dst: u32, src: u32, alpha: u32) -> u32 {
    // Two packed 8-bit lanes, rounded to nearest with a 0..=256 weight.
    let mix = |d: u32, s: u32| {
        let mask = 0x00ff_00ff;
        (((d & mask) * (256 - alpha) + (s & mask) * alpha + 0x0080_0080) >> 8) & mask
    };
    mix(dst, src) | (mix(dst >> 8, src >> 8) << 8)
}

// Area of a unit pixel to the left of an edge whose two x intercepts
// (at the top and bottom of this scanline) are lo and hi, in either order.
#[inline]
fn coverage((lo, hi): (f32, f32), x: f32) -> f32 {
    if lo >= x + 1.0 {
        return 1.0;
    }
    if hi <= x {
        return 0.0;
    }
    if lo >= x && hi <= x + 1.0 {
        return (lo + hi) * 0.5 - x;
    }
    // Integrate clamp(edge_x - x, 0, 1) over the row: trapezoid + solid tail.
    let a = (lo - x).max(0.0);
    let b = (hi - x).min(1.0);
    ((b - a) * (a + b) * 0.5 + (hi - x - 1.0).max(0.0)) / (hi - lo)
}

struct Canvas<'a> {
    pixels: &'a mut [u32],
    stride: usize,
    origin: (i32, i32),
}

impl Canvas<'_> {
    fn shape<const N: usize>(&mut self, color: u32, opacity: u32, points: [(i32, i32); N]) {
        self.convex(color, opacity, points.map(|(x, y)| (x as f32, y)));
    }

    fn slash(&mut self, color: u32, bounds: RECT, skew: f32, fraction: f32) {
        let l = bounds.left as f32;
        let r = l + (bounds.right as f32 - l - skew) * fraction;
        let (t, b) = (bounds.top, bounds.bottom);
        if r > l {
            self.convex(color, 256, [(l + skew, t), (r + skew, t), (r, b), (l, b)]);
        }
    }

    // Integer vertex heights ensure that each pixel row intersects exactly two
    // linear sides. Subtract their integrals, even when both cross one pixel.
    fn convex<const N: usize>(&mut self, color: u32, opacity: u32, points: [(f32, i32); N]) {
        let src = bgra(color);
        let mut prev = points[N - 1];
        let mut top = i32::MAX;
        let mut bottom = i32::MIN;
        let edges = points.map(|p| {
            let (a, b) = if prev.1 < p.1 { (prev, p) } else { (p, prev) };
            prev = p;
            let y = a.1 + self.origin.1;
            let end = b.1 + self.origin.1;
            top = top.min(y);
            bottom = bottom.max(end);
            let slope = (b.0 - a.0) / (end - y).max(1) as f32;
            (y, end, a.0 + self.origin.0 as f32, slope)
        });
        let w = self.stride;
        let clip = |x: f32| (x as usize).min(w);
        for y in top.max(0)..bottom.min((self.pixels.len() / w) as i32) {
            let mut sides = [(0.0, 0.0); 2];
            let mut count = 0;
            for &(start, end, x, dx) in &edges {
                if start <= y && y < end {
                    let a = x + (y - start) as f32 * dx;
                    let b = x + (y + 1 - start) as f32 * dx;
                    sides[count] = (a.min(b), a.max(b));
                    count += 1;
                }
            }
            let [mut left, mut right] = sides;
            if left.0 + left.1 > right.0 + right.1 {
                std::mem::swap(&mut left, &mut right);
            }
            let row = &mut self.pixels[y as usize * w..][..w];
            let start = clip(left.0);
            let end = clip(right.1.ceil());
            let solid = clip(left.1.ceil()).min(end);
            let tail = clip(right.0).max(solid);
            for range in [start..solid, tail..end] {
                for x in range {
                    let area = coverage(right, x as f32) - coverage(left, x as f32);
                    row[x] = blend(
                        row[x],
                        src,
                        (area.clamp(0.0, 1.0) * opacity as f32 + 0.5) as u32,
                    );
                }
            }
            let span = &mut row[solid..tail];
            if opacity == 256 {
                span.fill(src);
            } else {
                for pixel in span {
                    *pixel = blend(*pixel, src, opacity);
                }
            }
        }
    }
}

fn comic_origin(card: &Card, dpi: u32, now: Instant) -> (i32, i32) {
    let t = card.entrance.value(now);
    (
        (t * scale(POPUP_WIDTH, dpi) as f64).round() as i32,
        card.top + (t * scale_f64(48.0, dpi)).round() as i32,
    )
}

fn comic_surface(lift: u8) -> u32 {
    rgb(20 + lift, 21 + lift, 27 + lift)
}

fn comic_shapes(pixels: &mut [u32], width: i32, view: &View, now: Instant) {
    let m = view.metrics;
    let dpi = view.dpi;
    let s = |v: i32| scale(v, dpi);
    let sf = |v: f32| scale_f32(v, dpi);
    let height = (pixels.len() / width as usize) as i32;
    pixels.fill(bgra(INK));
    let mut c = Canvas {
        pixels,
        stride: width as usize,
        origin: (0, 0),
    };
    // Preblend the two non-overlapping bands against INK for fast solid spans.
    let step = s(182).max(1) as usize;
    for y in (-s(60)..height + s(160)).step_by(step) {
        c.shape(
            rgb(21, 20, 26),
            256,
            [
                (0, y),
                (width, y - s(144)),
                (width, y - s(102)),
                (0, y + s(76)),
            ],
        );
        c.shape(
            rgb(31, 11, 15),
            256,
            [
                (0, y + s(76)),
                (width, y - s(102)),
                (width, y - s(88)),
                (0, y + s(116)),
            ],
        );
    }

    tools::comic_tabs(&mut c, view);
    if view.tools.active {
        tools::comic_rows(&mut c, view);
        return;
    }
    if view.cards.is_empty() {
        c.slash(
            rgb(20, 21, 27),
            rect(s(INSET), m.header_h, width - s(INSET), s(EMPTY_H)),
            sf(10.0),
            1.0,
        );
    }
    for card in &view.cards {
        c.origin = comic_origin(card, dpi, now);
        if c.origin.0 >= width {
            continue;
        }
        let snap = &card.snap;
        let h = card.height;
        let hot = card.hover.value(now);
        let lift = (hot * 13.0).round() as u8;
        // A narrow offset print along the trailing corner and a one-pixel keyline.
        c.shape(
            CRIMSON,
            220,
            [
                (s(275), h - s(6)),
                (s(369), h - s(18)),
                (s(368), h - s(7)),
                (s(359), h + s(3)),
                (s(271), h + s(2)),
            ],
        );
        c.shape(
            rgb(79 + lift, 77 + lift, 91 + lift),
            256,
            [
                (s(22), s(4)),
                (s(374), s(1)),
                (s(367), h - s(10)),
                (s(357), h),
                (s(10), h - s(2)),
                (s(15), s(11)),
            ],
        );
        c.shape(
            comic_surface(lift),
            256,
            [
                (s(22), s(5)),
                (s(373), s(2)),
                (s(366), h - s(10)),
                (s(357), h - s(1)),
                (s(11), h - s(3)),
                (s(16), s(11)),
            ],
        );
        c.shape(
            PAPER,
            160,
            [(s(23), s(3)), (s(96), s(3)), (s(85), s(4)), (s(22), s(4))],
        );
        let status = match snap.status {
            ProviderStatus::Ok if snap.low_quota().is_some() || snap.low_balance() => YELLOW,
            ProviderStatus::Ok => MINT,
            ProviderStatus::Stale => YELLOW,
            ProviderStatus::NeedsAuth | ProviderStatus::Error => RED,
        };
        c.slash(
            status,
            rect(s(346), m.card_header_h / 2 - s(3), s(356), s(12)),
            sf(4.0),
            1.0,
        );
        let mut y = m.card_header_h;
        for (line, row) in snap.lines.iter().zip(&card.rows) {
            let m = m.for_row(row, dpi);
            if line.value_text.is_some() {
                c.slash(
                    if hot > 0.3 || (snap.status == ProviderStatus::Ok && line.low_balance()) {
                        YELLOW
                    } else {
                        CYAN
                    },
                    rect(s(124), y, s(RIGHT - 2), m.text_h),
                    sf(11.0),
                    1.0,
                );
            } else {
                if snap.status == ProviderStatus::Ok && is_low(line.remaining_pct) {
                    let h = m.hero + s(5);
                    let plate = rect(s(RIGHT - 72), y + (m.text_h - h) / 2, s(RIGHT + 3), h);
                    c.slash(rgb(255, 170, 135), plate, sf(7.0), 1.0);
                }
                let bar = m.comic_bar(y, line, dpi);
                c.slash(rgb(53, 54, 66), bar, sf(4.0), 1.0);
                let color = if line.remaining_pct >= 50.0 {
                    MINT
                } else if line.remaining_pct >= 20.0 {
                    YELLOW
                } else {
                    RED
                };
                c.slash(color, bar, sf(4.0), (row.width.value(now) / 100.0) as f32);
            }
            y += m.row_height(line, dpi) + m.row_gap;
        }
    }
}

// Reuse the selected DIB during animation. It belongs to the popup's UI thread.
struct ComicBuffer {
    dc: HDC,
    bitmap: *mut c_void,
    old: *mut c_void,
    bits: *mut u32,
    size: (i32, i32),
}

impl ComicBuffer {
    unsafe fn new(target: HDC, info: &BITMAPINFO) -> Option<Self> {
        let dc = CreateCompatibleDC(target);
        if dc.is_null() {
            return None;
        }
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(
            target,
            info,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if bitmap.is_null() || bits.is_null() {
            if !bitmap.is_null() {
                DeleteObject(bitmap);
            }
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bitmap);
        if old.is_null() {
            DeleteObject(bitmap);
            DeleteDC(dc);
            return None;
        }
        Some(Self {
            dc,
            bitmap,
            old,
            bits: bits.cast(),
            size: (info.bmiHeader.biWidth, -info.bmiHeader.biHeight),
        })
    }
}

impl Drop for ComicBuffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}

unsafe fn paint_comic(target: HDC, w: i32, h: i32, view: &View) {
    let mut info: BITMAPINFO = std::mem::zeroed();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = w;
    info.bmiHeader.biHeight = -h;
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let len = w as usize * h as usize;
    let now = Instant::now();
    let mut cache = view.comic_buffer.borrow_mut();
    if cache.as_ref().map(|buffer| buffer.size) != Some((w, h)) {
        *cache = ComicBuffer::new(target, &info);
    }
    if let Some(buffer) = cache.as_mut() {
        // Finish pending GDI reads before writing directly into the DIB.
        // Top-down 32-bpp rows have no padding. End the borrow before DrawTextW.
        GdiFlush();
        comic_shapes(
            std::slice::from_raw_parts_mut(buffer.bits, len),
            w,
            view,
            now,
        );
        draw_comic_text(buffer.dc, view, now);
        if BitBlt(target, 0, 0, w, h, buffer.dc, 0, 0, SRCCOPY) != 0 {
            return;
        }
        *cache = None;
    }
    // Preserve edge coverage even if the compatible DC or blit fails.
    let mut pixels = vec![0; len];
    comic_shapes(&mut pixels, w, view, now);
    StretchDIBits(
        target,
        0,
        0,
        w,
        h,
        0,
        0,
        w,
        h,
        pixels.as_ptr().cast(),
        &info,
        DIB_RGB_COLORS,
        SRCCOPY,
    );
    draw_comic_text(target, view, now);
}

unsafe fn draw_comic_text(dc: HDC, view: &View, now: Instant) {
    SetBkMode(dc, TRANSPARENT as i32);
    let m = view.metrics;
    let lang = view.config.lang;
    let dpi = view.dpi;
    let s = |v: i32| scale(v, dpi);
    let left = s(LEFT);
    let right = s(RIGHT);
    let title = make_font(lang, -m.title, 900);
    let heading = make_font(lang, -m.heading, 900);
    let hero = make_font(lang, -m.hero, FW_BOLD as i32);
    let label = make_font(lang, -m.label, FW_BOLD as i32);
    let detail = make_font(lang, -s(12).max(1), FW_NORMAL as i32);
    let old = SelectObject(dc, title);
    if old.is_null() {
        for font in [title, heading, hero, label, detail] {
            if !font.is_null() {
                DeleteObject(font);
            }
        }
        return;
    }
    tools::header(dc, view, title, heading);
    if view.tools.active {
        tools::body_text(dc, view, heading, detail);
        SelectObject(dc, old);
        for font in [title, heading, hero, label, detail] {
            DeleteObject(font);
        }
        return;
    }
    SelectObject(dc, heading);
    if view.cards.is_empty() {
        draw_text(
            dc,
            no_data(lang),
            rect(left, m.header_h, right, s(EMPTY_H)),
            PAPER,
            DT_CENTER,
        );
    }
    for card in &view.cards {
        let snap = &card.snap;
        let (x, y) = comic_origin(card, dpi, now);
        let mut origin = POINT { x: 0, y: 0 };
        SetViewportOrgEx(dc, x, y, &mut origin);
        let hot = card.hover.value(now);
        let lift = (hot * 13.0).round() as u8;
        marks::draw(
            dc,
            snap.id,
            s(23),
            (m.card_header_h + s(6)) / 2,
            s(16),
            if hot > 0.3 { YELLOW } else { PAPER },
            comic_surface(lift),
        );
        SelectObject(dc, heading);
        draw_text(
            dc,
            snap.display_name(lang),
            rect(s(45), s(6), s(159), m.card_header_h - s(6)),
            PAPER,
            DT_LEFT,
        );
        SelectObject(dc, detail);
        draw_text(
            dc,
            &card_note(snap, lang),
            rect(s(166), s(6), s(338), m.card_header_h - s(6)),
            COMIC_MUTED,
            DT_RIGHT,
        );
        let mut y = m.card_header_h;
        if snap.lines.is_empty() {
            draw_text(
                dc,
                no_data(lang),
                rect(left, y, right, m.text_h),
                YELLOW,
                DT_LEFT,
            );
        }
        for (line, row) in snap.lines.iter().zip(&card.rows) {
            let m = m.for_row(row, dpi);
            draw_caption(
                dc,
                line,
                view,
                m,
                dpi,
                y,
                (label, detail),
                snap.status == ProviderStatus::Ok,
            );
            if let Some(value) = &line.value_text {
                SelectObject(dc, hero);
                draw_text(
                    dc,
                    &localize_value_text(value, lang),
                    rect(s(139), y, s(RIGHT - 18), m.text_h),
                    INK,
                    DT_CENTER,
                );
            } else {
                let pct = line.remaining_pct;
                let low = snap.status == ProviderStatus::Ok && is_low(pct);
                SelectObject(dc, hero);
                draw_text(
                    dc,
                    &view.config.quota_mode.format_pct(pct),
                    rect(s(RIGHT - 74), y, s(RIGHT - 2), m.text_h),
                    if low {
                        INK
                    } else if pct < 50.0 {
                        YELLOW
                    } else {
                        PAPER
                    },
                    if low { DT_CENTER } else { DT_RIGHT },
                );
            }
            y += m.row_height(line, dpi) + m.row_gap;
        }
        SetViewportOrgEx(dc, origin.x, origin.y, std::ptr::null_mut());
    }
    SelectObject(dc, old);
    for font in [title, heading, hero, label, detail] {
        DeleteObject(font);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLASS: AppConfig = AppConfig {
        theme: Theme::Glass,
        lang: Lang::Zh,
        follow_system: false,
        quota_mode: QuotaMode::Remaining,
        disabled_mask: 0,
        refresh_minutes: 5,
    };

    fn sample(pct: f64) -> Vec<ProviderSnapshot> {
        let lines = ["自带模型", "第三方模型"]
            .into_iter()
            .map(|label| QuotaLine {
                label: label.into(),
                remaining_pct: pct,
                secondary_label: None,
                secondary_remaining_pct: None,
                resets_at_ms: None,
                value_text: None,
            })
            .collect();
        vec![ProviderSnapshot {
            id: "test",
            name: "Test",
            status: ProviderStatus::Ok,
            lines,
            note: String::new(),
            fetched_at_ms: 0,
        }]
    }

    #[test]
    fn cash_header_matches_tray_in_both_modes() {
        for lang in crate::i18n::LANGS {
            for quota_mode in [QuotaMode::Used, QuotaMode::Remaining] {
                let mut v = View::new(AppConfig {
                    lang,
                    quota_mode,
                    ..GLASS
                });
                let mut data = sample(100.);
                data[0].lines[0].value_text = Some(crate::model::Reading::Balance {
                    currency: "USD",
                    display: "USD 0.1".into(),
                    low: true,
                });
                v.update(data, rect(0, 0, 1920, 1080), Instant::now());
                assert_eq!(summary(&v), lang.pair("余额低", "Low balance"));
                assert_eq!(tools::header_color(&v, false, false, None), v.ink(CORAL));
            }
        }
    }
    #[test]
    fn mode_changes_bar_and_weekly_caption_without_changing_quota() {
        for theme in [Theme::Glass, Theme::GlassLight, Theme::PhantomComic] {
            let mut view = View::new(AppConfig { theme, ..GLASS });
            let mut data = sample(84.);
            data[0].lines[0].secondary_label = Some("周".into());
            data[0].lines[0].secondary_remaining_pct = Some(4.);
            for (mode, width, week) in [
                (QuotaMode::Remaining, 84., "周 4%"),
                (QuotaMode::Used, 16., "周 96%"),
            ] {
                view.config.quota_mode = mode;
                view.update(data.clone(), rect(0, 0, 1920, 1080), Instant::now());
                let card = &view.cards[0];
                assert_eq!(card.rows[0].width.to, width);
                assert_eq!(metadata(&card.snap.lines[0], view.config), week);
                assert_eq!(card.snap.low_quota().unwrap().2, 4.);
            }
        }
    }

    #[test]
    fn negative_monitor_and_small_work_area() {
        let mut view = View::new(GLASS);
        view.update(sample(50.0), rect(-1600, -900, -100, 890), Instant::now());
        assert_eq!(
            (view.x, view.y),
            (-100 - POPUP_WIDTH - 10, -20 - view.height)
        );
        view.update(sample(50.0), rect(-100, 10, 0, 40), Instant::now());
        assert_eq!((view.x, view.y), (-100, 10));
    }

    #[test]
    fn adaptive_layout_and_hit_testing() {
        use Density::{Compact, Dense, Normal};
        let now = Instant::now();
        let work = rect(0, 0, 1920, 1080);
        let sample = sample(75.0).remove(0);
        for theme in [Theme::Glass, Theme::GlassLight, Theme::PhantomComic] {
            let mut view = View::new(AppConfig { theme, ..GLASS });
            let normal = Normal.metrics(theme);
            let compact = Compact.metrics(theme);
            let dense = Dense.metrics(theme);
            for (larger, smaller) in [(normal, compact), (compact, dense)] {
                assert!(
                    smaller.row_height(&sample.lines[0], BASE_DPI)
                        < larger.row_height(&sample.lines[0], BASE_DPI)
                );
                assert!(smaller.title < larger.title && smaller.hero < larger.hero);
                assert!(smaller.heading < larger.heading);
            }
            for (counts, expected) in [
                (&[2, 1][..], Normal),
                (&[1, 1, 1], Compact),
                (&[2, 2], Compact),
                (&[3, 2], Compact),
                (&[2, 2, 2], Dense),
                (&[6], Dense),
                (&[1, 1, 1, 0], Dense),
                (&[1], Normal),
            ] {
                let snaps: Vec<_> = counts
                    .iter()
                    .zip(["a", "b", "c", "d"])
                    .map(|(&count, id)| {
                        let mut snap = sample.clone();
                        snap.id = id;
                        snap.lines.resize(count, sample.lines[0].clone());
                        snap
                    })
                    .collect();
                view.update(snaps, work, now);
                let normal_height = normal.header_h
                    + INSET
                    + view
                        .cards
                        .iter()
                        .map(|c| normal.card_height(&c.snap, &c.rows, BASE_DPI))
                        .sum::<i32>()
                    + (view.cards.len() as i32 - 1) * normal.card_gap;
                let m = view.metrics;
                assert_eq!(m, expected.metrics(theme));
                if expected == Normal {
                    assert_eq!(view.height, normal_height.max(m.header_h + 155));
                } else {
                    assert!(view.height < normal_height);
                }
                let mut top = m.header_h;
                for (index, card) in view.cards.iter().enumerate() {
                    let bottom = top + m.card_height(&card.snap, &card.rows, BASE_DPI);
                    assert_eq!(view.card_at(LEFT, top - 1), None);
                    assert_eq!(view.card_at(LEFT, top), Some(index));
                    assert_eq!(view.card_at(LEFT, bottom - 1), Some(index));
                    assert_eq!(view.card_at(LEFT, bottom), None);
                    top = bottom + m.card_gap;
                }
                assert_eq!(
                    view.height,
                    (top - m.card_gap + INSET).max(m.header_h + 155)
                );
                let bounds = (view.x, view.y, view.height);
                let snapshot = view.cards.iter().map(|c| c.snap.clone()).collect();
                view.tools.active = true;
                view.tools.panel = crate::cli::sample_panel();
                view.update(snapshot, work, now);
                assert_eq!((view.x, view.y, view.height), bounds);
                view.tools.active = false;
            }
        }
    }

    #[test]
    fn comic_diagonal_coverage_and_clipping() {
        let mut pixels = [0xff00_0000; 4];
        let mut c = Canvas {
            pixels: &mut pixels,
            stride: 2,
            origin: (-1, -1),
        };
        c.shape(rgb(255, 0, 0), 256, [(0, 0), (4, 0), (0, 4)]);
        assert_eq!(pixels, [0xffff_0000, 0xff80_0000, 0xff80_0000, 0xff00_0000]);
        // A shallow edge crossing four columns integrates to a trapezoid.
        assert_eq!(coverage((0.0, 4.0), 1.0), 0.625);
    }

    #[test]
    fn comic_subpixel_bar_preserves_area() {
        let mut pixels = [0xff00_0000; 5];
        let mut c = Canvas {
            pixels: &mut pixels,
            stride: 5,
            origin: (0, 0),
        };
        let bar = rect(0, 0, 5, 1);
        c.slash(rgb(0, 0, 255), bar, 1.0, 0.0);
        assert_eq!(c.pixels, &[0xff00_0000; 5]);
        // A quarter-pixel fill sheared by one pixel covers 7/32 and 1/32.
        c.slash(rgb(0, 0, 255), bar, 1.0, 0.0625);
        assert_eq!(
            pixels,
            [
                0xff00_0038,
                0xff00_0008,
                0xff00_0000,
                0xff00_0000,
                0xff00_0000
            ]
        );
    }

    #[test]
    fn stagger_and_interrupted_refresh() {
        let mut view = View::new(GLASS);
        let work = rect(0, 0, 1920, 1080);
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        view.update(sample(100.0), work, start);
        let rows = &view.cards[0].rows;
        assert_eq!(rows[0].width.value(start), 12.0);
        assert_eq!(rows[1].rise.value(at(45)), 4.0);
        assert_eq!(rows[0].rise.value(at(160)), 0.25);
        assert!(view.content_active(at(364)));
        assert!(!view.content_active(at(365)));
        view.update(sample(0.0), work, at(400));
        assert_eq!(view.cards[0].rows[0].width.value(at(530)), 6.25);
        view.update(sample(80.0), work, at(530));
        assert_eq!(view.cards[0].rows[0].width.value(at(530)), 6.25);
        assert_eq!(view.cards[0].rows[0].width.value(at(790)), 80.0);
        assert!(!view.content_active(at(790)));
    }

    #[test]
    fn comic_multilingual_render_and_timing() {
        use windows_sys::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC};
        let mut snaps = sample(75.0);
        snaps[0].note = "实时".into();
        snaps[0].lines[0].secondary_label = Some("周".into());
        snaps[0].lines[0].secondary_remaining_pct = Some(50.0);
        snaps[0].lines[0].resets_at_ms = Some(0);
        snaps[0].lines[1].label = "剩余积分".into();
        snaps[0].lines[1].value_text = Some("59,764 积分".into());
        let mut second = snaps[0].clone();
        second.id = "second";
        snaps.push(second);
        let cfg = Arc::new(Mutex::new(GLASS));
        let popup = PopupWindow::new(Arc::new(Mutex::new(snaps.clone())), cfg.clone());
        unsafe {
            assert!(!popup.hwnd.is_null());
            let screen = GetDC(std::ptr::null_mut());
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, POPUP_WIDTH, 400);
            ReleaseDC(std::ptr::null_mut(), screen);
            assert!(!dc.is_null() && !bitmap.is_null());
            let old = SelectObject(dc, bitmap);
            for lang in crate::i18n::LANGS {
                // Exercise a wrapped caption, a credit tag and a subsequent card
                // on the same dense surface in both languages and themes.
                let mut dense = snaps.clone();
                dense[0].lines[0].secondary_remaining_pct = Some(4.0);
                dense[0].lines[0].label = "Antigravity / Built-in models".into();
                let mut third = dense[1].clone();
                third.id = "third";
                dense.push(third);
                for theme in [Theme::Glass, Theme::GlassLight, Theme::PhantomComic] {
                    let mut view = View::new(AppConfig {
                        theme,
                        lang,
                        quota_mode: QuotaMode::Remaining,
                        follow_system: false,
                        disabled_mask: 0,
                        refresh_minutes: 5,
                    });
                    view.update(
                        dense.clone(),
                        rect(0, 0, 1920, 1080),
                        Instant::now() - Duration::from_secs(1),
                    );
                    assert_eq!(view.metrics, Density::Dense.metrics(theme));
                    assert_eq!(
                        summary(&view),
                        if lang == Lang::Zh {
                            "1 项偏低".to_string()
                        } else {
                            format!("1 {}", lang.t("low"))
                        }
                    );
                    assert_eq!(
                        card_note(&view.cards[0].snap, lang),
                        localize_note("实时", lang)
                    );
                    assert!(view.cards[0].rows[0].wrapped);
                    assert!(view.height <= 400);
                    paint_card(dc, &rect(0, 0, POPUP_WIDTH, view.height), &view);
                    for card in &view.cards {
                        let m = view.metrics.for_row(&card.rows[0], BASE_DPI);
                        let bar_bottom = card.top
                            + m.card_header_h
                            + m.row_height(&card.snap.lines[0], BASE_DPI);
                        let tag_center = bar_bottom + m.row_gap + view.metrics.text_h / 2;
                        let (bar, x, tag) = match theme {
                            Theme::GlassLight => {
                                (tone(theme, FILL), RIGHT - 3, tone(theme, CREDIT))
                            }
                            Theme::Glass => (tone(theme, EMERALD), RIGHT - 3, tone(theme, CREDIT)),
                            Theme::PhantomComic => (MINT, 149, CYAN),
                        };
                        assert_eq!(GetPixel(dc, 50, bar_bottom - 2), bar);
                        assert_eq!(GetPixel(dc, x, tag_center), tag);
                    }
                }
                *cfg.lock().unwrap_or_else(|e| e.into_inner()) = AppConfig {
                    theme: Theme::PhantomComic,
                    lang,
                    quota_mode: QuotaMode::Remaining,
                    follow_system: false,
                    disabled_mask: 0,
                    refresh_minutes: 5,
                };
                popup.apply_config();
                let cell = lookup(popup.hwnd).unwrap();
                let mut view = cell.borrow_mut();
                assert!(view.phase == Phase::Hidden && !view.ticking);
                assert_eq!(view.config, *cfg.lock().unwrap_or_else(|e| e.into_inner()));
                let start = Instant::now() - Duration::from_secs(1);
                view.update(snaps.clone(), rect(0, 0, 1920, 1080), start);
                assert_eq!(
                    view.cards[1].entrance.start,
                    start + Duration::from_millis(35)
                );
                assert!(view.content_active(start + Duration::from_millis(314)));
                assert!(!view.content_active(start + Duration::from_millis(315)));
                let meta = metadata(&snaps[0].lines[0], view.config);
                assert_eq!(
                    meta,
                    if lang == Lang::Zh {
                        "周 50%   ·   即将重置".to_string()
                    } else {
                        format!("{} 50% · {}", lang.t("Weekly"), lang.t("Resetting soon"))
                    }
                );
                paint_card(dc, &rect(0, 0, POPUP_WIDTH, view.height), &view);
                let m = view.metrics.for_row(&view.cards[0].rows[0], BASE_DPI);
                let row = m.header_h + m.card_header_h;
                assert_eq!(GetPixel(dc, 50, row + m.text_h + 6), MINT);
                let tag = row + m.row_height(&snaps[0].lines[0], BASE_DPI) + m.row_gap;
                assert_eq!(GetPixel(dc, 149, tag + view.metrics.text_h / 2), CYAN);
                view.phase = Phase::Open;
                drop(view);
                cfg.lock().unwrap_or_else(|e| e.into_inner()).theme = Theme::Glass;
                popup.apply_config();
                let ptr = lookup(popup.hwnd).unwrap();
                if ptr.borrow().reduced_motion {
                    assert!(ptr.borrow().phase == Phase::Open && !ptr.borrow().ticking);
                } else {
                    assert!(ptr.borrow().phase == Phase::Opening && ptr.borrow().ticking);
                }
                assert_eq!(ptr.borrow().alpha.to, 255.0);
                close(popup.hwnd);
                frame(
                    popup.hwnd,
                    Instant::now() + Duration::from_millis(140),
                    false,
                );
            }
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
        }
    }

    #[test]
    fn nested_dispatch_and_cleanup() {
        let popup = PopupWindow::new(
            Arc::new(Mutex::new(sample(12.0))),
            Arc::new(Mutex::new(GLASS)),
        );
        let hwnd = popup.hwnd;
        let view = lookup(hwnd).unwrap();
        {
            let mut guard = view.borrow_mut();
            guard.phase = Phase::Open;
            unsafe {
                popup_wnd_proc(hwnd, WM_TIMER, TIMER, 0);
            }
            assert!(guard.phase == Phase::Open);
        }
        unsafe {
            popup_wnd_proc(hwnd, WM_CLOSE, 0, 0);
        }
        assert!(view.borrow().phase == Phase::Closing);
        drop(popup);
        assert!(lookup(hwnd).is_none());
        assert_eq!(Rc::strong_count(&view), 1);
    }

    #[test]
    fn hidpi_layout_and_hit_testing() {
        let now = Instant::now();
        let work = rect(0, 0, 2560, 1400);
        for dpi in [96u32, 120, 144, 192] {
            for quota_mode in [QuotaMode::Remaining, QuotaMode::Used] {
                for theme in [Theme::Glass, Theme::GlassLight, Theme::PhantomComic] {
                    let mut view = View::new(AppConfig {
                        theme,
                        quota_mode,
                        ..GLASS
                    });
                    view.dpi = dpi;
                    view.update(sample(75.0), work, now);
                    assert_eq!(view.width(), scale(POPUP_WIDTH, dpi));
                    assert_eq!(view.x, work.right - view.width() - scale(10, dpi));
                    assert_eq!(view.y, work.bottom - view.height - scale(10, dpi));
                    let card = &view.cards[0];
                    assert_eq!(view.card_at(scale(LEFT, dpi), card.top), Some(0));
                    assert_eq!(view.card_at(scale(INSET, dpi) - 1, card.top), None);
                    assert_eq!(card.rows[0].width.to, quota_mode.percent(75.));
                }
            }
        }
    }

    #[test]
    fn hidden_window_timer_stops_after_rows_and_exit() {
        let popup = PopupWindow::new(
            Arc::new(Mutex::new(sample(95.0))),
            Arc::new(Mutex::new(GLASS)),
        );
        unsafe {
            let hwnd = popup.hwnd;
            assert!(!hwnd.is_null());
            let ptr = lookup(hwnd).unwrap();
            // Exercise both paths independently of the desktop's animation setting.
            for reduced_motion in [false, true] {
                let now = Instant::now();
                {
                    let mut view = ptr.borrow_mut();
                    view.phase = Phase::Open;
                    view.reduced_motion = reduced_motion;
                    view.alpha = Tween::new(now, 0, 255.0, 255.0);
                    view.offset = Tween::new(now, 0, 0.0, 0.0);
                    view.update(sample(95.0), rect(0, 0, 1920, 1080), now);
                }
                frame(hwnd, now, true);
                assert_eq!(ptr.borrow().ticking, !reduced_motion);
                if reduced_motion {
                    assert_eq!(ptr.borrow().cards[0].rows[0].width.value(now), 95.0);
                }
                frame(hwnd, now + Duration::from_millis(400), false);
                assert!(!ptr.borrow().ticking);
                close(hwnd);
                assert_eq!(ptr.borrow().ticking, !reduced_motion);
                if !reduced_motion {
                    let start = ptr.borrow().alpha.start;
                    assert_eq!(
                        ptr.borrow().position(start + Duration::from_millis(65)),
                        (191.25, 2.0)
                    );
                    frame(hwnd, start + Duration::from_millis(130), false);
                }
                assert!(!ptr.borrow().ticking && ptr.borrow().phase == Phase::Hidden);
            }
        }
    }

    #[test]
    fn glass_thresholds_use_raw_remaining() {
        for (rem, color, left, used) in [
            (0., CORAL, "0%", "100%"),
            (0.1, CORAL, "<1%", ">99%"),
            (4.99, CORAL, "<5%", ">95%"),
            (5., APRICOT, "5%", "95%"),
            (9.8, APRICOT, "9.8%", "90.2%"),
            (9.99, APRICOT, "<10%", ">90%"),
            (10., EMERALD, "10%", "90%"),
            (50., EMERALD, "50%", "50%"),
            (99.9, EMERALD, ">99%", "<1%"),
            (100., EMERALD, "100%", "0%"),
        ] {
            assert_eq!(quota_color(rem, true), color);
            assert_eq!(quota_color(rem, false), MUTED);
            assert_eq!(panel_pct(QuotaMode::Remaining, rem), left);
            assert_eq!(panel_pct(QuotaMode::Used, rem), used);
        }
        for invalid in [-1., 101., f64::NAN, f64::INFINITY] {
            assert_eq!(quota_color(invalid, true), MUTED);
            assert_eq!(panel_pct(QuotaMode::Remaining, invalid), "—");
        }
    }

    #[test]
    fn glass_scroll_keeps_header_fixed_and_clamps_on_refresh() {
        for dpi in [96, 120, 144, 168, 192] {
            let mut view = View::new(GLASS);
            view.dpi = dpi;
            let work = rect(-1280, 0, 0, scale(450, dpi));
            let now = Instant::now();
            let data = vec![sample(8.).remove(0); 8];
            view.update(data.clone(), work, now);
            assert!(view.height <= work.bottom && view.max_scroll > 0);
            assert!(view.scroll_input(WM_KEYDOWN, 40));
            assert_eq!(view.scroll, scale(48, dpi));
            assert!(view.scroll_input(
                windows_sys::Win32::UI::WindowsAndMessaging::WM_MOUSEWHEEL,
                120 << 16
            ));
            assert_eq!(view.scroll, 0);
            view.scroll = view.max_scroll;
            let offset = view.scroll;
            view.update(data, work, now);
            assert_eq!(view.scroll, offset);
            assert_eq!(
                view.card_at(scale(LEFT, dpi), view.metrics.header_h - 1),
                None
            );
            assert_eq!(
                view.card_at(scale(LEFT, dpi), view.cards[7].top - offset),
                Some(7)
            );
            view.finish_transitions();
            assert!(!view.content_active(now));
            view.update(sample(8.), work, now);
            assert_eq!(view.scroll, 0);
        }
    }
}
