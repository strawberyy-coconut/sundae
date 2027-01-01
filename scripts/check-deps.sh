#!/usr/bin/env bash
# Keep Sundae's crate boundaries honest: the `sundae` library crates form the
# public layer for iced, and the platform driver crates consume only the facade
# (D69, D70, D71). The check is intentionally textual: dependency direction is
# part of the design, not an implementation detail.
set -euo pipefail

cd "$(dirname "$0")/.."

fail=0

check_forbidden() {
    local crate="$1"
    shift
    local tree
    tree="$(cargo tree -p "$crate" --prefix none --edges normal 2>/dev/null || true)"
    for forbidden in "$@"; do
        if grep -Eq "^${forbidden}( |$)" <<<"$tree"; then
            echo "error: ${crate} must not depend on ${forbidden}" >&2
            fail=1
        fi
    done
}

# Direct-dependency rules look only at depth 1 so a driver crate may use the
# `sundae` facade (whose own tree contains the library internals) without being
# allowed to name those internals itself.
check_direct_forbidden() {
    local crate="$1"
    shift
    local tree
    tree="$(cargo tree -p "$crate" --depth 1 --prefix none --edges normal 2>/dev/null || true)"
    for forbidden in "$@"; do
        if grep -Eq "^${forbidden}( |$)" <<<"$tree"; then
            echo "error: ${crate} must not directly depend on ${forbidden}" >&2
            fail=1
        fi
    done
}

check_required_direct() {
    local crate="$1"
    shift
    local tree
    tree="$(cargo tree -p "$crate" --depth 1 --prefix none --edges normal 2>/dev/null || true)"
    for required in "$@"; do
        if ! grep -Eq "^${required}( |$)" <<<"$tree"; then
            echo "error: ${crate} must directly depend on ${required}" >&2
            fail=1
        fi
    done
}

# The logical core never depends on drivers, build tooling, renderers, or
# asset/web crates.
check_forbidden sundae-core sundae-vanilla-driver sundae-web-driver sundae-macros iced iced-wgpu iced_wgpu iced-winit iced_winit iced-widget iced_widget iced-tiny-skia iced_tiny_skia sha2 web-sys js-sys wasm-bindgen

# Routing is shared with proc macros and must stay independent of iced and the UI runtime.
check_forbidden sundae-routing iced iced-core iced_core iced-runtime iced_runtime iced-widget iced_widget iced-futures iced_futures

# The drivers sit downstream of the library: they consume the public `sundae`
# facade only. They must name `sundae` directly and must never name library
# internals or each other directly.
check_forbidden sundae-vanilla-driver sundae-web-driver
check_forbidden sundae-web-driver sundae-vanilla-driver
check_direct_forbidden sundae-vanilla-driver sundae-core sundae-macros sundae-routing sundae-web-driver
check_direct_forbidden sundae-web-driver sundae-core sundae-macros sundae-routing sundae-vanilla-driver
check_required_direct sundae-vanilla-driver sundae
check_required_direct sundae-web-driver sundae

# Proc macros only emit tokens; they must not pull in the runtime, drivers,
# the facade, or asset/web crates.
check_forbidden sundae-macros iced iced-core iced_core iced-runtime iced_runtime iced-widget iced_widget iced-futures iced_futures sundae-core sundae-vanilla-driver sundae-web-driver sha2 web-sys js-sys wasm-bindgen

# The library facade must not depend on drivers or asset/web crates.
check_forbidden sundae sundae-vanilla-driver sundae-web-driver sha2 web-sys js-sys wasm-bindgen

# Library crates must not reintroduce an asset concept of their own (D70).
library_sources=()
while IFS= read -r file; do
    library_sources+=("$file")
done < <(find crates/sundae/src crates/sundae-core/src crates/sundae-macros/src crates/sundae-routing/src -name '*.rs' | sort)
if grep -nE 'asset!|AssetStrategy|AssetSource|HasAssets|\bAsset\b|sundae::image' "${library_sources[@]}" >/dev/null; then
    echo "error: library crates must not contain asset declarations, strategies, or the Assets extractor" >&2
    grep -nE 'asset!|AssetStrategy|AssetSource|HasAssets|\bAsset\b|sundae::image' "${library_sources[@]}" >&2 || true
    fail=1
fi

# Platform drivers host apps and provide platform history (and later persistent
# state storage only); they do not compile, bundle, or serve applications.
driver_sources=()
while IFS= read -r file; do
    driver_sources+=("$file")
done < <(find crates/sundae-drivers -path '*/src/*.rs' | sort)
if grep -nE 'std::process::Command|wasm-bindgen|wasm_bindgen_cli|TcpListener|axum|hyper|ServeDir|notify|bundle|Bundl' "${driver_sources[@]}" \
    | grep -vE '(^|:)[0-9]+:[[:space:]]*(//|//!|\*)' >/dev/null; then
    echo "error: driver crates must not compile, bundle, or serve applications" >&2
    grep -nE 'std::process::Command|wasm-bindgen|wasm_bindgen_cli|TcpListener|axum|hyper|ServeDir|notify|bundle|Bundl' "${driver_sources[@]}" \
        | grep -vE '(^|:)[0-9]+:[[:space:]]*(//|//!|\*)' >&2 || true
    fail=1
fi

# Examples prove the downstream boundary: the Field Notes app crate uses only
# `sundae`, and its custom iced launcher uses `sundae`, iced, and the app crate
# with no driver crate.
check_example_forbidden() {
    local manifest="$1"
    shift
    local package_args=()
    if [[ -n "${EXAMPLE_PACKAGE:-}" ]]; then
        package_args=(-p "$EXAMPLE_PACKAGE")
    fi
    local tree
    tree="$(cargo tree --manifest-path "$manifest" "${package_args[@]}" --prefix none --edges normal 2>/dev/null || true)"
    for forbidden in "$@"; do
        if grep -Eq "^${forbidden}( |$)" <<<"$tree"; then
            echo "error: ${manifest} (${EXAMPLE_PACKAGE:-workspace}) must not depend on ${forbidden}" >&2
            fail=1
        fi
    done
}

check_example_direct_forbidden() {
    local manifest="$1"
    shift
    local package_args=()
    if [[ -n "${EXAMPLE_PACKAGE:-}" ]]; then
        package_args=(-p "$EXAMPLE_PACKAGE")
    fi
    if [[ -n "${EXAMPLE_TARGET:-}" ]]; then
        package_args+=(--target "$EXAMPLE_TARGET")
    fi
    local tree
    tree="$(cargo tree --manifest-path "$manifest" "${package_args[@]}" --depth 1 --prefix none --edges normal 2>/dev/null || true)"
    for forbidden in "$@"; do
        if grep -Eq "^${forbidden}( |$)" <<<"$tree"; then
            echo "error: ${manifest} (${EXAMPLE_PACKAGE:-workspace}) must not directly depend on ${forbidden}" >&2
            fail=1
        fi
    done
}

check_example_required_direct() {
    local manifest="$1"
    shift
    local package_args=()
    if [[ -n "${EXAMPLE_PACKAGE:-}" ]]; then
        package_args=(-p "$EXAMPLE_PACKAGE")
    fi
    if [[ -n "${EXAMPLE_TARGET:-}" ]]; then
        package_args+=(--target "$EXAMPLE_TARGET")
    fi
    local tree
    tree="$(cargo tree --manifest-path "$manifest" "${package_args[@]}" --depth 1 --prefix none --edges normal 2>/dev/null || true)"
    for required in "$@"; do
        if ! grep -Eq "^${required}( |$)" <<<"$tree"; then
            echo "error: ${manifest} (${EXAMPLE_PACKAGE:-workspace}) must directly depend on ${required}" >&2
            fail=1
        fi
    done
}

# Validation apps are single-target and single-driver. Each app crate depends
# only on the `sundae` facade (plus app-owned platform crates); each launcher
# touches only its own driver crate.
EXAMPLE_PACKAGE="field-notes-app" check_example_forbidden Cargo.toml sundae-vanilla-driver sundae-web-driver ledger-driver
EXAMPLE_PACKAGE="field-notes-app" check_example_direct_forbidden Cargo.toml sundae-core sundae-macros sundae-routing sundae-vanilla-driver sundae-web-driver
EXAMPLE_PACKAGE="field-notes-native" check_example_forbidden Cargo.toml sundae-web-driver ledger-driver
EXAMPLE_PACKAGE="field-notes-native" check_example_direct_forbidden Cargo.toml sundae sundae-core sundae-macros sundae-routing sundae-web-driver
EXAMPLE_PACKAGE="field-notes-native" check_example_required_direct Cargo.toml sundae-vanilla-driver

EXAMPLE_PACKAGE="guestbook-app" check_example_forbidden Cargo.toml sundae-vanilla-driver sundae-web-driver ledger-driver
EXAMPLE_PACKAGE="guestbook-app" check_example_direct_forbidden Cargo.toml sundae-core sundae-macros sundae-routing sundae-vanilla-driver sundae-web-driver
EXAMPLE_TARGET="wasm32-unknown-unknown" EXAMPLE_PACKAGE="guestbook-web" check_example_forbidden Cargo.toml sundae-vanilla-driver ledger-driver
EXAMPLE_TARGET="wasm32-unknown-unknown" EXAMPLE_PACKAGE="guestbook-web" check_example_direct_forbidden Cargo.toml sundae sundae-core sundae-macros sundae-routing sundae-vanilla-driver
EXAMPLE_TARGET="wasm32-unknown-unknown" EXAMPLE_PACKAGE="guestbook-web" check_example_required_direct Cargo.toml sundae-web-driver

EXAMPLE_PACKAGE="ledger-app" check_example_forbidden Cargo.toml sundae-vanilla-driver sundae-web-driver ledger-driver
EXAMPLE_PACKAGE="ledger-app" check_example_direct_forbidden Cargo.toml sundae-core sundae-macros sundae-routing sundae-vanilla-driver sundae-web-driver ledger-driver
EXAMPLE_PACKAGE="ledger-driver" check_example_forbidden Cargo.toml sundae-vanilla-driver sundae-web-driver ledger-app
EXAMPLE_PACKAGE="ledger-driver" check_example_direct_forbidden Cargo.toml sundae-core sundae-macros sundae-routing sundae-vanilla-driver sundae-web-driver ledger-app
EXAMPLE_PACKAGE="ledger-driver" check_example_required_direct Cargo.toml sundae
EXAMPLE_PACKAGE="ledger-launcher" check_example_forbidden Cargo.toml sundae-vanilla-driver sundae-web-driver
EXAMPLE_PACKAGE="ledger-launcher" check_example_direct_forbidden Cargo.toml sundae sundae-core sundae-macros sundae-routing sundae-vanilla-driver sundae-web-driver

# Validation apps prove the public surface only: no example source may import
# the hidden macro-support module.
example_sources=()
while IFS= read -r file; do
    example_sources+=("$file")
done < <(find examples -path '*/src/*.rs' -not -path '*/target/*' | sort)
private_hits="$(grep -n '__private' "${example_sources[@]}" | grep -vE '^[^:]+:[0-9]+:[[:space:]]*//' || true)"
if [[ -n "$private_hits" ]]; then
    echo "error: validation apps must use only the public sundae facade (found __private)" >&2
    echo "$private_hits" >&2
    fail=1
fi

if [[ "$fail" -ne 0 ]]; then
    exit 1
fi
echo "dependency direction ok"
