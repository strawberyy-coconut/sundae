# Assets


> **Note (current implementation):** the manifest/manifest-validation/embedded-bytes design below is superseded by D67. `asset!` now emits a metadata-only descriptor; native resolves it relative to the working directory, web resolves it to a URL under the serving root (fetched into an in-memory image handle on wasm), and `sundae bundle` copies `<app_root>/assets` into `<out>/assets`. See the README and `crates/sundae-core/src/asset.rs`.

Sundae gives application code one logical way to refer to a file. The target decides how that file
is delivered: embedded in the native executable or served by URL from the web build. Pages and
views do not branch on the target to choose a delivery mechanism.

## `asset!`

An asset declaration is a `const` value with compile-time metadata:

```rust
// src/assets.rs
use sundae::asset;

pub const LOGO: Asset = asset!("/assets/logo.png");
pub const INTER: Asset = asset!("/assets/fonts/Inter.woff2");
pub const EMPTY_STATE: Asset = asset!("/assets/empty-state.svg");
```

A logical asset carries:

- its normalized source path and identity;
- its media type;
- a content hash computed from the file;
- intrinsic metadata parsed from the file header where known, such as image dimensions;
- a target-gated payload: embedded bytes for an embedding strategy, or a resolved URL for a serving
  strategy.

Image dimensions are parsed at compile time so layout does not wait on asynchronous decoding to
reserve the correct aspect ratio. Unknown formats simply omit the metadata rather than failing the
build.

Paths are declared root-relative and resolved against the application root. Missing files fail
compilation with a macro error pointing at the declaration. The first version supports local
project assets; module-relative paths, aliases, per-asset strategy overrides, remote URLs with
checksums, and optional assets are deferred.

## Asset strategy

The target selects how assets are delivered:

```rust
pub enum AssetStrategy {
    Embed,
    HashedUrl { base: String },
    Inline,
}
```

- **Embed** puts the bytes in the binary and resolves the asset to an in-memory handle. A copies of
  the native executable continue to work with no asset directory beside it.
- **HashedUrl** copies the file into the built output under a content-addressed name and resolves
  the asset to its public URL or an image source understood by the target’s iced loader. Web release
  builds use this.
- **Inline** is available for small assets a target wants to include in a generated text artifact.
  It is not the default for web or native.

The strategy is chosen by the target build, typically through a feature the target enables, not by
hardcoding `cfg(target_arch = "wasm32")`. A custom wasm target may want embedded bytes; a non-wasm
target may serve assets over a local protocol. Application code never checks an asset’s strategy.

Views accept `Asset` values through iced image widgets or application helpers and resolve them
through the target binding. They do not decide whether to embed or fetch, and they do not read files
from disk at runtime.

## Development and release

Development favors not rebuilding Rust when an asset changes. Release favors immutable names and
cacheable output.

- **Development:** the asset resolves to its unhashed logical path, served by the dev server.
  Editing an image or font does not require recompiling the wasm module. The browser reloads or
  re-requests the changed file.
- **Release:** the build hashes and copies assets into the output directory. The application binary
  resolves hashes from build-time metadata, so the emitted `asset!` value and the copied file agree.

The ordering is significant:

```text
hooks → asset hashing and manifest → cargo build → copy/assemble dist
```

Hooks may generate assets, so they run first. Hashing and manifest generation finish before Rust
compilation because asset identities are embedded in the binary or wasm module. Copying and final
assembly happen after compilation.

## Release hash contract

Release builds embed content identities from a manifest generated after hooks and before macro
expansion. `asset!` reads that generated manifest at compile time and emits the logical asset with its
content hash and target payload; the emitted files are copied under the same names after
compilation, so the program and output directory agree by construction.

The generated dependency metadata records every referenced asset and consumed hook output as a Cargo
dependency, using a generated manifest read through `include_str!` and build-script
`rerun-if-changed` instructions. An incremental native build or web release build that retains a
stale hash is a defect covered by integration tests for changed source assets, changed hook outputs,
and new generated assets.

In development, an unhashed URL removes the recompilation problem for asset-only changes. A changed
asset declaration’s dimensions or media type still requires a Rust rebuild, as it should.

A runtime manifest that maps logical paths to hashed URLs without embedding identities is deferred.
It avoids rebuilding the wasm module when an asset changes, but makes the binary and manifest a
deployed pair; the embedded contract is the baseline and has a simpler failure model.

## Build output

A release asset pipeline produces:

- the content-addressed files in the output directory;
- an output manifest mapping each logical asset and content hash to its emitted name;
- the target-specific compile-time data needed to resolve an `Asset` (embedded bytes or hashed URL
  identity);
- dependency information for incremental rebuilds.

The bundler reads application asset declarations and hook outputs. It does not scan arbitrary
files into the bundle by default; assets enter the pipeline by being declared or by being listed as
hook outputs consumed by a declaration. This keeps unused files out and makes every shipped asset
traceable to code or configuration.

When a hook produces a directory of many files, the hook emits a generated manifest or Rust module
that declares them as assets. The application includes that generated module explicitly and refers
to the generated constants; the core never scans a hook output directory on its own.

## Deferred

- `option_asset!` for files that may be absent.
- Remote assets with integrity checksums, fetch policy, and fallback.
- `{mod}/`-relative path forms and per-asset delivery overrides.
- A runtime-only hashed-URL manifest mode.
- Preload or priority hints for target loaders that support them.
- Image transformation and re-encoding during bundling.
- Font subsetting and registration helpers beyond target font loading.
