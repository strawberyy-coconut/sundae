use iced_widget::image::Handle;
use sundae_core::{Asset, AssetSource, Assets};

/// Build an iced image widget from a logical asset resolved through the host
/// strategy.
///
/// Native hosts resolve the asset to a file path (relative to the working
/// directory or inside a bundle folder). Web hosts resolve it to a URL; iced
/// 0.14 does not fetch URL image handles on wasm, so the web build fetches the
/// bytes into an in-memory handle (cached per URL).
pub fn image(assets: &Assets<'_>, asset: &Asset) -> iced_widget::image::Image {
    let handle = handle_for(assets.resolve(asset));
    iced_widget::image(handle)
}

#[cfg(not(target_arch = "wasm32"))]
fn handle_for(source: AssetSource) -> Handle {
    match source {
        AssetSource::Path(path) => Handle::from_path(path),
        AssetSource::Url(url) => Handle::from_path(url),
    }
}

#[cfg(target_arch = "wasm32")]
fn handle_for(source: AssetSource) -> Handle {
    match source {
        AssetSource::Path(path) => Handle::from_path(path),
        AssetSource::Url(url) => fetch_handle(&url),
    }
}

#[cfg(target_arch = "wasm32")]
fn fetch_handle(url: &str) -> Handle {
    use std::cell::RefCell;
    use std::collections::HashMap;

    thread_local! {
        static CACHE: RefCell<HashMap<String, Handle>> = RefCell::new(HashMap::new());
    }

    if let Some(handle) = CACHE.with(|cache| cache.borrow().get(url).cloned()) {
        return handle;
    }

    let handle = fetch_bytes(url)
        .map(Handle::from_bytes)
        .unwrap_or_else(|| Handle::from_path(url));
    CACHE.with(|cache| {
        cache.borrow_mut().insert(url.to_owned(), handle.clone());
    });
    handle
}

#[cfg(target_arch = "wasm32")]
fn fetch_bytes(url: &str) -> Option<Vec<u8>> {
    let xhr = web_sys::XmlHttpRequest::new().ok()?;
    xhr.open_with_async("GET", url, false).ok()?;
    xhr.set_response_type(web_sys::XmlHttpRequestResponseType::Arraybuffer);
    xhr.send().ok()?;
    let response = xhr.response().ok()?;
    if !xhr
        .status()
        .map(|status| (200..300).contains(&status))
        .unwrap_or(false)
    {
        return None;
    }
    let buffer = js_sys::Uint8Array::new(&response);
    Some(buffer.to_vec())
}
