use sundae_core::HttpRequest;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
pub fn ping() -> String {
    "pong".to_owned()
}

#[wasm_bindgen]
pub async fn run_capability_test(http_url: String) -> String {
    let capabilities = sundae_web_target::capabilities();
    let clock_before = capabilities.clock().now_millis();
    let storage = capabilities.storage();
    let storage_set = storage
        .set("browser-cap-key".to_owned(), b"browser-value".to_vec())
        .await;
    let storage_get = storage.get("browser-cap-key".to_owned()).await;
    let http = capabilities
        .http()
        .execute(HttpRequest::get(http_url))
        .await;
    let clipboard_write = capabilities
        .clipboard()
        .write_text("browser-clip".to_owned())
        .await;
    let clipboard_read = capabilities.clipboard().read_text().await;
    let clock_after = capabilities.clock().now_millis();

    let storage_ok = storage_set.is_ok()
        && matches!(&storage_get, Ok(Some(bytes)) if bytes == b"browser-value");
    let http_status = http.as_ref().map(|response| response.status).ok();
    let http_body = http
        .as_ref()
        .ok()
        .map(|response| String::from_utf8_lossy(&response.body).into_owned());
    let http_error = http.as_ref().err().map(|error| error.message.clone());
    let clipboard_read_ok = matches!(&clipboard_read, Ok(text) if text == "browser-clip");
    let clipboard_read_error = clipboard_read.as_ref().err().map(|error| error.message.clone());

    serde_json::json!({
        "clock_before": clock_before,
        "clock_after": clock_after,
        "storage_ok": storage_ok,
        "storage_error": storage_set.err().map(|error| error.message).or_else(|| storage_get.err().map(|error| error.message)),
        "http_status": http_status,
        "http_body": http_body,
        "http_error": http_error,
        "clipboard_write_ok": clipboard_write.is_ok(),
        "clipboard_write_error": clipboard_write.err().map(|error| error.message),
        "clipboard_read_ok": clipboard_read_ok,
        "clipboard_read_error": clipboard_read_error,
    })
    .to_string()
}
