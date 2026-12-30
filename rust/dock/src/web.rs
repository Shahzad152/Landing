//! The dock's few questions to the web (weather, wallpapers): https only, asked by Windows itself (WinHTTP). They
//! take their time, so never on the dock's own thread.
use std::ffi::c_void;
use windows::core::*;
use windows::Win32::Networking::WinHttp::*;

struct Handle(*mut c_void);
impl Handle {
    fn new(h: *mut c_void) -> Result<Handle> {
        if h.is_null() { Err(Error::from_thread()) } else { Ok(Handle(h)) }
    }
}
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe { let _ = WinHttpCloseHandle(self.0); }
    }
}
/// Connections that are used again as long as this is there; several threads can ask at once.
pub struct Web(Handle);
// (WinHTTP's session handles are made for that)
unsafe impl Send for Web {}
unsafe impl Sync for Web {}

impl Web {
    pub fn new() -> std::result::Result<Web, String> {
        let open = || unsafe {
            let all = Handle::new(WinHttpOpen(w!("Landing"), WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY, None, None, 0))?;
            WinHttpSetTimeouts(all.0, 10_000, 10_000, 15_000, 20_000)?;
            Ok(Web(all))
        };
        open().map_err(|e: Error| e.to_string())
    }
    /// What is at this address, never more than `most` bytes; or what to tell when that failed.
    /// (NIMBUS_WEB: a folder that answers instead, for tests; its files are called host_lastpart.)
    pub fn get(&self, url: &str, most: usize) -> std::result::Result<Vec<u8>, String> {
        let (host, path) = url.strip_prefix("https://").and_then(|u| u.split_once('/')).ok_or("Not a web address")?;
        if let Some(dir) = std::env::var_os("NIMBUS_WEB") {
            let last = path.split('?').next().and_then(|p| p.rsplit('/').next()).unwrap_or_default();
            return std::fs::read(std::path::Path::new(&dir).join(format!("{host}_{last}"))).map_err(|_| "Check the internet connection".into());
        }
        let (code, body) = self.ask(host, path, most).map_err(|e| { eprintln!("web: {host}: {e}"); "Check the internet connection" })?;
        match code {
            _ if body.len() > most => Err("Too large".into()),
            200 => Ok(body),
            429 => Err("Too many requests, try again in a minute".into()),
            _ => Err(format!("{host} answered {code}")),
        }
    }
    /// A large file, piece by piece, with how large it is in all (0: not said), until `each` has had enough.
    pub fn stream(&self, url: &str, each: &mut dyn FnMut(&[u8], u64) -> bool) -> std::result::Result<(), String> {
        let (host, path) = url.strip_prefix("https://").and_then(|u| u.split_once('/')).ok_or("Not a web address")?;
        match self.pieces(host, path, each).map_err(|e| { eprintln!("web: {host}: {e}"); "Check the internet connection" })? {
            200 => Ok(()),
            code => Err(format!("{host} answered {code}")),
        }
    }
    fn ask(&self, host: &str, path: &str, most: usize) -> Result<(u32, Vec<u8>)> {
        let mut out = Vec::new();
        let code = self.pieces(host, path, &mut |b, _| { out.extend_from_slice(b); out.len() <= most })?;
        Ok((code, out))
    }
    fn pieces(&self, host: &str, path: &str, each: &mut dyn FnMut(&[u8], u64) -> bool) -> Result<u32> {
        unsafe {
            let to = Handle::new(WinHttpConnect(self.0 .0, &HSTRING::from(host), 443, 0))?;
            let r = Handle::new(WinHttpOpenRequest(to.0, w!("GET"), &HSTRING::from(format!("/{path}")), None, None, std::ptr::null(), WINHTTP_FLAG_SECURE))?;
            WinHttpSendRequest(r.0, None, None, 0, 0, 0)?;
            WinHttpReceiveResponse(r.0, std::ptr::null_mut())?;
            let (mut code, mut len) = (0u32, 4u32);
            WinHttpQueryHeaders(r.0, WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER, None, Some(&mut code as *mut _ as _), &mut len, std::ptr::null_mut())?;
            let (mut size, mut len) = ([0u16; 24], 48u32);
            let all = WinHttpQueryHeaders(r.0, WINHTTP_QUERY_CONTENT_LENGTH, None, Some(size.as_mut_ptr() as _), &mut len, std::ptr::null_mut()).ok().and_then(|_| String::from_utf16_lossy(&size[..len as usize / 2]).parse().ok()).unwrap_or(0);
            let mut part = vec![0u8; 64 * 1024];
            loop {
                let mut n = 0;
                WinHttpReadData(r.0, part.as_mut_ptr() as _, part.len() as u32, &mut n)?;
                if n == 0 || (code != 200 && all > 1 << 20) || !each(&part[..n as usize], all) {
                    return Ok(code);
                }
            }
        }
    }
}
/// Text as it may stand in an address.
pub fn escape(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn names_of_cities() {
        assert_eq!(super::escape("São Paulo&x=1"), "S%C3%A3o%20Paulo%26x%3D1");
    }
}
