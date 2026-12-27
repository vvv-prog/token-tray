use super::{Error, Result};
use crate::tray::to_wide;
use std::collections::BTreeMap;
use windows_sys::Win32::{
    Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS},
    System::Registry::*,
};

const KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Uninstall\TokenTray.Windows.x64_is1";
#[derive(Debug, PartialEq)]
pub(super) struct Registration(pub BTreeMap<String, (u32, Vec<u8>)>);
struct Key(HKEY);
impl Drop for Key {
    fn drop(&mut self) {
        unsafe {
            RegCloseKey(self.0);
        }
    }
}
impl Registration {
    pub fn read() -> Result<Option<Self>> {
        unsafe {
            let mut h = std::ptr::null_mut();
            match RegOpenKeyExW(
                HKEY_CURRENT_USER,
                to_wide(KEY).as_ptr(),
                0,
                KEY_READ | KEY_WOW64_64KEY,
                &mut h,
            ) {
                ERROR_FILE_NOT_FOUND => return Ok(None),
                0 => {}
                _ => return Err(Error::Ownership),
            }
            let key = Key(h);
            let mut values = BTreeMap::new();
            for i in 0..512 {
                let mut name = [0u16; 1024];
                let mut data = vec![0; 65536];
                let (mut n, mut len, mut kind) = (name.len() as u32, data.len() as u32, 0);
                match RegEnumValueW(
                    key.0,
                    i,
                    name.as_mut_ptr(),
                    &mut n,
                    std::ptr::null_mut(),
                    &mut kind,
                    data.as_mut_ptr(),
                    &mut len,
                ) {
                    ERROR_NO_MORE_ITEMS => return Ok(Some(Self(values))),
                    0 => {}
                    _ => return Err(Error::Ownership),
                }
                data.truncate(len as usize);
                values.insert(
                    String::from_utf16(&name[..n as usize]).map_err(|_| Error::Ownership)?,
                    (kind, data),
                );
            }
            Err(Error::Ownership)
        }
    }
    pub fn string(&self, name: &str) -> Result<String> {
        let (kind, data) = self.0.get(name).ok_or(Error::Ownership)?;
        if *kind != REG_SZ || data.len() % 2 != 0 {
            return Err(Error::Ownership);
        }
        let units = data
            .chunks_exact(2)
            .map(|v| u16::from_le_bytes([v[0], v[1]]))
            .collect::<Vec<_>>();
        String::from_utf16(&units)
            .map(|s| s.trim_end_matches('\0').to_string())
            .map_err(|_| Error::Ownership)
    }
    pub fn restore(&self) -> Result<()> {
        let now = Self::read()?;
        unsafe {
            let mut h = std::ptr::null_mut();
            if RegCreateKeyExW(
                HKEY_CURRENT_USER,
                to_wide(KEY).as_ptr(),
                0,
                std::ptr::null(),
                0,
                KEY_SET_VALUE | KEY_WOW64_64KEY,
                std::ptr::null(),
                &mut h,
                std::ptr::null_mut(),
            ) != 0
            {
                return Err(Error::Disk);
            }
            let key = Key(h);
            if let Some(now) = now {
                for name in now.0.keys().filter(|n| !self.0.contains_key(*n)) {
                    if RegDeleteValueW(key.0, to_wide(name).as_ptr()) != 0 {
                        return Err(Error::Disk);
                    }
                }
            }
            for (name, (kind, data)) in &self.0 {
                if RegSetValueExW(
                    key.0,
                    to_wide(name).as_ptr(),
                    0,
                    *kind,
                    data.as_ptr(),
                    data.len() as u32,
                ) != 0
                {
                    return Err(Error::Disk);
                }
            }
        }
        if Self::read()?.as_ref() != Some(self) {
            return Err(Error::Disk);
        }
        Ok(())
    }
}
