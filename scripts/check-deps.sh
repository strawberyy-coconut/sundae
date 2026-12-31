#!/usr/bin/env bash
# Keep Sundae's crate boundaries honest: the `sundae` library crates form the
# public layer for iced, and the target/CLI crates form the downstream
# metaframework that consumes only the facade (D69, D70, D71). The check is
# intentionally textual: dependency direction is part of the design, not an
# implementation detail.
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

# Direct-dependency rules look only at depth 1 so a metaframework crate may use
# the `sundae` facade (whose own tree contains the library internals) without
# being allowed to name those internals itself.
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

# The logical core never depends on delivery, build tooling, renderers, or
# asset/web crates.
check_forbidden sundae-core sundae-target sundae-vanilla-target sundae-web-target sundae-cli sundae-macros iced iced-wgpu iced_wgpu iced-winit iced_winit iced-widget iced_widget iced-tiny-skia iced_tiny_skia sha2 web-sys js-sys wasm-bindgen

# Routing is shared with proc macros and must stay independent of iced and the UI runtime.
check_forbidden sundae-routing iced iced-core iced_core iced-runtime iced_runtime iced-widget iced_widget iced-futures iced_futures

# The target contract is pure traits and plain structs: no core, UI, CLI, or targets.
check_forbidden sundae-target iced iced-widget iced_widget sundae sundae-core sundae-macros sundae-routing sundae-vanilla-target sundae-web-target sundae-cli

# The metaframework sits downstream of the library: target crates and the CLI
# consume the public `sundae` facade only. They must name `sundae` directly and
# must never name library internals, the CLI, or each other directly.
check_forbidden sundae-vanilla-target sundae-web-target sundae-cli
check_forbidden sundae-web-target sundae-vanilla-target sundae-cli
check_direct_forbidden sundae-vanilla-target sundae-core sundae-macros sundae-routing sundae-web-target sundae-cli
check_direct_forbidden sundae-web-target sundae-core sundae-macros sundae-routing sundae-vanilla-target sundae-cli
check_direct_forbidden sundae-cli sundae sundae-core sundae-macros sundae-routing
check_required_direct sundae-vanilla-target sundae
check_required_direct sundae-web-target sundae

# Proc macros only emit tokens; they must not pull in the runtime, targets,
# the facade, or asset/web crates.
check_forbidden sundae-macros iced iced-core iced_core iced-runtime iced_runtime iced-widget iced_widget iced-futures iced_futures sundae-core sundae-target sundae-vanilla-target sundae-web-target sundae-cli sha2 web-sys js-sys wasm-bindgen

# The library facade must not depend on delivery targets, the CLI, or asset/web
# crates.
check_forbidden sundae sundae-target sundae-vanilla-target sundae-web-target sundae-cli sha2 web-sys js-sys wasm-bindgen

# The CLI package is both library and bin: the bin in src/main.rs registers the
# built-in targets, while every generic library module must stay target-free and
# must not contain a server, watcher, reload, or asset pipeline.
cli_lib_files=()
while IFS= read -r file; do
    [[ "$file" == "crates/sundae-cli/src/main.rs" ]] && continue
    cli_lib_files+=("$file")
done < <(find crates/sundae-cli/src -name '*.rs' | sort)

if grep -nE 'sundae_vanilla_target|sundae_web_target|NativeTarget|WebTarget|window_title|dev_port|axum|hyper|tower-http|ServeDir|TcpListener|notify|reload|asset|wasm|vanilla|\bweb\b|\bdev\b' "${cli_lib_files[@]}" \
    | grep -vE '(^|:)[0-9]+:[[:space:]]*(//|//!|\*)' >/dev/null; then
    echo "error: sundae-cli library modules must not contain target-, server-, or asset-specific code" >&2
    grep -nE 'sundae_vanilla_target|sundae_web_target|NativeTarget|WebTarget|window_title|dev_port|axum|hyper|tower-http|ServeDir|TcpListener|notify|reload|asset|wasm|vanilla|\bweb\b|\bdev\b' "${cli_lib_files[@]}" \
        | grep -vE '(^|:)[0-9]+:[[:space:]]*(//|//!|\*)' >&2 || true
    fail=1
fi

if grep -nE 'axum|hyper|tower-http|notify|warp|tiny_http' crates/sundae-cli/Cargo.toml >/dev/null; then
    echo "error: sundae-cli must not depend on HTTP server or file-watcher crates" >&2
    fail=1
fi

# src/main.rs is the default caller: it may register built-in targets, but must
# stay a thin registration wrapper.
main_lines="$(wc -l < crates/sundae-cli/src/main.rs)"
if [[ "$main_lines" -gt 30 ]]; then
    echo "error: crates/sundae-cli/src/main.rs must stay a thin registration wrapper (${main_lines} lines)" >&2
    fail=1
fi
if grep -nE 'TcpListener|axum|ServeDir|notify|reload|std::process::Command' crates/sundae-cli/src/main.rs >/dev/null; then
    echo "error: crates/sundae-cli/src/main.rs must not run servers, watchers, or processes" >&2
    fail=1
fi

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

# Examples prove the downstream boundary: the Field Notes app crate uses only
# `sundae`, and its custom iced launcher uses `sundae`, iced, and the app crate
# with no delivery crate.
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

EXAMPLE_PACKAGE="field-notes-app" check_example_forbidden examples/field-notes/Cargo.toml sundae-target sundae-vanilla-target sundae-web-target sundae-cli
EXAMPLE_PACKAGE="field-notes-iced" check_example_forbidden examples/field-notes/Cargo.toml sundae-target sundae-vanilla-target sundae-web-target sundae-cli

if [[ "$fail" -ne 0 ]]; then
    exit 1
fi
echo "dependency direction ok"
