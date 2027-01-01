//! Application-owned browser I/O.
//!
//! Sundae ships no HTTP, timer, or asset capability layer (D62, D70). The wasm
//! build talks to `fetch` and `setTimeout` through `web-sys`; the host build
//! keeps the same signatures with honest errors so the shared app model still
//! compiles and unit-tests on the host.

/// Fetch a static file as raw bytes.
#[cfg(target_arch = "wasm32")]
pub async fn fetch_bytes(path: &str) -> Result<Vec<u8>, String> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;

    let window = web_sys::window().ok_or_else(|| "no browser window is available".to_owned())?;
    let response_value = JsFuture::from(window.fetch_with_str(path))
        .await
        .map_err(|error| format!("GET {path} failed: {}", describe(&error)))?;
    let response: web_sys::Response = response_value
        .dyn_into()
        .map_err(|_| format!("GET {path} did not return a Response"))?;
    if !response.ok() {
        return Err(format!(
            "GET {path} returned HTTP {} {}",
            response.status(),
            response.status_text()
        ));
    }
    let buffer = JsFuture::from(
        response
            .array_buffer()
            .map_err(|error| format!("GET {path}: arrayBuffer() failed: {}", describe(&error)))?,
    )
    .await
    .map_err(|error| format!("GET {path}: reading the body failed: {}", describe(&error)))?;
    Ok(js_sys::Uint8Array::new(&buffer).to_vec())
}

/// Wait for `ms` milliseconds without blocking the browser event loop.
#[cfg(target_arch = "wasm32")]
pub async fn delay(ms: i32) {
    use wasm_bindgen::JsCast;

    let Some(window) = web_sys::window() else {
        return;
    };
    let promise = js_sys::Promise::new(&mut |resolve, _reject| {
        let callback = wasm_bindgen::closure::Closure::once_into_js(move || {
            let _ = resolve.call0(&wasm_bindgen::JsValue::UNDEFINED);
        });
        let _ = window
            .set_timeout_with_callback_and_timeout_and_arguments_0(callback.unchecked_ref(), ms);
    });
    let _ = wasm_bindgen_futures::JsFuture::from(promise).await;
}

#[cfg(target_arch = "wasm32")]
fn describe(error: &wasm_bindgen::JsValue) -> String {
    error
        .as_string()
        .or_else(|| {
            js_sys::JSON::stringify(error)
                .ok()
                .and_then(|value| value.as_string())
        })
        .unwrap_or_else(|| format!("{error:?}"))
}

/// Host stub: the browser fetch path exists only in the wasm build.
#[cfg(not(target_arch = "wasm32"))]
pub async fn fetch_bytes(path: &str) -> Result<Vec<u8>, String> {
    Err(format!(
        "browser fetch for {path} is only available in the wasm build"
    ))
}

/// Host stub: no timer is needed outside the browser build.
#[cfg(not(target_arch = "wasm32"))]
pub async fn delay(_ms: i32) {}
