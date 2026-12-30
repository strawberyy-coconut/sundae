use sundae::{Asset, Dimensions, asset};

const LOGO: Asset = asset!("/tests/assets/logo.png");
const LOGO_COPY: Asset = asset!("/tests/assets/logo-copy.png");
const NOTES: Asset = asset!("/tests/assets/notes.txt");

#[test]
fn asset_macro_emits_source_metadata_and_bytes() {
    assert_eq!(LOGO.source(), "/tests/assets/logo.png");
    assert_eq!(LOGO.media_type(), "image/png");
    assert_eq!(
        LOGO.dimensions(),
        Some(Dimensions {
            width: 3,
            height: 2
        })
    );
    assert_eq!(LOGO.bytes(), LOGO_COPY.bytes());
    assert!(LOGO.bytes().starts_with(b"\x89PNG\r\n\x1a\n"));
    assert_eq!(LOGO.file_stem(), "logo");
    assert_eq!(LOGO.extension(), Some("png"));

    assert_eq!(LOGO.hash().len(), 64);
    assert!(LOGO.hash().chars().all(|c| c.is_ascii_hexdigit()));
    let hashed = LOGO.hashed_file_name();
    assert!(
        hashed.starts_with(&format!("logo.{}.png", LOGO.hash())),
        "{hashed}"
    );
}

#[test]
fn identical_content_has_the_same_hash_but_keeps_its_logical_source() {
    assert_eq!(LOGO.hash(), LOGO_COPY.hash());
    assert_eq!(LOGO.bytes(), LOGO_COPY.bytes());
    assert_ne!(LOGO.source(), LOGO_COPY.source());
    assert_ne!(LOGO, LOGO_COPY);
}

#[test]
fn non_image_assets_omit_dimensions() {
    assert_eq!(NOTES.source(), "/tests/assets/notes.txt");
    assert_eq!(NOTES.media_type(), "text/plain");
    assert_eq!(NOTES.dimensions(), None);
    assert_eq!(NOTES.bytes(), b"hello\n");
    assert_eq!(NOTES.extension(), Some("txt"));
    assert!(
        NOTES
            .hashed_file_name()
            .starts_with(&format!("notes.{}.txt", NOTES.hash()))
    );
}
