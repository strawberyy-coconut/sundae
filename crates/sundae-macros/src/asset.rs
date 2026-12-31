use std::fs;
use std::path::Path;

use proc_macro2::{Span, TokenStream};
use quote::quote;
use sha2::{Digest, Sha256};
use syn::LitStr;

pub(crate) fn expand_asset(input: TokenStream, facade: &TokenStream) -> syn::Result<TokenStream> {
    let literal: LitStr = syn::parse2(input)?;
    let manifest_dir = std::env::var_os("CARGO_MANIFEST_DIR").ok_or_else(|| {
        syn::Error::new(
            literal.span(),
            "CARGO_MANIFEST_DIR is not set; asset! must be expanded by Cargo",
        )
    })?;
    expand_asset_at(&literal, facade, Path::new(&manifest_dir))
}

fn expand_asset_at(
    literal: &LitStr,
    facade: &TokenStream,
    manifest_dir: &Path,
) -> syn::Result<TokenStream> {
    let span = literal.span();
    let logical = literal.value();
    validate_logical_path(&logical, span)?;

    let relative = logical
        .strip_prefix('/')
        .expect("validated root-relative path");
    let resolved = manifest_dir.join(relative);
    let bytes = fs::read(&resolved).map_err(|error| {
        syn::Error::new(
            span,
            format!(
                "failed to read asset `{logical}` at `{}`: {error}",
                resolved.display()
            ),
        )
    })?;

    let media_type = media_type_for(&logical);
    let dimensions = parse_dimensions(&bytes, media_type);
    let digest = Sha256::digest(&bytes);
    let mut hash = String::with_capacity(digest.len() * 2);
    for byte in digest {
        hash.push_str(&format!("{byte:02x}"));
    }

    let source_literal = LitStr::new(&logical, span);
    let media_literal = LitStr::new(media_type, span);
    let hash_literal = LitStr::new(&hash, span);
    let dimensions = match dimensions {
        Some((width, height)) => quote! {
            ::core::option::Option::Some(#facade::Dimensions { width: #width, height: #height })
        },
        None => quote!(::core::option::Option::None),
    };

    Ok(quote! {
        #facade::Asset::new(
            #source_literal,
            ::core::concat!(::core::env!("CARGO_MANIFEST_DIR"), #source_literal),
            #media_literal,
            #hash_literal,
            #dimensions,
        )
    })
}

fn validate_logical_path(logical: &str, span: Span) -> syn::Result<()> {
    if !logical.starts_with('/') {
        return Err(syn::Error::new(
            span,
            format!("asset path `{logical}` must be root-relative and start with `/`"),
        ));
    }
    if logical.contains(['?', '#', '\\']) {
        return Err(syn::Error::new(
            span,
            format!("asset path `{logical}` must be a plain root-relative file path"),
        ));
    }
    let segments: Vec<&str> = logical.trim_start_matches('/').split('/').collect();
    if segments.is_empty()
        || segments
            .iter()
            .any(|segment| segment.is_empty() || matches!(*segment, "." | ".."))
    {
        return Err(syn::Error::new(
            span,
            format!("asset path `{logical}` must not contain empty, `.` or `..` segments"),
        ));
    }
    Ok(())
}

fn media_type_for(path: &str) -> &'static str {
    let extension = path
        .rsplit('/')
        .next()
        .and_then(|name| name.rsplit_once('.'))
        .map(|(_, extension)| extension.to_ascii_lowercase());
    match extension.as_deref() {
        Some("png") => "image/png",
        Some("jpg" | "jpeg") => "image/jpeg",
        Some("gif") => "image/gif",
        Some("webp") => "image/webp",
        Some("svg") => "image/svg+xml",
        Some("ico") => "image/x-icon",
        Some("woff2") => "font/woff2",
        Some("woff") => "font/woff",
        Some("ttf") => "font/ttf",
        Some("otf") => "font/otf",
        Some("css") => "text/css",
        Some("js") => "text/javascript",
        Some("json") => "application/json",
        Some("txt") => "text/plain",
        Some("html") => "text/html",
        Some("wasm") => "application/wasm",
        _ => "application/octet-stream",
    }
}

fn parse_dimensions(bytes: &[u8], media_type: &str) -> Option<(u32, u32)> {
    match media_type {
        "image/png" => parse_png(bytes),
        "image/gif" => parse_gif(bytes),
        "image/jpeg" => parse_jpeg(bytes),
        "image/webp" => parse_webp(bytes),
        _ => None,
    }
}

fn parse_png(bytes: &[u8]) -> Option<(u32, u32)> {
    const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
    if bytes.len() < 24 || &bytes[..8] != SIGNATURE || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let width = u32::from_be_bytes(bytes[16..20].try_into().ok()?);
    let height = u32::from_be_bytes(bytes[20..24].try_into().ok()?);
    Some((width, height))
}

fn parse_gif(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 10 || !(bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return None;
    }
    let width = u16::from_le_bytes(bytes[6..8].try_into().ok()?) as u32;
    let height = u16::from_le_bytes(bytes[8..10].try_into().ok()?) as u32;
    Some((width, height))
}

fn parse_jpeg(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut offset = 2;
    while offset + 3 < bytes.len() {
        if bytes[offset] != 0xFF {
            return None;
        }
        while offset < bytes.len() && bytes[offset] == 0xFF {
            offset += 1;
        }
        if offset >= bytes.len() {
            return None;
        }
        let marker = bytes[offset];
        offset += 1;
        match marker {
            0xD8 | 0xD9 | 0x01 | 0xD0..=0xD7 => continue,
            0xDA => return None,
            _ => {}
        }
        if offset + 2 > bytes.len() {
            return None;
        }
        let length = u16::from_be_bytes(bytes[offset..offset + 2].try_into().ok()?) as usize;
        if length < 2 {
            return None;
        }
        let is_sof = matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        );
        if is_sof {
            if offset + 7 > bytes.len() {
                return None;
            }
            let height = u16::from_be_bytes(bytes[offset + 3..offset + 5].try_into().ok()?) as u32;
            let width = u16::from_be_bytes(bytes[offset + 5..offset + 7].try_into().ok()?) as u32;
            return Some((width, height));
        }
        offset += length;
    }
    None
}

fn parse_webp(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 30 || &bytes[0..4] != b"RIFF" || &bytes[8..12] != b"WEBP" {
        return None;
    }
    match &bytes[12..16] {
        b"VP8X" => {
            let width = 1 + u32::from_le_bytes([bytes[24], bytes[25], bytes[26], 0]);
            let height = 1 + u32::from_le_bytes([bytes[27], bytes[28], bytes[29], 0]);
            Some((width, height))
        }
        b"VP8 " => {
            if bytes[23..26] != [0x9D, 0x01, 0x2A] {
                return None;
            }
            let width = (u16::from_le_bytes([bytes[26], bytes[27]]) & 0x3FFF) as u32;
            let height = (u16::from_le_bytes([bytes[28], bytes[29]]) & 0x3FFF) as u32;
            Some((width, height))
        }
        b"VP8L" => {
            if bytes[20] != 0x2F {
                return None;
            }
            let bits = u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]);
            let width = (bits & 0x3FFF) + 1;
            let height = ((bits >> 14) & 0x3FFF) + 1;
            Some((width, height))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};

    use quote::quote;

    use super::*;

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::SeqCst);
            let path =
                std::env::temp_dir().join(format!("sundae-asset-test-{}-{id}", std::process::id()));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn literal(value: &str) -> LitStr {
        LitStr::new(value, Span::call_site())
    }

    fn png_header(width: u32, height: u32) -> Vec<u8> {
        let mut bytes = b"\x89PNG\r\n\x1a\n\x00\x00\x00\x0dIHDR".to_vec();
        bytes.extend_from_slice(&width.to_be_bytes());
        bytes.extend_from_slice(&height.to_be_bytes());
        bytes
    }

    #[test]
    fn parses_png_and_gif_dimensions() {
        assert_eq!(parse_png(&png_header(4, 3)), Some((4, 3)));
        assert_eq!(parse_gif(b"GIF89a\x10\x00\x20\x00rest"), Some((16, 32)));
        assert_eq!(parse_gif(b"not-a-gif"), None);
    }

    #[test]
    fn parses_jpeg_sof_dimensions() {
        let mut bytes = vec![0xFF, 0xD8];
        bytes.extend_from_slice(&[0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00]);
        bytes.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x11, 0x08]);
        bytes.extend_from_slice(&[0x02, 0x58]);
        bytes.extend_from_slice(&[0x03, 0x20]);
        assert_eq!(parse_jpeg(&bytes), Some((800, 600)));
    }

    #[test]
    fn parses_webp_vp8x_and_vp8l_dimensions() {
        let mut vp8x = vec![0u8; 30];
        vp8x[0..4].copy_from_slice(b"RIFF");
        vp8x[8..12].copy_from_slice(b"WEBP");
        vp8x[12..16].copy_from_slice(b"VP8X");
        vp8x[24..27].copy_from_slice(&[0x03, 0x00, 0x00]);
        vp8x[27..30].copy_from_slice(&[0x01, 0x00, 0x00]);
        assert_eq!(parse_webp(&vp8x), Some((4, 2)));

        let mut vp8l = vec![0u8; 30];
        vp8l[0..4].copy_from_slice(b"RIFF");
        vp8l[8..12].copy_from_slice(b"WEBP");
        vp8l[12..16].copy_from_slice(b"VP8L");
        vp8l[20] = 0x2F;
        let bits: u32 = (4 - 1) | ((5 - 1) << 14);
        vp8l[21..25].copy_from_slice(&bits.to_le_bytes());
        assert_eq!(parse_webp(&vp8l), Some((4, 5)));
    }

    #[test]
    fn reads_files_and_builds_metadata_without_embedding() {
        let dir = TempDir::new();
        fs::create_dir_all(dir.0.join("assets")).unwrap();
        fs::write(dir.0.join("assets/logo.png"), png_header(3, 2)).unwrap();

        let tokens = expand_asset_at(&literal("/assets/logo.png"), &quote!(::sundae), &dir.0)
            .unwrap()
            .to_string();
        assert!(tokens.contains("image/png"), "{tokens}");
        assert!(tokens.contains("width : 3u32"), "{tokens}");
        assert!(tokens.contains("height : 2u32"), "{tokens}");
        assert!(tokens.contains("Asset :: new"), "{tokens}");
        assert!(!tokens.contains("include_bytes"), "{tokens}");
    }

    #[test]
    fn rejects_relative_and_escaping_paths() {
        let dir = TempDir::new();
        let relative = expand_asset_at(&literal("assets/logo.png"), &quote!(::sundae), &dir.0)
            .unwrap_err()
            .to_string();
        assert!(relative.contains("root-relative"), "{relative}");

        let escaping = expand_asset_at(&literal("/../secret"), &quote!(::sundae), &dir.0)
            .unwrap_err()
            .to_string();
        assert!(escaping.contains("`..`"), "{escaping}");
    }

    #[test]
    fn reports_missing_file_with_logical_and_resolved_paths() {
        let dir = TempDir::new();
        let error = expand_asset_at(&literal("/assets/missing.png"), &quote!(::sundae), &dir.0)
            .unwrap_err()
            .to_string();
        assert!(error.contains("/assets/missing.png"), "{error}");
        assert!(error.contains("missing.png"), "{error}");
        assert!(error.contains(&dir.0.display().to_string()), "{error}");
    }
}
