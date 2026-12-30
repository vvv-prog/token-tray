//! Per-user, provider-bound DPAPI records. An unreadable record never falls through.
use crate::{config::Lang, providers::local_appdata_dir, tray::to_wide};
use std::{
    fs,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::atomic::{AtomicUsize, Ordering},
};
use windows_sys::Win32::{
    Foundation::{LocalFree, HWND},
    Security::Cryptography::*,
    UI::WindowsAndMessaging::*,
};

pub const IDS: [&str; 3] = ["minimax", "deepseek", "glm"];
const SITES: [&[&str]; 3] = [
    &["https://api.minimax.io", "https://api.minimax.cn"],
    &["https://api.deepseek.com"],
    &["https://api.z.ai", "https://open.bigmodel.cn"],
];
static GENERATION: AtomicUsize = AtomicUsize::new(0);
pub fn generation() -> usize {
    GENERATION.load(Ordering::SeqCst)
}

#[derive(Default)]
pub struct Settings {
    // 0 auto, 1 protected key, 2 environment/legacy only, 3 explicit CLI/plugin
    pub source: usize,
    pub site: usize,
    pub key: String,
}
impl Settings {
    pub fn base(&self, id: &str) -> Option<&'static str> {
        let i = IDS.iter().position(|&s| s == id)?;
        SITES[i].get(self.site.checked_sub(1)?).copied()
    }
    fn valid(&self, id: &str) -> bool {
        match self.source {
            0 | 2 => self.site == 0 && self.key.is_empty(),
            1 => {
                self.base(id).is_some()
                    && !self.key.is_empty()
                    && self.key.len() <= 1024
                    && self.key.bytes().all(|c| c.is_ascii_graphic())
                    && !(id == "minimax" && self.key.starts_with("sk-api-"))
            }
            3 => id != "glm" && self.base(id).is_some() && self.key.is_empty(),
            _ => false,
        }
    }
}

fn crypt(mut bytes: Vec<u8>, encrypt: bool) -> Option<Vec<u8>> {
    unsafe {
        let input = CRYPT_INTEGER_BLOB {
            cbData: bytes.len().try_into().ok()?,
            pbData: bytes.as_mut_ptr(),
        };
        let mut out = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: null_mut(),
        };
        let flags = CRYPTPROTECT_UI_FORBIDDEN;
        let ok = if encrypt {
            CryptProtectData(&input, null(), null(), null(), null(), flags, &mut out)
        } else {
            CryptUnprotectData(&input, null_mut(), null(), null(), null(), flags, &mut out)
        };
        bytes.fill(0);
        if ok == 0 || out.pbData.is_null() {
            return None;
        }
        let slice = std::slice::from_raw_parts_mut(out.pbData, out.cbData as usize);
        let result = slice.to_vec();
        slice.fill(0);
        LocalFree(out.pbData as _);
        Some(result)
    }
}
fn path(id: &str) -> Option<PathBuf> {
    let root = if cfg!(test) {
        std::env::temp_dir().join(format!("token-tray-accounts-{}", std::process::id()))
    } else {
        local_appdata_dir()?
    };
    Some(root.join("token-tray").join(format!("{id}.dpapi"))).filter(|p| p.is_absolute())
}
fn load(p: &Path, id: &str) -> Option<Settings> {
    if !p.try_exists().ok()? {
        return Some(Settings::default());
    }
    if fs::metadata(p).ok()?.len() > 16384 {
        return None;
    }
    let mut data = crypt(fs::read(p).ok()?, false)?;
    let parsed = serde_json::from_slice(&data);
    data.fill(0);
    let v: serde_json::Value = parsed.ok()?;
    if v["provider"] != id {
        return None;
    }
    let s = Settings {
        source: v["source"].as_u64()? as usize,
        site: v["site"].as_u64()? as usize,
        key: v["key"].as_str()?.into(),
    };
    s.valid(id).then_some(s)
}
pub fn read(id: &str) -> Option<Settings> {
    load(&path(id)?, id)
}
fn store(p: &Path, id: &str, s: Option<&Settings>) -> Option<()> {
    if let Some(s) = s {
        if !s.valid(id) {
            return None;
        }
        let data = serde_json::json!({"provider":id,"source":s.source,"site":s.site,"key":s.key});
        let sealed = crypt(serde_json::to_vec(&data).ok()?, true)?;
        fs::create_dir_all(p.parent()?).ok()?;
        let tmp = p.with_extension(format!("{}.tmp", std::process::id()));
        use std::io::Write;
        let mut f = fs::File::create_new(&tmp).ok()?;
        let result = f.write_all(&sealed).and_then(|_| f.sync_all());
        drop(f);
        if result.and_then(|_| fs::rename(&tmp, p)).is_err() {
            let _ = fs::remove_file(tmp);
            return None;
        }
    } else if p.try_exists().ok()? {
        fs::remove_file(p).ok()?
    }
    Some(())
}

pub fn title(l: Lang) -> &'static str {
    l.pair("额度账户", "Quota accounts")
}
fn refresh(owner: HWND, changed: Option<&str>) {
    crate::APP_CTX.with(|cell| {
        let Some(ctx) = cell.borrow().clone() else {
            return;
        };
        if let Some(id) = changed {
            let _cfg = ctx.config.lock().unwrap_or_else(|e| e.into_inner());
            ctx.tray.forget(id);
            GENERATION.fetch_add(1, Ordering::SeqCst);
            ctx.state
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .retain(|s| s.id != id);
            unsafe {
                PostMessageW(owner, crate::WM_DATA_UPDATED, 0, 0);
            }
        }
        ctx.refresh(changed.is_some());
    })
}

// A standard modal dialog uses dialog units, the system font and native tab traversal.
thread_local! {static DIALOG:std::cell::Cell<HWND>=const{std::cell::Cell::new(null_mut())};}
pub unsafe fn show(owner: HWND, lang: Lang) -> isize {
    let existing = DIALOG.get();
    if !existing.is_null() {
        SetForegroundWindow(existing);
        return 0;
    }
    let style = WS_CAPTION | WS_SYSMENU | WS_POPUP | DS_CENTER as u32 | DS_SETFONT as u32;
    let mut template = vec![
        style as u16,
        (style >> 16) as u16,
        0,
        0,
        0,
        0,
        0,
        455,
        173,
        0,
        0,
    ];
    template.extend(to_wide(title(lang)));
    template.push(9);
    template.extend(to_wide("Segoe UI"));
    let mut aligned = vec![0u32; template.len().div_ceil(2)];
    std::ptr::copy_nonoverlapping(
        template.as_ptr(),
        aligned.as_mut_ptr().cast(),
        template.len(),
    );
    DialogBoxIndirectParamW(
        null_mut(),
        aligned.as_ptr().cast(),
        owner,
        Some(dialog),
        lang as isize,
    )
}

fn status(id: &str, l: Lang) -> String {
    crate::APP_CTX.with(|cell| {
        let Some(ctx) = cell.borrow().clone() else {
            return String::new();
        };
        if !ctx
            .config
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .is_provider_enabled(id)
        {
            return l.pair("已禁用", "Disabled").into();
        }
        let state = ctx.state.lock().unwrap_or_else(|e| e.into_inner());
        state
            .iter()
            .find(|s| s.id == id)
            .map(|s| crate::model::localize_note(&s.note, l))
            .unwrap_or_else(|| l.pair("未配置", "Not configured").into())
    })
}
unsafe fn select(h: HWND, id: i32, index: usize) {
    SendDlgItemMessageW(h, id, CB_SETCURSEL, index, 0);
}
unsafe fn index(h: HWND, id: i32) -> usize {
    SendDlgItemMessageW(h, id, CB_GETCURSEL, 0, 0) as usize
}
unsafe fn update_row(h: HWND, i: usize, reset: bool) {
    let n = 100 + i as i32 * 10;
    let id = IDS[i];
    if reset {
        let s = read(id).unwrap_or_default();
        select(h, n, s.source);
        select(h, n + 1, s.site);
    }
    let src = index(h, n);
    if src == 0 || src == 2 {
        select(h, n + 1, 0)
    } else if id == "deepseek" {
        select(h, n + 1, 1)
    }
    for (k, enabled) in [(1, matches!(src, 1 | 3) && id != "deepseek"), (2, src == 1)] {
        windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow(
            GetDlgItem(h, n + k),
            enabled as i32,
        );
    }
    SetDlgItemTextW(h, n + 2, to_wide("").as_ptr());
}
unsafe extern "system" fn dialog(h: HWND, msg: u32, w: usize, p: isize) -> isize {
    if msg == WM_INITDIALOG {
        DIALOG.set(h);
        SetWindowLongPtrW(h, GWLP_USERDATA, p);
    }
    if msg == WM_DESTROY {
        DIALOG.set(null_mut());
        return 0;
    }
    let l = crate::i18n::LANGS
        .get(GetWindowLongPtrW(h, GWLP_USERDATA) as usize)
        .copied()
        .unwrap_or(Lang::En);
    if msg == WM_INITDIALOG {
        let add = |class: &str,
                   text: &str,
                   id: i32,
                   x: i32,
                   y: i32,
                   width: i32,
                   height: i32,
                   style: u32| {
            let mut r = windows_sys::Win32::Foundation::RECT {
                left: x,
                top: y,
                right: x + width,
                bottom: y + height,
            };
            MapDialogRect(h, &mut r);
            let ctrl = CreateWindowExW(
                0,
                to_wide(class).as_ptr(),
                to_wide(text).as_ptr(),
                WS_CHILD | WS_VISIBLE | style,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                h,
                id as _,
                null_mut(),
                null(),
            );
            SendMessageW(
                ctrl,
                WM_SETFONT,
                SendMessageW(h, WM_GETFONT, 0, 0) as usize,
                1,
            );
        };
        for (x, label) in [
            (65, l.pair("来源", "Source")),
            (168, l.pair("站点", "Site")),
            (264, l.pair("新密钥", "New key")),
        ] {
            add("STATIC", label, -1, x, 9, 88, 12, 0);
        }
        let auto = l.pair("自动", "Automatic");
        for (i, name) in ["MiniMax", "DeepSeek", "GLM"].iter().enumerate() {
            let n = 100 + i as i32 * 10;
            let y = 24 + i as i32 * 29;
            add("STATIC", name, -1, 9, y + 2, 54, 13, 0);
            let mut sources = vec![
                auto,
                l.pair("密钥", "API key"),
                l.pair("环境 / 文件", "Env / file"),
            ];
            if i < 2 {
                sources.push(if i == 0 { "mmx" } else { "DSH" })
            }
            let mut sites = vec![auto];
            sites.extend(SITES[i].iter().map(|s| s.trim_start_matches("https://")));
            for (k, x, width, items) in [(0, 65, 99, sources), (1, 168, 92, sites)] {
                add(
                    "COMBOBOX",
                    "",
                    n + k,
                    x,
                    y,
                    width,
                    92,
                    WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32,
                );
                for item in items {
                    SendDlgItemMessageW(h, n + k, CB_ADDSTRING, 0, to_wide(item).as_ptr() as isize);
                }
            }
            add(
                "EDIT",
                "",
                n + 2,
                264,
                y,
                65,
                15,
                WS_TABSTOP | WS_BORDER | (ES_PASSWORD | ES_AUTOHSCROLL) as u32,
            );
            SendDlgItemMessageW(h, n + 2, 0x00c5, 1025, 0);
            add(
                "BUTTON",
                l.pair("保存", "Save"),
                n + 3,
                333,
                y - 1,
                56,
                17,
                WS_TABSTOP,
            );
            add(
                "BUTTON",
                l.pair("清除", "Clear"),
                n + 4,
                392,
                y - 1,
                56,
                17,
                WS_TABSTOP,
            );
            update_row(h, i, true);
            add("STATIC", &status(IDS[i], l), n + 5, 65, y + 16, 350, 12, 0);
        }
        add(
            "STATIC",
            l.pair(
                "清除后恢复自动选择。环境变量和旧文件不变。",
                "Clear restores automatic selection. Environment and legacy files stay unchanged.",
            ),
            -1,
            9,
            113,
            410,
            25,
            0,
        );
        add("STATIC", "", 201, 9, 145, 250, 20, 0);
        add(
            "BUTTON",
            l.pair("立即刷新", "Refresh"),
            200,
            265,
            142,
            73,
            20,
            WS_TABSTOP,
        );
        add(
            "BUTTON",
            l.pair("关闭", "Close"),
            2,
            344,
            142,
            76,
            20,
            WS_TABSTOP,
        );
        #[cfg(test)]
        PostMessageW(h, WM_APP + 80, 0, 0);
        return 1;
    }
    #[cfg(test)]
    if msg == WM_APP + 80 {
        let valid = exercise_dialog(h);
        EndDialog(h, valid as isize);
        return 1;
    }
    if msg != WM_COMMAND {
        return 0;
    }
    let cmd = (w & 65535) as i32;
    if cmd == 2 {
        EndDialog(h, 0);
        return 1;
    }
    if cmd == 200 {
        refresh(GetParent(h), None);
        EndDialog(h, 0);
        return 1;
    }
    if !(100..130).contains(&cmd) {
        return 0;
    }
    let i = ((cmd - 100) / 10) as usize;
    let id = IDS[i];
    let n = cmd - cmd % 10;
    if cmd == n && w >> 16 == CBN_SELCHANGE as usize {
        update_row(h, i, false);
    }
    if cmd == n + 1 && w >> 16 == CBN_SELCHANGE as usize {
        SetDlgItemTextW(h, n + 2, to_wide("").as_ptr());
    }
    if matches!(cmd % 10, 3 | 4) && w >> 16 == 0 {
        let mut buf = [0u16; 1026];
        let len = GetDlgItemTextW(h, n + 2, buf.as_mut_ptr(), 1026);
        let s = Settings {
            source: index(h, n),
            site: index(h, n + 1),
            key: String::from_utf16_lossy(&buf[..len as usize]).trim().into(),
        };
        buf.fill(0);
        let ok = path(id)
            .and_then(|p| store(&p, id, (cmd % 10 == 3).then_some(&s)))
            .is_some();
        let status = if ok {
            update_row(h, i, true);
            SetDlgItemTextW(h, n + 5, to_wide("").as_ptr());
            refresh(GetParent(h), Some(id));
            if cmd % 10 == 4 {
                l.pair("已清除并请求刷新", "Cleared · refresh requested")
            } else {
                l.pair("已保存并请求刷新", "Saved · refresh requested")
            }
        } else {
            l.pair(
                "保存失败，请检查站点和密钥",
                "Save failed. Check site and key.",
            )
        };
        SetDlgItemTextW(h, 201, to_wide(&format!("{id} · {status}")).as_ptr());
    }
    0
}

#[cfg(test)]
unsafe fn exercise_dialog(h: HWND) -> bool {
    if DIALOG.get() != h || show(h, Lang::En) != 0 {
        return false;
    }
    let lang = crate::i18n::LANGS[GetWindowLongPtrW(h, GWLP_USERDATA) as usize];
    for (i, id) in IDS.iter().enumerate() {
        let n = 100 + i as i32 * 10;
        let Some(p) = path(id) else { return false };
        if GetWindowLongW(GetDlgItem(h, n + 2), GWL_STYLE) & ES_PASSWORD == 0 {
            return false;
        }
        select(h, n, 1);
        SendMessageW(
            h,
            WM_COMMAND,
            n as usize | ((CBN_SELCHANGE as usize) << 16),
            0,
        );
        select(h, n + 1, 1);
        SetDlgItemTextW(h, n + 2, to_wide("synthetic-example").as_ptr());
        SendMessageW(h, WM_COMMAND, (n + 3) as usize, 0);
        if !read(id).is_some_and(|s| s.key == "synthetic-example" && s.site == 1 && s.source == 1)
            || GetWindowTextLengthW(GetDlgItem(h, n + 2)) != 0
            || fs::read(&p).is_ok_and(|b| b.windows(9).any(|v| v == b"synthetic"))
            || load(&p, IDS[(i + 1) % 3]).is_some()
        {
            return false;
        }
        if fs::write(&p, b"corrupt").is_err() || read(id).is_some() {
            return false;
        }
        SendMessageW(h, WM_COMMAND, (n + 4) as usize, 0);
        let mut text = [0u16; 256];
        let len = GetDlgItemTextW(h, 201, text.as_mut_ptr(), 256) as usize;
        if !String::from_utf16_lossy(&text[..len])
            .contains(lang.pair("已清除并请求刷新", "Cleared · refresh requested"))
        {
            return false;
        }
        if p.exists() || index(h, n) != 0 {
            return false;
        }
    }
    true
}
#[test]
fn native_account_dialog_all_languages() {
    for l in crate::i18n::LANGS {
        assert_eq!(unsafe { show(null_mut(), l) }, 1, "{l:?}");
        assert!(DIALOG.get().is_null());
    }
}
#[test]
fn reject_wrong_origin_and_bad_secrets() {
    for (id, site, key) in [
        ("minimax", 0, "a"),
        ("minimax", 1, "sk-api-dummy"),
        ("deepseek", 2, "a"),
        ("glm", 2, "a\rb"),
    ] {
        assert!(!Settings {
            source: 1,
            site,
            key: key.into()
        }
        .valid(id))
    }
}

#[test]
fn changed_account_discards_inflight_snapshots() {
    use std::sync::Mutex;
    let config = Mutex::new(crate::AppConfig::load_from(None));
    let state = Mutex::new(vec![]);
    crate::poll_once(&state, &config, |_, _| {
        GENERATION.fetch_add(1, Ordering::SeqCst);
        IDS.into_iter()
            .map(|id| crate::ProviderSnapshot {
                id,
                name: "previous",
                status: crate::model::ProviderStatus::Ok,
                lines: vec![],
                note: String::new(),
                fetched_at_ms: 0,
            })
            .collect()
    });
    assert!(state.lock().unwrap().is_empty())
}
