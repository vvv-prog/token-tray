use std::ffi::{c_char, c_int, c_void, CString};
use std::path::Path;
use std::sync::OnceLock;
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32,
};

const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;
const SQLITE_OPEN_READONLY: c_int = 0x0000_0001;
const SQLITE_DONE: c_int = 101;
const SQLITE_TRANSIENT: isize = -1;
const SQLITE_OPEN_NOMUTEX: c_int = 0x0000_8000;

type FnOpenV2 =
    unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int;
type FnCloseV2 = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnBusyTimeout = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type FnPrepareV2 = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    c_int,
    *mut *mut c_void,
    *mut *const c_char,
) -> c_int;
type FnBindText = unsafe extern "C" fn(*mut c_void, c_int, *const c_char, c_int, isize) -> c_int;
type FnStep = unsafe extern "C" fn(*mut c_void) -> c_int;
type FnColumnText = unsafe extern "C" fn(*mut c_void, c_int) -> *const u8;
type FnColumnBytes = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type FnFinalize = unsafe extern "C" fn(*mut c_void) -> c_int;

struct SqliteApi {
    open_v2: FnOpenV2,
    close_v2: FnCloseV2,
    busy_timeout: FnBusyTimeout,
    prepare_v2: FnPrepareV2,
    bind_text: FnBindText,
    step: FnStep,
    column_text: FnColumnText,
    column_bytes: FnColumnBytes,
    finalize: FnFinalize,
}

static API: OnceLock<Option<SqliteApi>> = OnceLock::new();

fn load_api() -> Option<&'static SqliteApi> {
    API.get_or_init(|| unsafe {
        let name: Vec<u16> = "winsqlite3.dll\0".encode_utf16().collect();
        let h = LoadLibraryExW(
            name.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        );
        if h.is_null() {
            return None;
        }
        macro_rules! sym {
            ($n:literal, $t:ty) => {{
                let p = GetProcAddress(h, concat!($n, "\0").as_ptr());
                match p {
                    Some(f) => std::mem::transmute::<_, $t>(f),
                    None => {
                        windows_sys::Win32::Foundation::FreeLibrary(h);
                        return None;
                    }
                }
            }};
        }
        Some(SqliteApi {
            open_v2: sym!("sqlite3_open_v2", FnOpenV2),
            close_v2: sym!("sqlite3_close_v2", FnCloseV2),
            busy_timeout: sym!("sqlite3_busy_timeout", FnBusyTimeout),
            prepare_v2: sym!("sqlite3_prepare_v2", FnPrepareV2),
            bind_text: sym!("sqlite3_bind_text", FnBindText),
            step: sym!("sqlite3_step", FnStep),
            column_text: sym!("sqlite3_column_text", FnColumnText),
            column_bytes: sym!("sqlite3_column_bytes", FnColumnBytes),
            finalize: sym!("sqlite3_finalize", FnFinalize),
        })
    })
    .as_ref()
}

pub struct SqliteConn {
    api: &'static SqliteApi,
    db: *mut c_void,
}

impl Drop for SqliteConn {
    fn drop(&mut self) {
        if !self.db.is_null() {
            unsafe {
                (self.api.close_v2)(self.db);
            }
        }
    }
}

impl SqliteConn {
    pub fn open_readonly(path: &Path, probe_sql: &str) -> Result<Self, String> {
        let api = load_api().ok_or_else(|| "winsqlite3.dll unavailable".to_string())?;
        // A live WAL database may change. immutable=1 would bypass locks and WAL updates.
        let path_str = path.to_str().ok_or("invalid database path")?;
        let conn = Self::open_raw(api, path_str, SQLITE_OPEN_READONLY | SQLITE_OPEN_NOMUTEX)?;
        conn.prepare(probe_sql)?.step()?;
        Ok(conn)
    }

    fn open_raw(api: &'static SqliteApi, path: &str, flags: c_int) -> Result<Self, String> {
        let c_path = CString::new(path).map_err(|_| "bad path")?;
        let mut db: *mut c_void = std::ptr::null_mut();
        let rc = unsafe { (api.open_v2)(c_path.as_ptr(), &mut db, flags, std::ptr::null()) };
        if rc != SQLITE_OK || db.is_null() {
            if !db.is_null() {
                unsafe {
                    (api.close_v2)(db);
                }
            }
            return Err(format!("sqlite3_open_v2 rc={rc}"));
        }
        let conn = Self { api, db };
        let rc = unsafe { (api.busy_timeout)(db, 50) };
        if rc != SQLITE_OK {
            return Err(format!("sqlite3_busy_timeout rc={rc}"));
        }
        Ok(conn)
    }

    fn prepare(&self, sql: &str) -> Result<StmtGuard<'_>, String> {
        let sql = CString::new(sql).map_err(|_| "invalid SQL")?;
        let mut stmt = std::ptr::null_mut();
        let rc = unsafe {
            (self.api.prepare_v2)(self.db, sql.as_ptr(), -1, &mut stmt, std::ptr::null_mut())
        };
        let guard = StmtGuard(self.api, stmt);
        if rc != SQLITE_OK || stmt.is_null() {
            return Err(format!("sqlite3_prepare_v2 rc={rc}"));
        }
        Ok(guard)
    }

    pub fn query_single_text(
        &self,
        sql: &str,
        bind1: Option<&str>,
    ) -> Result<Option<String>, String> {
        let stmt = self.prepare(sql)?;
        if let Some(text) = bind1 {
            let len = c_int::try_from(text.len()).map_err(|_| "binding too large")?;
            let rc = unsafe {
                (self.api.bind_text)(stmt.1, 1, text.as_ptr().cast(), len, SQLITE_TRANSIENT)
            };
            if rc != SQLITE_OK {
                return Err(format!("sqlite3_bind_text rc={rc}"));
            }
        }
        if !stmt.step()? {
            return Ok(None);
        }
        stmt.text_at(0)
    }

    pub fn query_texts(&self, sql: &str) -> Result<Vec<String>, String> {
        let stmt = self.prepare(sql)?;
        let mut out = Vec::new();
        while stmt.step()? {
            if let Some(value) = stmt.text_at(0)? {
                out.push(value);
            }
        }
        Ok(out)
    }

    pub fn query_workbuddy_latest(&self) -> Result<Option<(i64, i64)>, String> {
        let stmt =
            self.prepare("SELECT used, size FROM session_usage ORDER BY updated_at DESC LIMIT 1")?;
        if !stmt.step()? {
            return Ok(None);
        }
        let (used, size) = {
            // sqlite3_column_int64 silently coerces malformed text and NULL to zero.
            let counter = |index| -> Result<i64, String> {
                stmt.text_at(index)?
                    .ok_or("missing counter")?
                    .parse::<i64>()
                    .map_err(|_| "invalid counter".into())
            };
            (counter(0)?, counter(1)?)
        };
        if used < 0 || size <= 0 {
            return Err("invalid session counters".into());
        }
        Ok(Some((used, size)))
    }
}

struct StmtGuard<'a>(&'a SqliteApi, *mut c_void);
impl StmtGuard<'_> {
    fn step(&self) -> Result<bool, String> {
        match unsafe { (self.0.step)(self.1) } {
            SQLITE_ROW => Ok(true),
            SQLITE_DONE => Ok(false),
            rc => Err(format!("sqlite3_step rc={rc}")),
        }
    }

    fn text_at(&self, index: c_int) -> Result<Option<String>, String> {
        unsafe {
            let p = (self.0.column_text)(self.1, index);
            if p.is_null() {
                return Ok(None);
            }
            let len = (self.0.column_bytes)(self.1, index);
            let bytes = std::slice::from_raw_parts(p, len as usize);
            let text = std::str::from_utf8(bytes).map_err(|_| "invalid SQLite UTF-8")?;
            Ok((!text.is_empty()).then(|| text.to_owned()))
        }
    }
}
impl Drop for StmtGuard<'_> {
    fn drop(&mut self) {
        if !self.1.is_null() {
            unsafe {
                (self.0.finalize)(self.1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn workbuddy_empty_invalid_and_overrun() {
        let db = SqliteConn::open_raw(load_api().unwrap(), ":memory:", 6).unwrap();
        db.query_texts("CREATE TABLE session_usage(used,size,updated_at)")
            .unwrap();
        assert_eq!(db.query_workbuddy_latest().unwrap(), None);
        db.query_texts("INSERT INTO session_usage VALUES ('bad',100,1)")
            .unwrap();
        assert!(db.query_workbuddy_latest().is_err());
        db.query_texts("INSERT INTO session_usage VALUES (110,100,2)")
            .unwrap();
        assert_eq!(db.query_workbuddy_latest().unwrap(), Some((110, 100)));
    }
    #[test]
    fn binding_and_step_errors() {
        let db = SqliteConn::open_raw(load_api().unwrap(), ":memory:", 2 | 4).unwrap();
        let text = "测试\0tail";
        assert_eq!(
            db.query_single_text("SELECT ?1", Some(text))
                .unwrap()
                .as_deref(),
            Some(text)
        );
        assert!(db.query_single_text("SELECT 1", Some("extra")).is_err());
        assert!(db
            .query_texts("SELECT 'ok' UNION ALL SELECT abs(-9223372036854775808)")
            .is_err());
        assert!(db.query_texts("SELECT CAST(x'ff' AS TEXT)").is_err());
        assert!(db.query_texts("invalid").is_err());
        assert_eq!(
            db.query_texts("SELECT 'still usable'").unwrap(),
            ["still usable"]
        );
    }
}
