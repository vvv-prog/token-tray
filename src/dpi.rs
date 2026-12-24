use std::ffi::c_void;
use windows_sys::Win32::Foundation::{FreeLibrary, HWND};
use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, HMONITOR, LOGPIXELSX};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};

pub const BASE_DPI: u32 = 96;
const SM_CXSMICON: i32 = 49;
const MDT_EFFECTIVE_DPI: u32 = 0;
const PROCESS_PER_MONITOR_DPI_AWARE: i32 = 2;

fn wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Enable Per-Monitor V2 DPI awareness before creating any windows.
pub fn enable_dpi_awareness() {
    unsafe {
        let user32_name = wide_null("user32.dll");
        let user32 = GetModuleHandleW(user32_name.as_ptr());
        if !user32.is_null() {
            if let Some(proc) = GetProcAddress(user32, b"SetProcessDpiAwarenessContext\0".as_ptr())
            {
                type FnType = unsafe extern "system" fn(*mut c_void) -> i32;
                let func: FnType = std::mem::transmute(proc);
                // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 = (DPI_AWARENESS_CONTEXT)-4
                if func(-4isize as *mut c_void) != 0 {
                    return;
                }
            }
        }

        let shcore_name = wide_null("shcore.dll");
        let shcore = LoadLibraryW(shcore_name.as_ptr());
        if !shcore.is_null() {
            let ok = if let Some(proc) = GetProcAddress(shcore, b"SetProcessDpiAwareness\0".as_ptr())
            {
                type FnType = unsafe extern "system" fn(i32) -> i32;
                let func: FnType = std::mem::transmute(proc);
                // S_OK (0) or E_ACCESSDENIED (already set)
                let hr = func(PROCESS_PER_MONITOR_DPI_AWARE);
                hr == 0 || hr == -2147024891
            } else {
                false
            };
            FreeLibrary(shcore);
            if ok {
                return;
            }
        }

        if !user32.is_null() {
            if let Some(proc) = GetProcAddress(user32, b"SetProcessDPIAware\0".as_ptr()) {
                type FnType = unsafe extern "system" fn() -> i32;
                let func: FnType = std::mem::transmute(proc);
                let _ = func();
            }
        }
    }
}

pub fn system_dpi() -> u32 {
    unsafe {
        let user32_name = wide_null("user32.dll");
        let user32 = GetModuleHandleW(user32_name.as_ptr());
        if !user32.is_null() {
            if let Some(proc) = GetProcAddress(user32, b"GetDpiForSystem\0".as_ptr()) {
                type FnType = unsafe extern "system" fn() -> u32;
                let func: FnType = std::mem::transmute(proc);
                let dpi = func();
                if dpi >= BASE_DPI {
                    return dpi;
                }
            }
        }
        let hdc = GetDC(std::ptr::null_mut());
        if !hdc.is_null() {
            let dpi = GetDeviceCaps(hdc, LOGPIXELSX as i32);
            ReleaseDC(std::ptr::null_mut(), hdc);
            if dpi >= BASE_DPI as i32 {
                return dpi as u32;
            }
        }
        BASE_DPI
    }
}

pub fn window_dpi(hwnd: HWND) -> u32 {
    if !hwnd.is_null() {
        unsafe {
            let user32_name = wide_null("user32.dll");
            let user32 = GetModuleHandleW(user32_name.as_ptr());
            if !user32.is_null() {
                if let Some(proc) = GetProcAddress(user32, b"GetDpiForWindow\0".as_ptr()) {
                    type FnType = unsafe extern "system" fn(HWND) -> u32;
                    let func: FnType = std::mem::transmute(proc);
                    let dpi = func(hwnd);
                    if dpi >= BASE_DPI {
                        return dpi;
                    }
                }
            }
        }
    }
    system_dpi()
}

pub fn monitor_dpi(monitor: HMONITOR, fallback_hwnd: HWND) -> u32 {
    if !monitor.is_null() {
        unsafe {
            let shcore_name = wide_null("shcore.dll");
            let shcore = LoadLibraryW(shcore_name.as_ptr());
            if !shcore.is_null() {
                let mut dpi_x: u32 = 0;
                let mut dpi_y: u32 = 0;
                let ok =
                    if let Some(proc) = GetProcAddress(shcore, b"GetDpiForMonitor\0".as_ptr()) {
                        type FnType =
                            unsafe extern "system" fn(HMONITOR, u32, *mut u32, *mut u32) -> i32;
                        let func: FnType = std::mem::transmute(proc);
                        func(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) == 0
                            && dpi_x >= BASE_DPI
                    } else {
                        false
                    };
                FreeLibrary(shcore);
                if ok {
                    return dpi_x;
                }
            }
        }
    }
    window_dpi(fallback_hwnd)
}

pub fn tray_icon_size(hwnd: HWND) -> i32 {
    let dpi = window_dpi(hwnd);
    unsafe {
        let user32_name = wide_null("user32.dll");
        let user32 = GetModuleHandleW(user32_name.as_ptr());
        if !user32.is_null() {
            if let Some(proc) = GetProcAddress(user32, b"GetSystemMetricsForDpi\0".as_ptr()) {
                type FnType = unsafe extern "system" fn(i32, u32) -> i32;
                let func: FnType = std::mem::transmute(proc);
                let px = func(SM_CXSMICON, dpi);
                if px > 0 {
                    return px.clamp(16, 64);
                }
            }
        }
    }
    scale(16, dpi).clamp(16, 64)
}

#[inline]
pub fn scale(logical: i32, dpi: u32) -> i32 {
    if dpi == BASE_DPI {
        logical
    } else {
        ((logical as f64) * dpi as f64 / BASE_DPI as f64).round() as i32
    }
}

#[inline]
pub fn scale_f32(logical: f32, dpi: u32) -> f32 {
    if dpi == BASE_DPI {
        logical
    } else {
        logical * dpi as f32 / BASE_DPI as f32
    }
}

#[inline]
pub fn scale_f64(logical: f64, dpi: u32) -> f64 {
    if dpi == BASE_DPI {
        logical
    } else {
        logical * dpi as f64 / BASE_DPI as f64
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaling_identity_and_hidpi() {
        assert_eq!(scale(384, 96), 384);
        assert_eq!(scale(384, 144), 576);
        assert_eq!(scale(384, 192), 768);
        assert_eq!(scale(-12, 144), -18);
        assert_eq!(scale_f32(10.0, 144), 15.0);
        assert_eq!(scale_f64(12.0, 144), 18.0);
    }
}
