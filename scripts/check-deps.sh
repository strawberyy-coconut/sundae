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

# The logical core never depends on delivery, build tooling, the kit, or renderers.
check_forbidden sundae-core sundae-target sundae-build sundae-vanilla-target sundae-web-target sundae-cli sundae-kit sundae-macros iced iced-wgpu iced_wgpu iced-winit iced_winit iced-widget iced_widget iced-tiny-skia iced_tiny_skia

# Routing is shared with proc macros and must stay independent of iced and the UI runtime.
check_forbidden sundae-routing iced iced-core iced_core iced-runtime iced_runtime iced-widget iced_widget iced-futures iced_futures

# The kit depends on iced widget primitives but not on delivery targets or renderers.
check_forbidden sundae-kit iced iced-wgpu iced_wgpu iced-winit iced_winit iced-tiny-skia iced_tiny_skia sundae-target sundae-build sundae-vanilla-target sundae-web-target sundae-cli sundae-macros

# The target contract/toolbox may use core and build hooks, but not UI or target implementations.
check_forbidden sundae-target iced iced-widget iced_widget iced-wgpu iced_wgpu iced-winit iced_winit iced-tiny-skia iced_tiny_skia sundae sundae-kit sundae-macros sundae-vanilla-target sundae-web-target sundae-cli

# A target crate must not depend on the CLI, other targets, the facade, or macros.
check_forbidden sundae-vanilla-target sundae sundae-web-target sundae-cli sundae-macros
check_forbidden sundae-web-target sundae sundae-vanilla-target sundae-cli sundae-macros

# The CLI orchestrates targets and build tooling, not UI or application code.
check_forbidden sundae-cli sundae sundae-kit sundae-macros

# Proc macros only emit tokens; they must not pull in the runtime, targets, or the facade.
check_forbidden sundae-macros iced iced-core iced_core iced-runtime iced_runtime iced-widget iced_widget iced-futures iced_futures sundae-core sundae-kit sundae-target sundae-build sundae-vanilla-target sundae-web-target sundae-cli

# The facade must not depend on delivery targets or build tooling.
check_forbidden sundae sundae-target sundae-build sundae-vanilla-target sundae-web-target sundae-cli

# Build hooks are usable from build.rs and must stay independent of UI/runtime/targets.
check_forbidden sundae-build iced iced-core iced_core iced-runtime iced_runtime iced-widget iced_widget iced-futures iced_futures sundae sundae-core sundae-macros sundae-routing sundae-kit sundae-target sundae-vanilla-target sundae-web-target sundae-cli

if [[ "$fail" -ne 0 ]]; then
    exit 1
fi
echo "dependency direction ok"
