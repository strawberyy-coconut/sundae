#!/usr/bin/env bash
# Keep Sundae's crate boundaries honest. The check is intentionally textual:
# dependency direction is part of the design, not an implementation detail.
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

# The logical core never depends on delivery, build tooling, or renderers.
check_forbidden sundae-core sundae-target sundae-vanilla-target sundae-web-target sundae-cli sundae-macros iced iced-wgpu iced_wgpu iced-winit iced_winit iced-widget iced_widget iced-tiny-skia iced_tiny_skia

# Routing is shared with proc macros and must stay independent of iced and the UI runtime.
check_forbidden sundae-routing iced iced-core iced_core iced-runtime iced_runtime iced-widget iced_widget iced-futures iced_futures

# The target contract is pure traits and plain structs: no core, UI, CLI, or targets.
check_forbidden sundae-target iced iced-widget iced_widget sundae sundae-core sundae-macros sundae-routing sundae-vanilla-target sundae-web-target sundae-cli

# Target crates are self-contained: they may depend on the contract and core,
# never on the CLI, the facade, macros, or each other.
check_forbidden sundae-vanilla-target sundae sundae-web-target sundae-cli sundae-macros
check_forbidden sundae-web-target sundae sundae-vanilla-target sundae-cli sundae-macros

# Proc macros only emit tokens; they must not pull in the runtime, targets, or the facade.
check_forbidden sundae-macros iced iced-core iced_core iced-runtime iced_runtime iced-widget iced_widget iced-futures iced_futures sundae-core sundae-target sundae-vanilla-target sundae-web-target sundae-cli

# The facade must not depend on delivery targets or the CLI.
check_forbidden sundae sundae-target sundae-vanilla-target sundae-web-target sundae-cli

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

if [[ "$fail" -ne 0 ]]; then
    exit 1
fi
echo "dependency direction ok"
