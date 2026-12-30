use std::fs;
use std::path::{Path, PathBuf};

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
    let manifest_dir = Path::new(&manifest_dir);
    let manifest_path = std::env::var_os("SUNDAE_ASSET_MANIFEST")
        .map(PathBuf::from)
        .or_else(|| {
            let default = manifest_dir
                .join("target")
                .join("sundae-build")
                .join("assets-manifest.json");
            default.exists().then_some(default)
        });
    expand_asset_at_with_manifest(&literal, facade, manifest_dir, manifest_path.as_deref())
}

#[cfg(test)]
fn expand_asset_at(
    literal: &LitStr,
    facade: &TokenStream,
    manifest_dir: &Path,
) -> syn::Result<TokenStream> {
    expand_asset_at_with_manifest(literal, facade, manifest_dir, None)
}

fn expand_asset_at_with_manifest(
    literal: &LitStr,
    facade: &TokenStream,
    manifest_dir: &Path,
    manifest_path: Option<&Path>,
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
    let mut computed_hash = String::with_capacity(digest.len() * 2);
    for byte in digest {
        computed_hash.push_str(&format!("{byte:02x}"));
    }

    let (hash, media_type) = match manifest_path {
        Some(manifest_path) => {
            let entry = read_manifest_entry(manifest_path, &logical, span)?;
            if entry.hash != computed_hash {
                return Err(syn::Error::new(
                    span,
                    format!(
                        "asset `{logical}` changed after the release asset manifest `{}` was generated (manifest hash {}, file hash {computed_hash}); rerun the build",
                        manifest_path.display(),
                        entry.hash
                    ),
                ));
            }
            if entry.media_type != media_type {
                return Err(syn::Error::new(
                    span,
                    format!(
                        "asset `{logical}` media type in the release asset manifest is `{}` but the file is `{media_type}`; rerun the build",
                        entry.media_type
                    ),
                ));
            }
            let expected_emitted = hashed_name(&logical, &entry.hash);
            if entry.emitted != expected_emitted {
                return Err(syn::Error::new(
                    span,
                    format!(
                        "asset `{logical}` has emitted name `{}` in the release asset manifest but `{expected_emitted}` was expected; rerun the build",
                        entry.emitted
                    ),
                ));
            }
            (entry.hash, entry.media_type)
        }
        None => (computed_hash, media_type.to_owned()),
    };

    let source_literal = LitStr::new(&logical, span);
    let media_literal = LitStr::new(&media_type, span);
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
            #media_literal,
            #hash_literal,
            #dimensions,
            ::core::include_bytes!(::core::concat!(::core::env!("CARGO_MANIFEST_DIR"), #source_literal)),
        )
    })
}

struct ManifestEntry {
    hash: String,
    media_type: String,
    emitted: String,
}

fn read_manifest_entry(
    manifest_path: &Path,
    logical: &str,
    span: Span,
) -> syn::Result<ManifestEntry> {
    let source = fs::read_to_string(manifest_path).map_err(|error| {
        syn::Error::new(
            span,
            format!(
                "failed to read asset manifest `{}`: {error}",
                manifest_path.display()
            ),
        )
    })?;
    let manifest: serde_json::Value = serde_json::from_str(&source).map_err(|error| {
        syn::Error::new(
            span,
            format!(
                "failed to parse asset manifest `{}`: {error}",
                manifest_path.display()
            ),
        )
    })?;
    let entries = manifest
        .get("entries")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| {
            syn::Error::new(
                span,
                format!(
                    "asset manifest `{}` has no `entries` array",
                    manifest_path.display()
                ),
            )
        })?;
    let entry = entries
        .iter()
        .find(|entry| entry.get("logical").and_then(serde_json::Value::as_str) == Some(logical))
        .ok_or_else(|| {
            syn::Error::new(
                span,
                format!(
                    "asset `{logical}` is not listed in the release asset manifest `{}`; declare it under [app] assets or rerun the build",
                    manifest_path.display()
                ),
            )
        })?;
    let string_field = |name: &str| {
        entry
            .get(name)
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .ok_or_else(|| {
                syn::Error::new(
                    span,
                    format!(
                        "asset manifest entry for `{logical}` is missing string field `{name}`"
                    ),
                )
            })
    };
    Ok(ManifestEntry {
        hash: string_field("hash")?,
        media_type: string_field("media_type")?,
        emitted: string_field("emitted")?,
    })
}

fn hashed_name(logical: &str, hash: &str) -> String {
    let file_name = logical
        .rsplit('/')
        .next()
        .expect("logical path has a file name");
    match file_name.rsplit_once('.') {
        Some((stem, extension)) => format!("{stem}.{hash}.{extension}"),
        None => format!("{file_name}.{hash}"),
    }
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
        bytes.extend_from_slice(&[0x02, 0x58]); // height 600
        bytes.extend_from_slice(&[0x03, 0x20]); // width 800
        assert_eq!(parse_jpeg(&bytes), Some((800, 600)));
    }

    #[test]
    fn parses_webp_vp8x_and_vp8l_dimensions() {
        let mut vp8x = vec![0u8; 30];
        vp8x[0..4].copy_from_slice(b"RIFF");
        vp8x[8..12].copy_from_slice(b"WEBP");
        vp8x[12..16].copy_from_slice(b"VP8X");
        vp8x[24..27].copy_from_slice(&[0x03, 0x00, 0x00]); // width - 1 = 3
        vp8x[27..30].copy_from_slice(&[0x01, 0x00, 0x00]); // height - 1 = 1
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
    fn reads_files_and_builds_metadata() {
        let dir = TempDir::new();
        fs::create_dir_all(dir.0.join("assets")).unwrap();
        fs::write(dir.0.join("assets/logo.png"), png_header(3, 2)).unwrap();

        let tokens = expand_asset_at(&literal("/assets/logo.png"), &quote!(::sundae), &dir.0)
            .unwrap()
            .to_string();
        assert!(tokens.contains("image/png"), "{tokens}");
        assert!(tokens.contains("width : 3u32"), "{tokens}");
        assert!(tokens.contains("height : 2u32"), "{tokens}");
        assert!(tokens.contains("include_bytes"), "{tokens}");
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

    fn digest(bytes: &[u8]) -> String {
        let digest = Sha256::digest(bytes);
        let mut hash = String::new();
        for byte in digest {
            hash.push_str(&format!("{byte:02x}"));
        }
        hash
    }

    fn write_manifest(dir: &Path, entries: serde_json::Value) -> PathBuf {
        let path = dir.join("assets-manifest.json");
        fs::write(
            &path,
            serde_json::to_string(&serde_json::json!({ "entries": entries })).unwrap(),
        )
        .unwrap();
        path
    }

    #[test]
    fn manifest_hash_is_used_and_validated_against_the_file() {
        let dir = TempDir::new();
        fs::create_dir_all(dir.0.join("assets")).unwrap();
        fs::write(dir.0.join("assets/photo.txt"), "photo").unwrap();
        let hash = digest(b"photo");
        let manifest = write_manifest(
            &dir.0,
            serde_json::json!([{
                "logical": "/assets/photo.txt",
                "hash": hash,
                "media_type": "text/plain",
                "emitted": format!("photo.{hash}.txt"),
            }]),
        );
        let tokens = expand_asset_at_with_manifest(
            &literal("/assets/photo.txt"),
            &quote!(::sundae),
            &dir.0,
            Some(&manifest),
        )
        .unwrap()
        .to_string();
        assert!(tokens.contains(&hash), "{tokens}");
        assert!(tokens.contains("text/plain"), "{tokens}");

        let missing = write_manifest(
            &dir.0,
            serde_json::json!([{
                "logical": "/assets/other.txt",
                "hash": hash,
                "media_type": "text/plain",
                "emitted": format!("other.{hash}.txt"),
            }]),
        );
        let error = expand_asset_at_with_manifest(
            &literal("/assets/photo.txt"),
            &quote!(::sundae),
            &dir.0,
            Some(&missing),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("not listed in the release asset manifest"),
            "{error}"
        );
        assert!(error.contains("/assets/photo.txt"), "{error}");

        let stale = write_manifest(
            &dir.0,
            serde_json::json!([{
                "logical": "/assets/photo.txt",
                "hash": "deadbeef",
                "media_type": "text/plain",
                "emitted": "photo.deadbeef.txt",
            }]),
        );
        let error = expand_asset_at_with_manifest(
            &literal("/assets/photo.txt"),
            &quote!(::sundae),
            &dir.0,
            Some(&stale),
        )
        .unwrap_err()
        .to_string();
        assert!(
            error.contains("changed after the release asset manifest"),
            "{error}"
        );
        assert!(error.contains("deadbeef"), "{error}");
        assert!(error.contains(&hash), "{error}");

        let wrong_emitted = write_manifest(
            &dir.0,
            serde_json::json!([{
                "logical": "/assets/photo.txt",
                "hash": hash,
                "media_type": "text/plain",
                "emitted": "photo.txt",
            }]),
        );
        let error = expand_asset_at_with_manifest(
            &literal("/assets/photo.txt"),
            &quote!(::sundae),
            &dir.0,
            Some(&wrong_emitted),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("emitted name"), "{error}");

        fs::write(&manifest, "{not-json").unwrap();
        let error = expand_asset_at_with_manifest(
            &literal("/assets/photo.txt"),
            &quote!(::sundae),
            &dir.0,
            Some(&manifest),
        )
        .unwrap_err()
        .to_string();
        assert!(error.contains("failed to parse asset manifest"), "{error}");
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
