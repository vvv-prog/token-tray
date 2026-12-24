use std::ffi::c_void;
use windows_sys::Win32::Networking::WinHttp::*;

pub struct HttpResponse {
    pub status: u16,
    pub body: String,
    pub retry_after_secs: Option<u64>,
}

fn to_wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

pub(crate) fn parse_url(url: &str) -> Result<(bool, String, u16, String), String> {
    let (scheme, rest) = url.split_once("://").ok_or("missing scheme")?;
    let https = scheme.eq_ignore_ascii_case("https");
    if !https && !scheme.eq_ignore_ascii_case("http") {
        return Err("unsupported scheme".into());
    }
    if rest
        .chars()
        .any(|c| c.is_control() || c.is_whitespace() || c == '\\')
    {
        return Err("invalid URL character".into());
    }
    let rest = rest.split('#').next().unwrap_or_default();
    let (authority, suffix) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
    let path = if suffix.starts_with('/') {
        suffix.to_owned()
    } else {
        format!("/{suffix}")
    };
    let (host, port) = if let Some(v6) = authority.strip_prefix('[') {
        let (ip, tail) = v6.split_once(']').ok_or("missing IPv6 bracket")?;
        ip.parse::<std::net::Ipv6Addr>()
            .map_err(|_| "bad IPv6 address")?;
        (
            ip,
            if tail.is_empty() {
                None
            } else {
                Some(tail.strip_prefix(':').ok_or("bad authority")?)
            },
        )
    } else {
        if authority.contains(['@', '[', ']', '%']) {
            return Err("invalid authority".into());
        }
        authority
            .split_once(':')
            .map_or((authority, None), |(h, p)| (h, Some(p)))
    };
    if host.is_empty() {
        return Err("empty host".into());
    }
    let port = match port {
        Some(p) => p
            .parse::<u16>()
            .ok()
            .filter(|n| *n != 0 && p.bytes().all(|b| b.is_ascii_digit()))
            .ok_or("invalid port")?,
        None if https => 443,
        None => 80,
    };
    Ok((https, host.to_owned(), port, path))
}

fn token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"!#$%&'*+-.^_|~".contains(&c) || c == b'`')
}

fn failed(api: &str) -> String {
    let err = std::io::Error::last_os_error();
    format!("{api}: {err}")
}

pub fn request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout_ms: i32,
    insecure_localhost: bool,
) -> Result<HttpResponse, String> {
    let r = raw_request(method, url, headers, body, timeout_ms, insecure_localhost)?;
    let bytes = r.body.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&r.body);
    Ok(HttpResponse {
        status: r.status,
        body: std::str::from_utf8(bytes)
            .map_err(|_| "invalid UTF-8 response")?
            .to_owned(),
        retry_after_secs: r.retry_after_secs,
    })
}

pub(crate) struct RawResponse {
    pub status: u16,
    pub body: Vec<u8>,
    pub location: Option<String>,
    retry_after_secs: Option<u64>,
}

// No automatic redirects, including for updates. Only the credential-free
// release client may choose to issue another request after validating Location.
pub(crate) fn raw_request(
    method: &str,
    url: &str,
    headers: &[(&str, &str)],
    body: Option<&[u8]>,
    timeout_ms: i32,
    insecure_localhost: bool,
) -> Result<RawResponse, String> {
    let (https, host, port, path) = parse_url(url)?;

    if timeout_ms <= 0
        || !token(method)
        || headers
            .iter()
            .any(|(k, v)| !token(k) || v.chars().any(|c| c.is_control() && c != '\t'))
    {
        return Err("invalid timeout, method or header".into());
    }
    if insecure_localhost
        && !host.eq_ignore_ascii_case("localhost")
        && !host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
    {
        return Err("local transport requires loopback".into());
    }
    unsafe {
        let ua = to_wide("token-tray/0.1");
        let access_type = if insecure_localhost {
            WINHTTP_ACCESS_TYPE_NO_PROXY
        } else {
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY
        };
        let session = WinHttpOpen(
            ua.as_ptr(),
            access_type,
            std::ptr::null(),
            std::ptr::null(),
            0,
        );
        if session.is_null() {
            return Err(failed("WinHttpOpen"));
        }
        let _s_guard = HandleGuard(session);

        if WinHttpSetTimeouts(session, timeout_ms, timeout_ms, timeout_ms, timeout_ms) == 0 {
            return Err(failed("WinHttpSetTimeouts"));
        }

        // WinHttpConnect expects brackets around an IPv6 literal.
        let host_w = if host.contains(':') {
            to_wide(&format!("[{host}]"))
        } else {
            to_wide(&host)
        };
        let connect = WinHttpConnect(session, host_w.as_ptr(), port, 0);
        if connect.is_null() {
            return Err(failed("WinHttpConnect"));
        }
        let _c_guard = HandleGuard(connect);

        let method_w = to_wide(method);
        let path_w = to_wide(&path);
        let flags = if https { WINHTTP_FLAG_SECURE } else { 0 };
        let req = WinHttpOpenRequest(
            connect,
            method_w.as_ptr(),
            path_w.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            std::ptr::null_mut(),
            flags,
        );
        if req.is_null() {
            return Err(failed("WinHttpOpenRequest"));
        }
        let _r_guard = HandleGuard(req);

        // Credentials and local TLS exceptions must stay on the requested origin.
        let policy = WINHTTP_OPTION_REDIRECT_POLICY_NEVER;
        if WinHttpSetOption(
            req,
            WINHTTP_OPTION_REDIRECT_POLICY,
            (&policy as *const u32).cast(),
            4,
        ) == 0
        {
            return Err(failed("WinHttpSetOption"));
        }
        if insecure_localhost && https {
            let mut sec_flags: u32 = SECURITY_FLAG_IGNORE_UNKNOWN_CA
                | SECURITY_FLAG_IGNORE_CERT_CN_INVALID
                | SECURITY_FLAG_IGNORE_CERT_DATE_INVALID
                | SECURITY_FLAG_IGNORE_CERT_WRONG_USAGE;
            if WinHttpSetOption(
                req,
                WINHTTP_OPTION_SECURITY_FLAGS,
                &mut sec_flags as *mut u32 as *mut c_void,
                std::mem::size_of::<u32>() as u32,
            ) == 0
            {
                return Err(failed("WinHttpSetOption"));
            }
        }

        if !headers.is_empty() {
            let mut hdr_str = String::new();
            for (k, v) in headers {
                hdr_str.push_str(k);
                hdr_str.push_str(": ");
                hdr_str.push_str(v);
                hdr_str.push_str("\r\n");
            }
            let hdr_w = to_wide(&hdr_str);
            if WinHttpAddRequestHeaders(
                req,
                hdr_w.as_ptr(),
                u32::try_from(hdr_w.len() - 1).map_err(|_| "headers too large")?,
                WINHTTP_ADDREQ_FLAG_ADD | WINHTTP_ADDREQ_FLAG_REPLACE,
            ) == 0
            {
                return Err(failed("WinHttpAddRequestHeaders"));
            }
        }

        let (body_ptr, body_len) = match body {
            Some(b) if !b.is_empty() => (
                b.as_ptr() as *mut c_void,
                u32::try_from(b.len()).map_err(|_| "body too large")?,
            ),
            _ => (std::ptr::null_mut(), 0),
        };

        let ok = WinHttpSendRequest(req, std::ptr::null(), 0, body_ptr, body_len, body_len, 0);
        if ok == 0 {
            return Err(failed("WinHttpSendRequest"));
        }
        if WinHttpReceiveResponse(req, std::ptr::null_mut()) == 0 {
            return Err(failed("WinHttpReceiveResponse"));
        }

        let mut status: u32 = 0;
        let mut status_len = std::mem::size_of::<u32>() as u32;
        if WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            &mut status as *mut u32 as *mut c_void,
            &mut status_len,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(failed("WinHttpQueryHeaders"));
        }

        let mut retry_after_secs: Option<u64> = None;
        if status == 429 {
            let mut ra_buf = [0u16; 64];
            let mut ra_bytes = (ra_buf.len() * 2) as u32;
            if WinHttpQueryHeaders(
                req,
                WINHTTP_QUERY_RETRY_AFTER,
                std::ptr::null(),
                ra_buf.as_mut_ptr() as *mut c_void,
                &mut ra_bytes,
                std::ptr::null_mut(),
            ) != 0
            {
                let len_u16 = (ra_bytes as usize) / 2;
                let s = String::from_utf16_lossy(&ra_buf[..len_u16]);
                retry_after_secs = s.trim().parse::<u64>().ok();
            }
        }

        // Error bodies may be binary, oversized or incomplete. Their status is authoritative.
        if !(200..300).contains(&status) || method == "HEAD" || status == 204 {
            let mut location = None;
            if matches!(status, 301 | 302 | 303 | 307 | 308) {
                let mut buf = vec![0u16; 8192];
                let mut len = (buf.len() * 2) as u32;
                if WinHttpQueryHeaders(
                    req,
                    WINHTTP_QUERY_LOCATION,
                    std::ptr::null(),
                    buf.as_mut_ptr().cast(),
                    &mut len,
                    std::ptr::null_mut(),
                ) != 0
                {
                    location = String::from_utf16(&buf[..len as usize / 2]).ok();
                }
            }
            return Ok(RawResponse {
                status: status as u16,
                body: Vec::new(),
                location,
                retry_after_secs,
            });
        }
        const LIMIT: usize = 4 * 1024 * 1024;
        let mut length = 0u32;
        let mut size = 4;
        let declared = WinHttpQueryHeaders(
            req,
            WINHTTP_QUERY_CONTENT_LENGTH | WINHTTP_QUERY_FLAG_NUMBER,
            std::ptr::null(),
            (&mut length as *mut u32).cast(),
            &mut size,
            std::ptr::null_mut(),
        ) != 0;
        if declared && length as usize > LIMIT {
            return Err("response too large".into());
        }
        let mut out = Vec::new();
        let mut buf = [0u8; 8192];
        loop {
            let mut read = 0;
            if WinHttpReadData(req, buf.as_mut_ptr().cast(), buf.len() as u32, &mut read) == 0 {
                return Err(failed("WinHttpReadData"));
            }
            if read == 0 {
                break;
            }
            if out.len() + read as usize > LIMIT {
                return Err("response too large".into());
            }
            out.extend_from_slice(&buf[..read as usize]);
        }
        if declared && out.len() != length as usize {
            return Err("incomplete response".into());
        }
        Ok(RawResponse {
            status: status as u16,
            body: out,
            location: None,
            retry_after_secs,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn authority_and_request_target() {
        assert_eq!(
            parse_url("HTTPS://[::1]:8443?q=a:b#ignore").unwrap(),
            (true, "::1".into(), 8443, "/?q=a:b".into())
        );
        assert_eq!(parse_url("http://example.org#fragment").unwrap().3, "/");
        for url in [
            "http:///path",
            "http://host:0",
            "http://::1",
            "http://[::1]junk",
            "https://user@host",
            "http://host:65536",
            "http://host/\0",
        ] {
            assert!(parse_url(url).is_err(), "{url}");
        }
        assert!(request(
            "GET",
            "http://localhost",
            &[("X-Test", "a\r\nX: b")],
            None,
            100,
            true
        )
        .is_err());
        assert!(request("GET", "https://example.com", &[], None, 100, true).is_err());
    }

    #[test]
    fn binary_and_manual_redirect() {
        use std::io::{Read, Write};
        for status in [200, 302] {
            let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            let url = format!("http://{}/asset", listener.local_addr().unwrap());
            let server = std::thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                let mut head = Vec::new();
                while !head.ends_with(b"\r\n\r\n") {
                    let mut b = [0];
                    socket.read_exact(&mut b).unwrap();
                    head.push(b[0]);
                }
                write!(socket,"HTTP/1.1 {status} Test\r\nLocation: https://example.org/test\r\nContent-Length: 4\r\nConnection: close\r\n\r\n").unwrap();
                socket.write_all(b"MZ\xff\0").unwrap();
            });
            let r = raw_request("GET", &url, &[], None, 3000, true).unwrap();
            assert_eq!(r.status, status);
            if status == 302 {
                assert_eq!(r.location.as_deref(), Some("https://example.org/test"));
            } else {
                assert_eq!(r.body, b"MZ\xff\0");
            }
            server.join().unwrap();
        }
    }

    #[test]
    fn loopback_responses() {
        use std::io::{Read, Write};
        for (addr, status, body) in [
            ("127.0.0.1:0", 200, &b"\xef\xbb\xbf{}"[..]),
            ("127.0.0.1:0", 200, &b"\xff"[..]),
            ("127.0.0.1:0", 200, &b"short"[..]),
            ("[::1]:0", 429, &b"\xff"[..]),
        ] {
            let listener = std::net::TcpListener::bind(addr).unwrap();
            let url = format!("http://{}?q=test", listener.local_addr().unwrap());
            let server = std::thread::spawn(move || {
                let (mut socket, _) = listener.accept().unwrap();
                socket
                    .set_read_timeout(Some(std::time::Duration::from_secs(3)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    socket.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                assert!(request.starts_with(b"GET /?q=test "));
                write!(socket,"HTTP/1.1 {status} Test\r\nRetry-After: 123\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",body.len()+usize::from(body==b"short")).unwrap();
                if status == 200 {
                    socket.write_all(body).unwrap();
                }
            });
            let response = request(
                "GET",
                &url,
                &[("Accept", "application/json")],
                None,
                3000,
                true,
            );
            if status == 200 && (body == b"\xff" || body == b"short") {
                assert!(response.is_err());
            } else {
                let r = response.unwrap();
                assert_eq!(r.status, status);
                if status == 429 {
                    assert_eq!(r.retry_after_secs, Some(123));
                } else {
                    assert_eq!(r.body, "{}");
                }
            }
            server.join().unwrap();
        }
    }
}

struct HandleGuard(*mut c_void);
impl Drop for HandleGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WinHttpCloseHandle(self.0);
            }
        }
    }
}
