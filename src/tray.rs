use crate::config::{AppConfig, Lang, QuotaMode, Theme};
use crate::model::{LowAlerts, ProviderSnapshot};
use crate::providers::{is_installed, ALL_PROVIDERS};
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use windows_sys::Win32::Foundation::{HWND, POINT};
use windows_sys::Win32::Graphics::Gdi::{
    CreateBitmap, CreateDIBSection, DeleteObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB,
    DIB_RGB_COLORS,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_SZ,
};
use windows_sys::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_GUID, NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIIF_INFO, NIIF_NOSOUND,
    NIIF_RESPECT_QUIET_TIME, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreateIconIndirect, CreatePopupMenu, DestroyIcon, DestroyMenu, GetCursorPos,
    PostMessageW, SetForegroundWindow, TrackPopupMenu, HICON, ICONINFO, MF_CHECKED, MF_GRAYED,
    MF_POPUP, MF_SEPARATOR, MF_STRING, MF_UNCHECKED, TPM_BOTTOMALIGN, TPM_RIGHTALIGN,
    TPM_RIGHTBUTTON, WM_NULL,
};

// Shared resource 1 in packaging/icon.rc. The quota gauge remains tray-only.
pub fn app_icon(module: windows_sys::Win32::Foundation::HINSTANCE) -> HICON {
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::LoadIconW(module, 1 as *const u16) }
}

pub const WM_TRAYICON: u32 = 0x8000 + 1;
pub const WM_DATA_UPDATED: u32 = 0x8000 + 2;

pub const INTERVAL_BASE: usize = 1060;
pub const ACCOUNTS: usize = 1013;
pub const ID_MENU_REFRESH: usize = 1001;
pub const ID_MENU_PROJECT: usize = 1012;
pub const ID_MENU_AUTOSTART: usize = 1002;
pub const ID_MENU_EXIT: usize = 1003;
pub const ID_MENU_THEME_LIGHT: usize = 1011;
pub const ID_MENU_THEME_GLASS: usize = 1004;
pub const ID_MENU_THEME_PHANTOM_COMIC: usize = 1005;
pub const ID_MENU_LANG_BASE: usize = 1040;
pub const ID_MENU_LANG_END: usize = ID_MENU_LANG_BASE + crate::i18n::LANGS.len();
pub const ID_MENU_UPDATE: usize = 1008;
pub const ID_MENU_REMAINING: usize = 1009;
pub const ID_MENU_USED: usize = 1010;
pub const ID_MENU_PROVIDER_BASE: usize = 1100;

const RUN_SUBKEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "TokenTray";

pub fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub struct TrayIcon {
    hwnd: HWND,
    hicon: Cell<HICON>,
    menu_open: Cell<bool>,
    alerts: RefCell<LowAlerts>,
}

impl TrayIcon {
    pub fn new(hwnd: HWND, tooltip: &str, pct: Option<f64>) -> Self {
        let tray = Self {
            hwnd,
            hicon: Cell::new(std::ptr::null_mut()),
            menu_open: Cell::new(false),
            alerts: RefCell::default(),
        };
        tray.update(tooltip, pct, true, false, QuotaMode::Remaining);
        tray
    }

    pub fn forget(&self, id: &str) {
        self.alerts.borrow_mut().forget(id);
    }
    pub fn warn_if_needed(&self, snaps: &[ProviderSnapshot], cfg: AppConfig) {
        let notice = self
            .alerts
            .borrow_mut()
            .notification(snaps, cfg.lang, cfg.quota_mode);
        let Some((title, body)) = notice else { return };
        let mut nid = make_nid(self.hwnd, self.hicon.get(), "");
        nid.uFlags = (nid.uFlags & NIF_GUID) | NIF_INFO;
        nid.dwInfoFlags = NIIF_INFO | NIIF_NOSOUND | NIIF_RESPECT_QUIET_TIME;
        for (i, ch) in title.encode_utf16().enumerate() {
            nid.szInfoTitle[i] = ch;
        }
        for (i, ch) in crate::model::truncate_utf16(&body, 255)
            .encode_utf16()
            .enumerate()
        {
            nid.szInfo[i] = ch;
        }
        unsafe {
            Shell_NotifyIconW(NIM_MODIFY, &mut nid);
        }
    }

    pub fn update(
        &self,
        tooltip: &str,
        pct: Option<f64>,
        restore: bool,
        low: bool,
        mode: QuotaMode,
    ) {
        let size = crate::dpi::tray_icon_size(self.hwnd);
        let icon = create_ring_icon_sized(size, pct, low, mode);
        let mut nid = make_nid(
            self.hwnd,
            if icon.is_null() {
                self.hicon.get()
            } else {
                icon
            },
            tooltip,
        );
        unsafe {
            let (first, fallback) = if restore {
                (NIM_ADD, NIM_MODIFY)
            } else {
                (NIM_MODIFY, NIM_ADD)
            };
            let success = Shell_NotifyIconW(first, &mut nid) != 0
                || Shell_NotifyIconW(fallback, &mut nid) != 0;
            if !icon.is_null() {
                let unused = if success {
                    self.hicon.replace(icon)
                } else {
                    icon
                };
                if !unused.is_null() {
                    DestroyIcon(unused);
                }
            }
        }
    }

    pub fn ready(&self) -> bool {
        !self.hicon.get().is_null()
    }

    pub fn show_context_menu(
        &self,
        cfg: AppConfig,
        updating: bool,
        installing: bool,
        panel: &crate::cli::Panel,
    ) {
        if self.menu_open.replace(true) {
            return;
        }
        unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                self.menu_open.set(false);
                return;
            }
            let lang = cfg.lang;
            let txt_refresh = to_wide(lang.pair("立即刷新", "Refresh"));
            let txt_providers = to_wide(lang.pair("模型供应商", "Providers"));
            let s_not_inst = lang.pair("未检测到", "Not detected");
            let txt_glass = to_wide(lang.pair("风格: 极简玻璃", "Theme: Glass"));
            let txt_comic = to_wide(lang.pair("风格: Phantom 漫画风", "Theme: Phantom Comic"));
            let txt_auto = to_wide(lang.pair("开机自启", "Launch at startup"));
            let txt_exit = to_wide(lang.pair("退出", "Quit"));
            let chk = |on: bool| {
                if on {
                    MF_STRING | MF_CHECKED
                } else {
                    MF_STRING | MF_UNCHECKED
                }
            };

            let sub_providers = CreatePopupMenu();
            if !sub_providers.is_null() {
                for (idx, p) in ALL_PROVIDERS.iter().enumerate() {
                    let enabled = cfg.is_provider_enabled(p.id);
                    let installed =
                        enabled && (crate::accounts::IDS.contains(&p.id) || is_installed(p.id));
                    let base_name = match cfg.lang {
                        Lang::Zh => p.name_zh,
                        _ => p.name_en,
                    };
                    let label = if installed || !enabled {
                        base_name.to_string()
                    } else {
                        format!("{base_name} ({s_not_inst})")
                    };
                    let w = to_wide(&label);
                    let flags = if installed || !enabled {
                        chk(enabled)
                    } else {
                        MF_STRING | MF_GRAYED
                    };
                    AppendMenuW(
                        sub_providers,
                        flags,
                        ID_MENU_PROVIDER_BASE + idx,
                        w.as_ptr(),
                    );
                }
            }

            let version = to_wide(concat!("TokenTray v", env!("CARGO_PKG_VERSION")));
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, version.as_ptr());
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(menu, MF_STRING, ID_MENU_REFRESH, txt_refresh.as_ptr());
            AppendMenuW(
                menu,
                MF_STRING | if installing { MF_GRAYED } else { 0 },
                ACCOUNTS,
                to_wide(crate::accounts::title(lang)).as_ptr(),
            );
            let intervals = CreatePopupMenu();
            if !intervals.is_null() {
                for (i, minutes) in crate::config::INTERVALS.iter().enumerate() {
                    let unit = lang.pair("分钟", "min");
                    AppendMenuW(
                        intervals,
                        chk(cfg.refresh_minutes == *minutes),
                        INTERVAL_BASE + i,
                        to_wide(&format!("{minutes} {unit}")).as_ptr(),
                    );
                }
                if AppendMenuW(
                    menu,
                    MF_POPUP,
                    intervals as usize,
                    to_wide(lang.pair("自动刷新间隔", "Auto-refresh interval")).as_ptr(),
                ) == 0
                {
                    DestroyMenu(intervals);
                }
            }
            let label = to_wide(match (cfg.lang, updating) {
                (Lang::Zh, false) => "检查更新",
                (_, false) => lang.t("Check for updates"),
                (Lang::Zh, true) => "正在处理更新…",
                (_, true) => lang.t("Update in progress…"),
            });
            AppendMenuW(
                menu,
                MF_STRING | if updating { MF_GRAYED } else { 0 },
                ID_MENU_UPDATE,
                label.as_ptr(),
            );
            if !sub_providers.is_null()
                && AppendMenuW(
                    menu,
                    MF_POPUP,
                    sub_providers as usize,
                    txt_providers.as_ptr(),
                ) == 0
            {
                DestroyMenu(sub_providers);
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            let cli_menu = CreatePopupMenu();
            if !cli_menu.is_null() {
                use crate::cli;

                for (id, cn, en) in [
                    (cli::OPEN, "打开管理面板", "Open manager"),
                    (cli::CHECK, "检查 CLI 更新", "Check CLI versions"),
                    (cli::ALL, "全部更新", "Update all"),
                    (cli::DAILY, "每日自动更新", "Daily auto-update"),
                ] {
                    let flags = if id == cli::DAILY {
                        chk(panel.daily)
                    } else {
                        MF_STRING
                    };
                    let disabled =
                        (panel.busy && id != cli::OPEN) || (id == cli::ALL && !panel.actionable());
                    AppendMenuW(
                        cli_menu,
                        flags | if disabled { MF_GRAYED } else { 0 },
                        id,
                        to_wide(lang.pair(cn, en)).as_ptr(),
                    );
                }
                if AppendMenuW(
                    menu,
                    MF_POPUP,
                    cli_menu as usize,
                    to_wide(lang.pair("CLI 管理", "CLI manager")).as_ptr(),
                ) == 0
                {
                    DestroyMenu(cli_menu);
                }
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            for (mode, id) in [
                (QuotaMode::Remaining, ID_MENU_REMAINING),
                (QuotaMode::Used, ID_MENU_USED),
            ] {
                let label = to_wide(mode.label(cfg.lang));
                AppendMenuW(menu, chk(cfg.quota_mode == mode), id, label.as_ptr());
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(
                menu,
                chk(cfg.theme == Theme::Glass),
                ID_MENU_THEME_GLASS,
                txt_glass.as_ptr(),
            );
            AppendMenuW(
                menu,
                chk(cfg.theme == Theme::GlassLight),
                ID_MENU_THEME_LIGHT,
                to_wide(if cfg.lang == Lang::Zh {
                    "风格: 浅色玻璃"
                } else {
                    lang.t("Theme: Light Glass")
                })
                .as_ptr(),
            );
            AppendMenuW(
                menu,
                chk(cfg.theme == Theme::PhantomComic),
                ID_MENU_THEME_PHANTOM_COMIC,
                txt_comic.as_ptr(),
            );
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            let languages = CreatePopupMenu();
            if !languages.is_null() {
                AppendMenuW(
                    languages,
                    chk(cfg.follow_system),
                    ID_MENU_LANG_BASE,
                    to_wide(lang.pair("跟随系统", "System default")).as_ptr(),
                );
                for (i, name) in crate::i18n::NAMES.iter().enumerate() {
                    AppendMenuW(
                        languages,
                        chk(!cfg.follow_system && i == lang as usize),
                        ID_MENU_LANG_BASE + 1 + i,
                        to_wide(name).as_ptr(),
                    );
                }
                if AppendMenuW(
                    menu,
                    MF_POPUP,
                    languages as usize,
                    to_wide(lang.pair("语言", "Language")).as_ptr(),
                ) == 0
                {
                    DestroyMenu(languages);
                }
            }
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(
                menu,
                chk(is_autostart_enabled()),
                ID_MENU_AUTOSTART,
                txt_auto.as_ptr(),
            );
            AppendMenuW(
                menu,
                MF_STRING,
                ID_MENU_PROJECT,
                to_wide(lang.pair("GitHub 项目主页", "GitHub project")).as_ptr(),
            );
            let mark = project_mark(menu, crate::dpi::tray_icon_size(self.hwnd));
            AppendMenuW(menu, MF_SEPARATOR, 0, std::ptr::null());
            AppendMenuW(
                menu,
                MF_STRING | if installing { MF_GRAYED } else { 0 },
                ID_MENU_EXIT,
                txt_exit.as_ptr(),
            );

            let mut pt = POINT { x: 0, y: 0 };
            GetCursorPos(&mut pt);
            SetForegroundWindow(self.hwnd);
            TrackPopupMenu(
                menu,
                TPM_RIGHTBUTTON | TPM_BOTTOMALIGN | TPM_RIGHTALIGN,
                pt.x,
                pt.y,
                0,
                self.hwnd,
                std::ptr::null(),
            );
            PostMessageW(self.hwnd, WM_NULL, 0, 0);
            DestroyMenu(menu);
            if !mark.is_null() {
                DeleteObject(mark);
            }
            self.menu_open.set(false);
        }
    }
}

impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            let mut nid = make_nid(self.hwnd, std::ptr::null_mut(), "");
            nid.uFlags &= NIF_GUID;
            Shell_NotifyIconW(NIM_DELETE, &mut nid);
            if !self.hicon.get().is_null() {
                DestroyIcon(self.hicon.get());
            }
        }
    }
}

fn make_nid(hwnd: HWND, hicon: HICON, tooltip: &str) -> NOTIFYICONDATAW {
    let mut nid: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    nid.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    nid.hWnd = hwnd;
    nid.uID = 1;
    nid.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    // Explorer binds a GUID to an executable path. Portable copies can move,
    // so reserve this stable identity for the registered installation only.
    static INSTALLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if *INSTALLED.get_or_init(crate::update::is_installed_copy) {
        nid.uFlags |= NIF_GUID;
        nid.guidItem = windows_sys::core::GUID::from_u128(0x7135276b_031b_41f9_8c68_8fe2e5d03c8a);
    }
    nid.uCallbackMessage = WM_TRAYICON;
    nid.hIcon = hicon;

    let wide: Vec<u16> = crate::model::truncate_utf16(tooltip, 127)
        .encode_utf16()
        .collect();
    for (i, ch) in wide.into_iter().enumerate() {
        nid.szTip[i] = ch;
    }
    nid
}

/// Render the Mac Graphite mark with the outer stroke acting as a quota gauge.
fn ring_pixels(size: i32, pct: Option<f64>, low: bool, mode: QuotaMode) -> Vec<u8> {
    let size = size.clamp(16, 64);
    const GRID: i32 = 4;
    const RADIUS: f32 = 11.2;
    const HALF_WIDTH: f32 = 1.75;
    use std::f32::consts::TAU;

    fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
        std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
    }

    let valid = pct.filter(|p| (0.0..=100.0).contains(p));
    let fraction = valid.map_or(0., |p| mode.percent(p) as f32 / 100.);
    let accent = match valid {
        Some(p) if p < 5. => [255., 129., 138.],
        Some(p) if p < 10. => [255., 181., 110.],
        _ => [114., 239., 206.],
    };
    let sweep = fraction * TAU;
    let (sin, cos) = sweep.sin_cos();
    let scale = 32.0 / size as f32;
    let mut pixels = vec![0u8; (size * size * 4) as usize];

    for y in 0..size {
        for x in 0..size {
            let mut sum = [0.0; 4];
            for sy in 0..GRID {
                let dy = (y as f32 + (sy as f32 + 0.5) / GRID as f32) * scale - 16.;
                let light = 0.5 - dy / 32.;
                for sx in 0..GRID {
                    let dx = (x as f32 + (sx as f32 + 0.5) / GRID as f32) * scale - 16.;
                    // Concentric fourth-power squircles form the thin silver lip.
                    let shell = dx.powi(4) + dy.powi(4);
                    if shell > 15.75_f32.powi(4) {
                        continue;
                    }
                    let rgb = if shell > 14.75_f32.powi(4) {
                        mix([74., 85., 106.], [192., 207., 228.], light * light)
                    } else {
                        let glass = mix(
                            [9., 10., 13.],
                            [52., 54., 59.],
                            (light - dx / 52.).clamp(0., 1.),
                        );
                        let distance = dx.hypot(dy);
                        let radial = (distance - RADIUS).abs();
                        // Outside the sweep, distance to the nearest endpoint
                        // gives round caps and keeps the halo wrapped around them.
                        let arc = if fraction == 0.0 {
                            f32::INFINITY
                        } else if dx.atan2(-dy).rem_euclid(TAU) <= sweep {
                            radial
                        } else {
                            dx.hypot(dy + RADIUS)
                                .min((dx - RADIUS * sin).hypot(dy + RADIUS * cos))
                        };
                        // Three spokes at 12, 2 and 4:30 mirror the desktop icon.
                        let spoke = [
                            (0., -1.),
                            (0.8660254, -0.5),
                            (
                                std::f32::consts::FRAC_1_SQRT_2,
                                std::f32::consts::FRAC_1_SQRT_2,
                            ),
                        ]
                        .iter()
                        .any(|&(x, y)| (dx * y - dy * x).abs() <= 1.35 && dx * x + dy * y >= 0.);
                        let dot = (dx - 10.).hypot(dy - 10.);
                        if low && dot < 4.4 {
                            if dot >= 3.15 {
                                glass
                            } else if valid.is_some_and(|p| p < 5.) {
                                [255., 129., 138.]
                            } else {
                                [255., 181., 110.]
                            }
                        } else if arc <= HALF_WIDTH {
                            accent
                        } else if radial <= HALF_WIDTH {
                            if valid.is_none() {
                                [228., 233., 240.]
                            } else {
                                [105., 119., 139.]
                            }
                        } else if (spoke && distance < RADIUS) || distance <= 1.35 {
                            [251., 252., 255.]
                        } else {
                            glass
                        }
                    };
                    sum[0] += rgb[2];
                    sum[1] += rgb[1];
                    sum[2] += rgb[0];
                    sum[3] += 255.;
                }
            }
            // Uncovered samples contribute transparent black, so the average
            // already includes coverage in all three color channels.
            let idx = ((y * size + x) * 4) as usize;
            let bgra = sum.map(|v| (v / (GRID * GRID) as f32).round() as u8);
            pixels[idx..idx + 4].copy_from_slice(&bgra);
        }
    }

    pixels
}

// GitHub Primer Octicons mark-github-16.svg, alpha masks at 100–200% DPI.
// https://github.com/primer/octicons (MIT, see github-license.txt).
unsafe fn project_mark(
    menu: windows_sys::Win32::UI::WindowsAndMessaging::HMENU,
    px: i32,
) -> windows_sys::Win32::Graphics::Gdi::HBITMAP {
    use windows_sys::Win32::Graphics::Gdi::{GetSysColor, COLOR_MENUTEXT};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SetMenuItemInfoW, MENUITEMINFOW, MIIM_BITMAP,
    };
    let (side, start) = match px {
        ..=17 => (16, 0),
        18..=21 => (20, 256),
        22..=25 => (24, 656),
        26..=29 => (28, 1232),
        _ => (32, 2016),
    };
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = side;
    bi.bmiHeader.biHeight = -side;
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    let mut bits = std::ptr::null_mut();
    let bmp = CreateDIBSection(
        std::ptr::null_mut(),
        &bi,
        DIB_RGB_COLORS,
        &mut bits,
        std::ptr::null_mut(),
        0,
    );
    if bmp.is_null() || bits.is_null() {
        return bmp;
    }
    let color = GetSysColor(COLOR_MENUTEXT);
    let mask: &[u8; 3040] = include_bytes!("github.alpha");
    for (i, &alpha) in mask[start..start + (side * side) as usize]
        .iter()
        .enumerate()
    {
        let a = u32::from(alpha);
        let channel = |shift: u32| ((color >> shift) & 255) * a / 255;
        bits.cast::<u32>()
            .add(i)
            .write((a << 24) | (channel(0) << 16) | (channel(8) << 8) | channel(16));
    }
    let mut item: MENUITEMINFOW = std::mem::zeroed();
    item.cbSize = std::mem::size_of::<MENUITEMINFOW>() as u32;
    item.fMask = MIIM_BITMAP;
    item.hbmpItem = bmp;
    SetMenuItemInfoW(menu, ID_MENU_PROJECT as u32, 0, &item);
    bmp
}

fn create_ring_icon_sized(size: i32, pct: Option<f64>, low: bool, mode: QuotaMode) -> HICON {
    let size = size.clamp(16, 64);
    let pixels = ring_pixels(size, pct, low, mode);
    unsafe {
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        bi.bmiHeader.biWidth = size;
        bi.bmiHeader.biHeight = -size; // top-down
        bi.bmiHeader.biPlanes = 1;
        bi.bmiHeader.biBitCount = 32;
        bi.bmiHeader.biCompression = BI_RGB;

        let mut bits: *mut c_void = std::ptr::null_mut();
        let color_bmp = CreateDIBSection(
            std::ptr::null_mut(),
            &bi,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if color_bmp.is_null() || bits.is_null() {
            if !color_bmp.is_null() {
                DeleteObject(color_bmp);
            }
            return std::ptr::null_mut();
        }
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits as *mut u8, pixels.len());

        let mask_stride = ((size + 15) / 16) * 2;
        let mask_bits = vec![0u8; (mask_stride * size) as usize];
        let mask_bmp = CreateBitmap(size, size, 1, 1, mask_bits.as_ptr().cast());
        if mask_bmp.is_null() {
            DeleteObject(color_bmp);
            return std::ptr::null_mut();
        }
        let ii = ICONINFO {
            fIcon: 1,
            xHotspot: 0,
            yHotspot: 0,
            hbmMask: mask_bmp,
            hbmColor: color_bmp,
        };
        let icon = CreateIconIndirect(&ii);
        DeleteObject(color_bmp as _);
        DeleteObject(mask_bmp as _);
        icon
    }
}

#[derive(Debug, PartialEq)]
enum Startup {
    Off,
    Current,
    Occupied,
}

fn classify_startup(command: &[u16], exe: &std::path::Path) -> Startup {
    use std::os::windows::ffi::OsStrExt;
    let path: Vec<_> = exe.as_os_str().encode_wide().collect();
    let quoted = [vec![34], path.clone(), vec![34]].concat();
    if command == path || command == quoted {
        Startup::Current
    } else {
        Startup::Occupied
    }
}

fn startup_state(
    key: windows_sys::Win32::System::Registry::HKEY,
    exe: &std::path::Path,
) -> Startup {
    use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_SUCCESS};
    let mut data = [0u16; 1024];
    let mut size = std::mem::size_of_val(&data) as u32;
    let mut kind = 0;
    let result = unsafe {
        RegQueryValueExW(
            key,
            to_wide(RUN_VALUE).as_ptr(),
            std::ptr::null_mut(),
            &mut kind,
            data.as_mut_ptr().cast(),
            &mut size,
        )
    };
    match result {
        ERROR_FILE_NOT_FOUND => Startup::Off,
        ERROR_SUCCESS if kind == REG_SZ && size >= 2 && size % 2 == 0 => {
            let command = &data[..size as usize / 2];
            classify_startup(command.strip_suffix(&[0]).unwrap_or(command), exe)
        }
        _ => Startup::Occupied,
    }
}

pub fn is_autostart_enabled() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    unsafe {
        let mut key = std::ptr::null_mut();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            to_wide(RUN_SUBKEY).as_ptr(),
            0,
            KEY_READ,
            &mut key,
        ) != 0
        {
            return false;
        }
        let state = startup_state(key, &exe);
        RegCloseKey(key);
        state == Startup::Current
    }
}

pub fn toggle_autostart(lang: Lang) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONWARNING};
    let Ok(exe) = std::env::current_exe() else {
        return;
    };
    unsafe {
        let mut key = std::ptr::null_mut();
        if RegCreateKeyExW(
            HKEY_CURRENT_USER,
            to_wide(RUN_SUBKEY).as_ptr(),
            0,
            std::ptr::null(),
            0,
            KEY_READ | KEY_WRITE,
            std::ptr::null(),
            &mut key,
            std::ptr::null_mut(),
        ) != 0
        {
            return;
        }
        let val = to_wide(RUN_VALUE);
        match startup_state(key, &exe) {
            Startup::Current => {
                RegDeleteValueW(key, val.as_ptr());
            }
            Startup::Off => {
                let wide: Vec<u16> = std::iter::once(34)
                    .chain(exe.as_os_str().encode_wide())
                    .chain([34, 0])
                    .collect();
                RegSetValueExW(
                    key,
                    val.as_ptr(),
                    0,
                    REG_SZ,
                    wide.as_ptr().cast(),
                    (wide.len() * 2) as u32,
                );
            }
            Startup::Occupied => {
                let msg = if lang != Lang::Zh {
                    lang.t("Another startup command uses TokenTray. Disable it in the original copy first.")
                } else {
                    "TokenTray 已有其他启动命令，请先在原副本中关闭开机自启。"
                };
                MessageBoxW(
                    std::ptr::null_mut(),
                    to_wide(msg).as_ptr(),
                    to_wide("TokenTray").as_ptr(),
                    MB_ICONWARNING,
                );
            }
        }
        RegCloseKey(key);
    }
}

#[test]
fn startup_only_owns_the_current_executable() {
    let exe = std::path::Path::new(r"C:\App Folder\token-tray.exe");
    for (cmd, expected) in [
        (r#""C:\App Folder\token-tray.exe""#, Startup::Current),
        (r"C:\App Folder\token-tray.exe", Startup::Current),
        (r#""D:\portable\token-tray.exe""#, Startup::Occupied),
        (
            r#""C:\App Folder\token-tray.exe" --other"#,
            Startup::Occupied,
        ),
        ("", Startup::Occupied),
    ] {
        assert_eq!(
            classify_startup(&cmd.encode_utf16().collect::<Vec<_>>(), exe),
            expected
        );
    }
}
#[test]
fn tooltip_avoids_split_surrogates() {
    let tip = format!("{}😀", "a".repeat(126));
    let nid = make_nid(std::ptr::null_mut(), std::ptr::null_mut(), &tip);
    let units = nid.szTip;
    assert_eq!(units[126..], [0, 0]);
}

#[test]
fn ring_icons_are_owned() {
    for (pct, low) in [
        (None, false),
        (Some(0.0), false),
        (Some(100.0), false),
        (Some(82.0), true),
    ] {
        for mode in [QuotaMode::Remaining, QuotaMode::Used] {
            for size in [16, 20, 24, 32, 48, 64] {
                let icon = create_ring_icon_sized(size, pct, low, mode);
                assert!(!icon.is_null());
                assert_ne!(unsafe { DestroyIcon(icon) }, 0);
            }
        }
    }
}

#[test]
fn tray_gauge_preserves_the_mark_and_reverses_only_the_sweep() {
    let at = |pct, mode| ring_pixels(32, pct, false, mode);
    let remaining = at(Some(25.), QuotaMode::Remaining);
    let used = at(Some(25.), QuotaMode::Used);
    let center = 4 * (16 * 32 + 16);
    let bottom = 4 * (27 * 32 + 16);
    assert_eq!(&remaining[center..center + 4], &[255, 252, 251, 255]);
    assert_eq!(&used[center..center + 4], &remaining[center..center + 4]);
    assert_ne!(&remaining[bottom..bottom + 4], &used[bottom..bottom + 4]);
    assert_eq!(
        at(None, QuotaMode::Used),
        at(Some(f64::NAN), QuotaMode::Remaining)
    );
}
