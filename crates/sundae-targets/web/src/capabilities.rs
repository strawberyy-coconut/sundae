#![cfg(target_arch = "wasm32")]

//! Browser-backed clock, storage, HTTP, and clipboard capability providers.

use std::sync::Arc;

use sundae_core::{
    Capabilities, CapabilityFuture, Clipboard, ClipboardError, Clock, HttpClient, HttpError,
    HttpRequest, HttpResponse, Storage, StorageError,
};
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;
use wasm_bindgen_futures::JsFuture;

fn js_error_message(value: JsValue) -> String {
    if let Some(text) = value.as_string() {
        return text;
    }
    js_sys::Reflect::get(&value, &JsValue::from_str("message"))
        .ok()
        .and_then(|message| message.as_string())
        .unwrap_or_else(|| format!("{value:?}"))
}

fn encode_hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(bytes.len() * 2);
    for byte in bytes {
        let _ = write!(&mut out, "{byte:02x}");
    }
    out
}

fn decode_hex(text: &str) -> Result<Vec<u8>, StorageError> {
    if text.len() % 2 != 0 {
        return Err(StorageError {
            message: "stored value has invalid hex length".to_owned(),
        });
    }
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.chunks_exact(2) {
        let hi = (pair[0] as char).to_digit(16);
        let lo = (pair[1] as char).to_digit(16);
        match (hi, lo) {
            (Some(hi), Some(lo)) => out.push(((hi << 4) | lo) as u8),
            _ => {
                return Err(StorageError {
                    message: "stored value has invalid hex digit".to_owned(),
                });
            }
        }
    }
    Ok(out)
}

/// Browser high-resolution wall clock.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebClock;

impl Clock for WebClock {
    fn now_millis(&self) -> u64 {
        let now = web_sys::window()
            .and_then(|window| window.performance())
            .map(|performance| performance.now())
            .unwrap_or_else(js_sys::Date::now);
        if now.is_finite() && now > 0.0 {
            now as u64
        } else {
            0
        }
    }
}

/// Browser `localStorage` capability with hex-encoded byte values.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebStorage;

impl Storage for WebStorage {
    fn get(&self, key: String) -> CapabilityFuture<Result<Option<Vec<u8>>, StorageError>> {
        let result = (|| {
            let window = web_sys::window().ok_or_else(|| StorageError {
                message: "browser window is unavailable".to_owned(),
            })?;
            let storage = window
                .local_storage()
                .map_err(|error| StorageError {
                    message: format!("could not access localStorage: {}", js_error_message(error)),
                })?
                .ok_or_else(|| StorageError {
                    message: "localStorage is unavailable".to_owned(),
                })?;
            let stored = storage
                .get_item(&format!("sundae:{key}"))
                .map_err(|error| StorageError {
                    message: format!("could not read localStorage: {}", js_error_message(error)),
                })?;
            match stored {
                Some(value) => decode_hex(&value).map(Some),
                None => Ok(None),
            }
        })();
        Box::pin(async move { result })
    }

    fn set(&self, key: String, value: Vec<u8>) -> CapabilityFuture<Result<(), StorageError>> {
        let result = (|| {
            let window = web_sys::window().ok_or_else(|| StorageError {
                message: "browser window is unavailable".to_owned(),
            })?;
            let storage = window
                .local_storage()
                .map_err(|error| StorageError {
                    message: format!("could not access localStorage: {}", js_error_message(error)),
                })?
                .ok_or_else(|| StorageError {
                    message: "localStorage is unavailable".to_owned(),
                })?;
            storage
                .set_item(&format!("sundae:{key}"), &encode_hex(&value))
                .map_err(|error| StorageError {
                    message: format!("could not write localStorage: {}", js_error_message(error)),
                })
        })();
        Box::pin(async move { result })
    }
}

/// Browser HTTP capability backed by `window.fetch`.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebHttp;

impl HttpClient for WebHttp {
    fn execute(&self, request: HttpRequest) -> CapabilityFuture<Result<HttpResponse, HttpError>> {
        Box::pin(async move {
            let window = web_sys::window().ok_or_else(|| HttpError {
                message: "browser window is unavailable".to_owned(),
            })?;
            let init = web_sys::RequestInit::new();
            init.set_method(&request.method.to_ascii_uppercase());
            init.set_mode(web_sys::RequestMode::Cors);
            let browser_request = web_sys::Request::new_with_str_and_init(&request.url, &init)
                .map_err(|error| HttpError {
                    message: format!(
                        "could not create request for `{}`: {}",
                        request.url,
                        js_error_message(error)
                    ),
                })?;
            let response_value = JsFuture::from(window.fetch_with_request(&browser_request))
                .await
                .map_err(|error| HttpError {
                    message: format!(
                        "fetch request to `{}` failed: {}",
                        request.url,
                        js_error_message(error)
                    ),
                })?;
            let response: web_sys::Response =
                response_value.dyn_into().map_err(|error| HttpError {
                    message: format!(
                        "fetch did not return a Response: {}",
                        js_error_message(error)
                    ),
                })?;
            let status = response.status();
            let body_value =
                JsFuture::from(response.array_buffer().map_err(|error| HttpError {
                    message: format!(
                        "could not read response body from `{}`: {}",
                        request.url,
                        js_error_message(error)
                    ),
                })?)
                .await
                .map_err(|error| HttpError {
                    message: format!(
                        "could not read response body from `{}`: {}",
                        request.url,
                        js_error_message(error)
                    ),
                })?;
            let body = js_sys::Uint8Array::new(&body_value).to_vec();
            Ok(HttpResponse { status, body })
        })
    }
}

/// Browser async clipboard capability backed by `navigator.clipboard`.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebClipboard;

impl Clipboard for WebClipboard {
    fn read_text(&self) -> CapabilityFuture<Result<String, ClipboardError>> {
        Box::pin(async move {
            let window = web_sys::window().ok_or_else(|| ClipboardError {
                message: "browser window is unavailable".to_owned(),
            })?;
            let promise = window.navigator().clipboard().read_text();
            let value = JsFuture::from(promise)
                .await
                .map_err(|error| ClipboardError {
                    message: format!(
                        "clipboard read denied or unavailable: {}",
                        js_error_message(error)
                    ),
                })?;
            value.as_string().ok_or_else(|| ClipboardError {
                message: "clipboard did not return text".to_owned(),
            })
        })
    }

    fn write_text(&self, text: String) -> CapabilityFuture<Result<(), ClipboardError>> {
        Box::pin(async move {
            let window = web_sys::window().ok_or_else(|| ClipboardError {
                message: "browser window is unavailable".to_owned(),
            })?;
            let promise = window.navigator().clipboard().write_text(&text);
            JsFuture::from(promise)
                .await
                .map_err(|error| ClipboardError {
                    message: format!(
                        "clipboard write denied or unavailable: {}",
                        js_error_message(error)
                    ),
                })?;
            Ok(())
        })
    }
}

/// Browser capability providers grouped for an application runtime.
#[derive(Clone, Copy, Debug, Default)]
pub struct WebEnvironment;

impl WebEnvironment {
    /// Create a browser environment.
    pub fn new() -> Self {
        Self
    }

    /// Build the [`Capabilities`] handle passed to generated applications.
    pub fn capabilities(&self) -> Capabilities {
        Capabilities::new(
            Arc::new(WebHttp),
            Arc::new(WebStorage),
            Arc::new(WebClock),
            Arc::new(WebClipboard),
        )
    }
}

/// Build real browser capabilities from the current window.
pub fn capabilities() -> Capabilities {
    WebEnvironment::new().capabilities()
}
