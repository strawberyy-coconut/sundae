//! App-owned axum server for the Guestbook wasm build.
//!
//! The server crate's build script builds the sibling `guestbook-app` crate for
//! wasm and bundles its output into this binary. Serving has an SPA fallback for
//! extensionless client routes and real 404s for missing files with extensions.

struct EmbeddedFile {
    path: &'static str,
    content_type: &'static str,
    bytes: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/embedded.rs"));

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let port: u16 = match std::env::args().nth(1) {
        Some(value) => value.parse()?,
        None => 8080,
    };
    let address = std::net::SocketAddr::from(([127, 0, 0, 1], port));
    let listener = tokio::net::TcpListener::bind(address).await?;
    println!("serving embedded Guestbook at http://{address}/");
    println!(
        "SPA fallback: extensionless paths return index.html; missing files with extensions 404"
    );
    axum::serve(listener, app()).await?;
    Ok(())
}

fn app() -> axum::Router {
    use axum::routing::any;

    axum::Router::new().fallback(any(serve))
}

async fn serve(method: axum::http::Method, uri: axum::http::Uri) -> axum::response::Response {
    use axum::body::Body;
    use axum::http::{StatusCode, header};
    use axum::response::{IntoResponse, Response};
    use std::path::{Component, Path};

    if method != axum::http::Method::GET && method != axum::http::Method::HEAD {
        return (StatusCode::METHOD_NOT_ALLOWED, "method not allowed").into_response();
    }

    let requested = uri.path().trim_start_matches('/');
    if Path::new(requested)
        .components()
        .any(|component| !matches!(component, Component::Normal(_)))
    {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    }

    let file = find_file(requested).or_else(|| {
        // Extensionless paths are client routes handled by the SPA; missing
        // files with extensions stay real 404s so asset-path mistakes show up.
        let has_extension = Path::new(requested).extension().is_some();
        if requested.is_empty() || !has_extension {
            find_file("index.html")
        } else {
            None
        }
    });
    let Some(file) = file else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };

    let body = if method == axum::http::Method::HEAD {
        Body::empty()
    } else {
        Body::from(file.bytes)
    };
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, file.content_type)
        .body(body)
        .expect("valid response")
}

fn find_file(path: &str) -> Option<&'static EmbeddedFile> {
    EMBEDDED.iter().find(|file| file.path == path)
}
