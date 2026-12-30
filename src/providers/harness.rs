//! One request per full poll. The optional Host plugin only sees a local nonce.
//! Never cache responses from an opaque login, or open a Harness session.
use super::plans::{balance, missing};
use crate::model::{ProviderSnapshot, ProviderStatus, Reading};
use serde_json::Value;
use std::{
    fs,
    path::Path,
    time::{Duration, Instant},
};
use windows_sys::Win32::Security::Cryptography::{
    BCryptGenRandom, BCRYPT_USE_SYSTEM_PREFERRED_RNG,
};

pub fn fetch() -> ProviderSnapshot {
    let Some(dir) = super::local_appdata_dir().filter(|p| p.is_absolute()) else {
        return missing("deepseek", "配置错误");
    };
    query(&dir.join("token-tray"))
}
fn query(dir: &Path) -> ProviderSnapshot {
    query_timeout(dir, Duration::from_secs(9))
}
fn query_timeout(dir: &Path, timeout: Duration) -> ProviderSnapshot {
    let mut nonce = [0u8; 16];
    if unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            nonce.as_mut_ptr(),
            16,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    } != 0
    {
        return missing("deepseek", "配置错误");
    }
    let token = format!("{:032x}", u128::from_le_bytes(nonce));
    let request = dir.join("dsh.request");
    let reply = dir.join(format!("{token}.reply"));
    if fs::write(&request, &token).is_err() {
        return missing("deepseek", "配置错误");
    }
    let start = Instant::now();
    let mut snap = missing("deepseek", "插件无响应");
    while start.elapsed() < timeout {
        if let Ok(info) = fs::metadata(&reply) {
            snap = parse(&[]);
            if info.is_file() && info.len() <= 4096 {
                if let Ok(data) = fs::read(&reply) {
                    snap = parse(&data);
                }
            }
            break;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let _ = fs::remove_file(request);
    let _ = fs::remove_file(reply);
    snap.name = "DeepSeek · DSH";
    snap
}
fn parse(data: &[u8]) -> ProviderSnapshot {
    let mut s = missing("deepseek", "未获取到额度");
    s.status = ProviderStatus::Error;
    let Ok(v) = serde_json::from_slice::<Value>(data) else {
        return s;
    };
    if v["status"] == "signed-out" {
        return missing("deepseek", "未登录");
    }
    if v["status"] != "ready" {
        return s;
    }
    let mut lines = vec![];
    for (key, label) in [("value", "充值余额"), ("bonusWallets", "赠送余额")] {
        if v[key].as_array().is_some_and(Vec::is_empty) {
            continue;
        }
        let Some(mut rows) = balance(
            &serde_json::json!({"is_available":true,"balance_infos":v[key]}),
            true,
        ) else {
            return s;
        };
        for row in &mut rows {
            row.label = label.into();
            if key == "bonusWallets" {
                if let Some(Reading::Balance { display, .. }) = row.value_text.take() {
                    row.value_text = Some(Reading::Text(display));
                }
            }
        }
        lines.extend(rows);
    }
    s.lines = lines;
    if !s.lines.is_empty() {
        s.status = ProviderStatus::Ok;
        s.note = "实时".into()
    }
    s
}

#[test]
fn separate_wallets() {
    let s=parse(br#"{"status":"ready","value":[{"currency":"CNY","total_balance":"5.00"}],"bonusWallets":[{"currency":"CNY","total_balance":"1.23"}]}"#);
    assert_eq!(s.lines.len(), 2);
    assert!(s.low_balance() && !s.lines[1].low_balance() && s.low_quota().is_none());
    assert_eq!(
        parse(br#"{"status":"signed-out"}"#).status,
        ProviderStatus::NeedsAuth
    );
    assert!(parse(
        br#"{"status":"ready","value":[{"currency":"CNY","total_balance":"0"}],"bonusWallets":{}}"#
    )
    .lines
    .is_empty());
}

#[test]
fn fresh_local_exchange() {
    let dir = std::env::temp_dir().join(format!(
        "dsh-tray-{}-{}",
        std::process::id(),
        crate::model::now_ms()
    ));
    fs::create_dir(&dir).unwrap();
    assert_eq!(
        query_timeout(&dir, Duration::from_millis(1)).note,
        "插件无响应"
    );
    let worker = dir.clone();
    let host = std::thread::spawn(move || {
        for _ in 0..100 {
            if let Ok(n) = fs::read_to_string(worker.join("dsh.request")) {
                if n.len() == 32 && n.bytes().all(|c| c.is_ascii_hexdigit()) {
                    let path = worker.join(format!("{n}.reply"));
                    fs::write(&path,br#"{"status":"ready","value":[{"currency":"USD","total_balance":"9.00"}],"bonusWallets":[]}"#).unwrap();
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(20))
        }
        panic!("no request")
    });
    let s = query(&dir);
    host.join().unwrap();
    assert_eq!(s.lines[0].value_text.as_deref(), Some("USD 9.00"));
    fs::remove_dir(dir).unwrap();
}
