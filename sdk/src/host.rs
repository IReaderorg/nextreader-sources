use crate::protocol::{HostHttpRequest, HostHttpResponse, HostWebViewRequest};

#[cfg(target_arch = "wasm32")]
mod ffi {
    use crate::protocol::unpack_ptr_len;

    #[link(wasm_import_module = "nextreader_host")]
    unsafe extern "C" {
        pub fn http_request(ptr: i32, len: i32) -> i64;
        pub fn webview_fetch(ptr: i32, len: i32) -> i64;
        pub fn html_parse(ptr: i32, len: i32) -> i32;
        pub fn html_select(handle: i32, sel_ptr: i32, sel_len: i32) -> i64;
        pub fn html_text(handle: i32) -> i64;
        pub fn html_attr(handle: i32, name_ptr: i32, name_len: i32) -> i64;
        pub fn html_outer(handle: i32) -> i64;
        pub fn html_drop(handle: i32);
        pub fn setting_get(key_ptr: i32, key_len: i32) -> i64;
        pub fn setting_set(key_ptr: i32, key_len: i32, val_ptr: i32, val_len: i32) -> i32;
    }

    /// Takes ownership of a buffer previously allocated by the host calling `nextreader_alloc`.
    pub unsafe fn take_guest_bytes(packed: i64) -> Vec<u8> {
        let (ptr, len) = unpack_ptr_len(packed);
        if ptr == 0 || len <= 0 {
            return Vec::new();
        }
        unsafe { Vec::from_raw_parts(ptr as *mut u8, len as usize, len as usize) }
    }
}

pub mod request;
pub mod pagination;
pub mod utilities;

fn exchange<T: serde::de::DeserializeOwned>(input: &impl serde::Serialize) -> Result<T, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let bytes = serde_json::to_vec(input).map_err(|_| "source.invalid_response")?;
        if bytes.len() > 6 * 1024 * 1024 {
            return Err("source.limit".into());
        }
        let packed = unsafe { ffi::http_request(bytes.as_ptr() as i32, bytes.len() as i32) };
        let reply = unsafe { ffi::take_guest_bytes(packed) };
        serde_json::from_slice::<Result<T, String>>(&reply)
            .map_err(|_| "source.unsupported".to_owned())?
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = input;
        Err("source.unsupported".into())
    }
}


pub(crate) fn contract(id: Option<&str>, revision: Option<u32>) -> bool {
    #[derive(serde::Serialize)]
    struct Probe<'a> {
        op: &'static str,
        version: u32,
        id: Option<&'a str>,
        revision: Option<u32>,
    }
    // A legacy host will reject this envelope before attempting a request.
    // The operation has no URL, headers or body.
    exchange::<bool>(&Probe { op: "contract", version: 1, id, revision }).unwrap_or(false)
}

pub mod http {
    use super::*;

    pub fn request(req: &HostHttpRequest) -> Result<HostHttpResponse, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let payload = serde_json::to_vec(req).map_err(|e| format!("encode request: {e}"))?;
            let packed =
                unsafe { ffi::http_request(payload.as_ptr() as i32, payload.len() as i32) };
            let bytes = unsafe { ffi::take_guest_bytes(packed) };
            serde_json::from_slice::<Result<HostHttpResponse, String>>(&bytes)
                .map_err(|e| format!("decode http response: {e}"))?
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = req;
            Err("host http_request is only available inside wasm32".into())
        }
    }

    pub fn get(url: impl Into<String>) -> Result<HostHttpResponse, String> {
        request(&HostHttpRequest::get(url))
    }

    pub fn post(
        url: impl Into<String>,
        body: impl Into<String>,
    ) -> Result<HostHttpResponse, String> {
        request(&HostHttpRequest::post(url, body))
    }
}

pub mod webview {
    use super::*;

    pub fn fetch(req: &HostWebViewRequest) -> Result<HostHttpResponse, String> {
        #[cfg(target_arch = "wasm32")]
        {
            let payload = serde_json::to_vec(req).map_err(|e| format!("encode webview: {e}"))?;
            let packed =
                unsafe { ffi::webview_fetch(payload.as_ptr() as i32, payload.len() as i32) };
            let bytes = unsafe { ffi::take_guest_bytes(packed) };
            serde_json::from_slice::<Result<HostHttpResponse, String>>(&bytes)
                .map_err(|e| format!("decode webview response: {e}"))?
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = req;
            Err("host webview_fetch is only available inside wasm32".into())
        }
    }

    pub fn get(url: impl Into<String>) -> Result<HostHttpResponse, String> {
        fetch(&HostWebViewRequest {
            url: url.into(),
            wait_selector: None,
            timeout_ms: None,
        })
    }
}

pub mod html {
    #[cfg(target_arch = "wasm32")]
    use super::ffi;

    /// Handle to an HTML document or element owned by the Rust host's `scraper` engine.
    pub struct Node {
        #[cfg_attr(not(target_arch = "wasm32"), allow(dead_code))]
        handle: i32,
    }

    impl Node {
        pub fn parse(html: &str) -> Result<Self, String> {
            #[cfg(target_arch = "wasm32")]
            {
                let handle = unsafe { ffi::html_parse(html.as_ptr() as i32, html.len() as i32) };
                if handle <= 0 {
                    return Err("host rejected HTML document".into());
                }
                Ok(Self { handle })
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = html;
                Err("host html_parse is only available inside wasm32".into())
            }
        }

        pub fn select(&self, selector: &str) -> Result<Vec<Node>, String> {
            #[cfg(target_arch = "wasm32")]
            {
                let packed = unsafe {
                    ffi::html_select(self.handle, selector.as_ptr() as i32, selector.len() as i32)
                };
                let bytes = unsafe { ffi::take_guest_bytes(packed) };
                let handles = serde_json::from_slice::<Result<Vec<i32>, String>>(&bytes)
                    .map_err(|e| format!("decode select: {e}"))??;
                Ok(handles.into_iter().map(|handle| Node { handle }).collect())
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = selector;
                Err("host html_select is only available inside wasm32".into())
            }
        }

        pub fn select_first(&self, selector: &str) -> Result<Option<Node>, String> {
            Ok(self.select(selector)?.into_iter().next())
        }

        pub fn text(&self) -> String {
            #[cfg(target_arch = "wasm32")]
            {
                let packed = unsafe { ffi::html_text(self.handle) };
                let bytes = unsafe { ffi::take_guest_bytes(packed) };
                String::from_utf8(bytes).unwrap_or_default()
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                String::new()
            }
        }

        pub fn attr(&self, name: &str) -> Option<String> {
            #[cfg(target_arch = "wasm32")]
            {
                let packed =
                    unsafe { ffi::html_attr(self.handle, name.as_ptr() as i32, name.len() as i32) };
                let bytes = unsafe { ffi::take_guest_bytes(packed) };
                serde_json::from_slice::<Option<String>>(&bytes).unwrap_or(None)
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let _ = name;
                None
            }
        }

        pub fn outer_html(&self) -> String {
            #[cfg(target_arch = "wasm32")]
            {
                let packed = unsafe { ffi::html_outer(self.handle) };
                let bytes = unsafe { ffi::take_guest_bytes(packed) };
                String::from_utf8(bytes).unwrap_or_default()
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                String::new()
            }
        }
    }

    impl Drop for Node {
        fn drop(&mut self) {
            #[cfg(target_arch = "wasm32")]
            if self.handle > 0 {
                unsafe { ffi::html_drop(self.handle) };
            }
        }
    }
}

pub mod settings {
    #[cfg(target_arch = "wasm32")]
    use super::ffi;

    pub fn get(key: &str) -> Option<String> {
        #[cfg(target_arch = "wasm32")]
        {
            let packed = unsafe { ffi::setting_get(key.as_ptr() as i32, key.len() as i32) };
            let bytes = unsafe { ffi::take_guest_bytes(packed) };
            serde_json::from_slice::<Option<String>>(&bytes).unwrap_or(None)
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = key;
            None
        }
    }

    pub fn set(key: &str, value: &str) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            let ok = unsafe {
                ffi::setting_set(
                    key.as_ptr() as i32,
                    key.len() as i32,
                    value.as_ptr() as i32,
                    value.len() as i32,
                )
            };
            ok != 0
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = (key, value);
            false
        }
    }
}
