use crate::model::{now_ms, ProviderSnapshot, ProviderStatus, QuotaLine};
use crate::providers::appdata_dir;
use crate::sqlite::SqliteConn;
use crate::winhttp;
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::engine::general_purpose::STANDARD;
use base64::Engine;
use serde_json::Value;
use std::path::PathBuf;
use windows_sys::Win32::Foundation::LocalFree;
use windows_sys::Win32::Security::Cryptography::{CryptUnprotectData, CRYPT_INTEGER_BLOB};

const PRIMARY_URL: &str =
    "https://api2.cursor.sh/aiserver.v1.DashboardService/GetCurrentPeriodUsage";
const FALLBACK_URL: &str = "https://cursor.com/api/usage-summary";

fn db_path() -> Option<PathBuf> {
    Some(
        appdata_dir()?
            .join("Cursor")
            .join("User")
            .join("globalStorage")
            .join("state.vscdb"),
    )
}

pub fn is_present() -> bool {
    db_path().map(|p| p.is_file()).unwrap_or(false)
}

pub fn fetch(prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    let (token, auth_id) = match read_credentials() {
        Ok(Some(credentials)) => credentials,
        Err(_) => return unavailable(prev),
        Ok(None) => {
            return ProviderSnapshot {
                id: "cursor",
                name: "Cursor",
                status: ProviderStatus::NeedsAuth,
                lines: vec![],
                note: "请在 Cursor 中登录".into(),
                fetched_at_ms: now_ms(),
            }
        }
    };

    let mut rejected = false;
    // 1. Primary RPC
    let auth_hdr = format!("Bearer {token}");
    if let Ok(resp) = winhttp::request(
        "POST",
        PRIMARY_URL,
        &[
            ("Authorization", auth_hdr.as_str()),
            ("Content-Type", "application/json"),
            ("Connect-Protocol-Version", "1"),
        ],
        Some(b"{}"),
        12_000,
        false,
    ) {
        rejected = matches!(resp.status, 401 | 403);
        if resp.status == 200 {
            if let Some(lines) = parse_primary(&resp.body) {
                return ProviderSnapshot {
                    id: "cursor",
                    name: "Cursor",
                    status: ProviderStatus::Ok,
                    lines,
                    note: "实时".into(),
                    fetched_at_ms: now_ms(),
                };
            }
        }
    }

    // 2. Fallback web cookie endpoint
    if let Some(uid) = auth_id
        .as_deref()
        .and_then(|a| a.rsplit('|').next())
        .map(str::trim)
        .filter(|s| !s.is_empty() && !s.contains(';'))
    {
        let cookie = format!("WorkosCursorSessionToken={uid}%3A%3A{token}");
        if let Ok(resp) = winhttp::request(
            "GET",
            FALLBACK_URL,
            &[("Cookie", cookie.as_str()), ("Accept", "application/json")],
            None,
            12_000,
            false,
        ) {
            if resp.status == 200 {
                if let Some(lines) = parse_fallback(&resp.body) {
                    return ProviderSnapshot {
                        id: "cursor",
                        name: "Cursor",
                        status: ProviderStatus::Ok,
                        lines,
                        note: "实时".into(),
                        fetched_at_ms: now_ms(),
                    };
                }
            } else if matches!(resp.status, 401 | 403) {
                rejected = true;
            }
        }
    }

    if rejected {
        return ProviderSnapshot {
            id: "cursor",
            name: "Cursor",
            status: ProviderStatus::NeedsAuth,
            lines: vec![],
            note: "登录已过期".into(),
            fetched_at_ms: now_ms(),
        };
    }
    unavailable(prev)
}

fn unavailable(prev: Option<ProviderSnapshot>) -> ProviderSnapshot {
    if let Some(mut old) = prev.filter(|s| !s.lines.is_empty()) {
        old.status = ProviderStatus::Stale;
        old.note = "使用上次缓存".into();
        return old;
    }

    ProviderSnapshot {
        id: "cursor",
        name: "Cursor",
        status: ProviderStatus::Error,
        lines: vec![],
        note: "未获取到额度".into(),
        fetched_at_ms: now_ms(),
    }
}

fn read_credentials() -> Result<Option<(String, Option<String>)>, String> {
    let conn = SqliteConn::open_readonly(
        &db_path().ok_or("missing database path")?,
        "SELECT 1 FROM ItemTable LIMIT 1",
    )?;
    let Some(raw_token) = conn.query_single_text(
        "SELECT value FROM ItemTable WHERE key = ?1",
        Some("cursorAuth/accessToken"),
    )?
    else {
        return Ok(None);
    };
    let Some(raw) = unseal_token(raw_token.trim()) else {
        return Ok(None);
    };
    let token = raw.trim().to_owned();
    if token.is_empty() || token.contains(';') {
        return Ok(None);
    }
    let auth_id = conn
        .query_single_text(
            "SELECT value FROM ItemTable WHERE key = ?1",
            Some("cursorAuth/stripeMembershipAuthId"),
        )
        .ok()
        .flatten();
    Ok(Some((token, auth_id)))
}

fn unseal_token(raw: &str) -> Option<String> {
    let Some(rest) = raw.strip_prefix("cursor-safe-storage:") else {
        return Some(raw.to_string());
    };
    let b64 = rest.strip_prefix("v1:").unwrap_or(rest);
    let data = STANDARD.decode(b64.trim()).ok()?;
    if data.len() < 3 + 12 + 16 || &data[..3] != b"v10" {
        return None;
    }
    let key = read_dpapi_key()?;
    let cipher = Aes256Gcm::new_from_slice(&key).ok()?;
    let nonce = Nonce::from_slice(&data[3..15]);
    let plain = cipher.decrypt(nonce, &data[15..]).ok()?;
    String::from_utf8(plain).ok()
}

fn read_dpapi_key() -> Option<Vec<u8>> {
    let path = appdata_dir()?.join("Cursor").join("Local State");
    let raw = std::fs::read_to_string(path).ok()?;
    let v: Value = serde_json::from_str(&raw).ok()?;
    let enc_b64 = v.get("os_crypt")?.get("encrypted_key")?.as_str()?;
    let mut enc = STANDARD.decode(enc_b64).ok()?;
    if !enc.starts_with(b"DPAPI") {
        return None;
    }
    let payload = &mut enc[5..];
    unsafe {
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: payload.len() as u32,
            pbData: payload.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: std::ptr::null_mut(),
        };
        let ok = CryptUnprotectData(
            &in_blob,
            std::ptr::null_mut(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            &mut out_blob,
        );
        if ok == 0 || out_blob.pbData.is_null() {
            return None;
        }
        let slice = std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize).to_vec();
        LocalFree(out_blob.pbData as _);
        Some(slice)
    }
}

fn parse_primary(body: &str) -> Option<Vec<QuotaLine>> {
    let v: Value = serde_json::from_str(body).ok()?;
    let reset_ms = v.get("billingCycleEnd").and_then(crate::model::reset_ms);
    let plan = v.get("planUsage")?;
    let used_pct = plan.get("totalPercentUsed").and_then(|x| x.as_f64())?;
    let remaining = (100.0 - used_pct).clamp(0.0, 100.0);

    let mut lines = vec![QuotaLine {
        label: "套餐额度".into(),
        remaining_pct: remaining,
        secondary_label: None,
        secondary_remaining_pct: None,
        resets_at_ms: reset_ms,
        value_text: None,
    }];

    if let Some(api_used) = plan.get("apiPercentUsed").and_then(|x| x.as_f64()) {
        if api_used > 0.0 {
            lines.push(QuotaLine {
                label: "API 额度".into(),
                remaining_pct: (100.0 - api_used).clamp(0.0, 100.0),
                secondary_label: None,
                secondary_remaining_pct: None,
                resets_at_ms: reset_ms,
                value_text: None,
            });
        }
    }
    Some(lines)
}

fn parse_fallback(body: &str) -> Option<Vec<QuotaLine>> {
    let v: Value = serde_json::from_str(body).ok()?;
    let reset_ms = v.get("billingCycleEnd").and_then(crate::model::reset_ms);
    let plan = v.get("individualUsage")?.get("plan")?;
    let used_pct = plan.get("totalPercentUsed").and_then(|x| x.as_f64())?;
    let remaining = (100.0 - used_pct).clamp(0.0, 100.0);

    Some(vec![QuotaLine {
        label: "套餐额度".into(),
        remaining_pct: remaining,
        secondary_label: None,
        secondary_remaining_pct: None,
        resets_at_ms: reset_ms,
        value_text: None,
    }])
}
#[test]
fn mixed_billing_dates() {
    let p = parse_primary(r#"{"billingCycleEnd":"1700000000","planUsage":{"totalPercentUsed":1}}"#)
        .unwrap();
    assert_eq!(p[0].resets_at_ms, Some(1700000000000));
    assert!(unseal_token("cursor-safe-storage:v1:YWJj").is_none());
}
#[test]
fn transient_database_failure_retains_only_real_data() {
    let empty = unavailable(None);
    assert_eq!(unavailable(Some(empty)).status, ProviderStatus::Error);
    let mut prior = unavailable(None);
    prior.lines = parse_primary(r#"{"planUsage":{"totalPercentUsed":20}}"#).unwrap();
    prior.fetched_at_ms = 42;
    let cached = unavailable(Some(prior));
    assert_eq!(cached.status, ProviderStatus::Stale);
    assert_eq!(cached.note, "使用上次缓存");
    assert_eq!(cached.fetched_at_ms, 42);
}
