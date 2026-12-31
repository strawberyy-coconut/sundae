# Hooks

> **Note (current implementation):** parts of this document are superseded by decisions D63–D68 in [Decisions](../decisions.md). The CLI is a target-agnostic bundle tool, `sundae-target` exposes only `Target::bundle`, targets produce a bundle folder with `assets/`, hooks are `build.rs`, assets are cwd/URL descriptors, and hot reload is a future target-independent design ([Hot reload](../hot-reload.md)).


Hooks are the generic build-time extension point in `sundae.toml`. They run commands that generate or
transform files a target consumes: icons, asset metadata, copied fixtures, or generated Rust. They
are target-scoped and ordered; they are not a second plugin system with privileged access to the
application.

## Configuration

```toml
# sundae.toml
[app]
routes = "src/routes.rs"
assets = "assets"

[[hooks]]
name = "icons"
targets = ["vanilla", "web"]
watch = ["icons/*.svg"]
outputs = ["assets/generated/icons"]

build = ["cargo", "run", "--manifest-path", "tools/icons/Cargo.toml", "--", "icons", "assets/generated/icons"]
dev = ["cargo", "watch", "-w", "icons", "--", "sh", "-c", "cargo run --manifest-path tools/icons/Cargo.toml -- icons assets/generated/icons"]
```

A hook declares:

- `name` for diagnostics and output prefixes;
- optional `targets`, defaulting to every target;
- `watch` patterns that make up its input set;
- `outputs` paths the bundler may consume and the dev server may observe;
- `build`, an argv command run once before a build;
- optional `dev`, a long-running watcher; if omitted, the CLI reruns `build` when watched inputs
  change.

Commands are argument arrays, not shell strings, so quoting works consistently across platforms. A
hook that genuinely needs shell syntax may set `shell = true`; that is an explicit escape hatch.

## Ownership

The CLI owns hook execution for `sundae build` and `sundae dev`. A plain `cargo run` on native does
not need web preparation and continues to work. A web build outside the CLI can use the same runner
from `build.rs` through `sundae-build`; it reads the same manifest and emits the necessary
`cargo:rerun-if-changed` lines.

`sundae-build` exposes a pre-compile preparation entry point (called `prepare_pre_compile()` in this
design) for `build.rs`. It runs the hooks and asset-manifest step for the active target and profile,
writes a stamp so the CLI does not repeat the same work, and guarantees that every macro-visible
hook output exists before it returns. Cargo runs the build script before macro expansion, so a file
that a proc macro will read is present. Hooks that generate files before a proc macro reads them
must run through this build-script stage; hooks that only prepare final target artifacts run
through the CLI before assembly using the same library.

A hook belongs to the application crate that declares it. Hooks from library dependencies are not
executed on behalf of the final application. This avoids an installed dependency running arbitrary
commands or silently changing the app’s build graph.

## Ordering

The build pipeline is:

```text
load and validate config
  → run hooks for the selected target
  → collect produced assets into the asset manifest
  → compile Rust (embedding asset metadata where the target requires it)
  → assemble target output
```

Within the hook stage, ordering is a DAG built from declared `outputs` and `watch` inputs: if one
hook watches a path another hook declares as an output, it runs after that producer. Topological
order is the execution order, with declaration order as the tie-breaker. A cycle is reported with
the hook chain that forms it, and two hooks declaring the same output path are rejected before
execution. Paths are normalized before comparison.

Outputs do not become inputs to Rust code merely by existing; they enter through `asset!`
declarations or generated modules produced before expansion. Hooks run before assets are hashed
because they may generate assets, and before Cargo when macros may read their outputs. Final copying
into the distribution directory happens after compilation.

## Development behavior

Development favors one source of truth and no orphaned watchers.

- For a one-shot `build` command, the CLI watches the hook’s inputs and reruns the command after a
  debounce. This is the default for tools such as generators that exit after producing output.
- A hook may instead supply `dev` as a long-running process. It owns watching its inputs and
  regenerating its outputs. The CLI owns the process lifecycle: start, crash restart with backoff,
  output observation, and teardown. It watches declared `outputs` for change and does not duplicate
  the hook’s input watcher.
- A long-running hook is ready when the process is alive and its declared outputs have appeared or
  changed since start. A timeout produces a diagnostic naming the hook and the outputs that never
  appeared. No stdout protocol is required in the first version; an explicit readiness protocol is
  deferred.
- A rerun happens only when a watched input actually changed. Duplicate and self-triggered events
  from an output path are ignored.
- Output is prefixed with the hook name and captured for failure messages.
- Child processes are terminated with their process group on exit or restart, so a failed build does
  not leave a watcher holding files or ports. Unix uses a process group; Windows uses a Job Object;
  both are covered by platform integration tests because file locking and process-tree termination
  differ by operating system.

If a hook fails, its name, command, working directory, exit status, and the last stderr lines are
reported. The target stops before touching the final distribution directory. A partial output from a
failed hook is not treated as current on the next run.

## Environment and paths

A hook runs with the application directory as its working directory. It receives a documented small
set of environment variables — target name, profile, output directory, and package manifest path —
so tools can locate the app without re-parsing configuration. Secrets are not injected implicitly;
the process inherits the user’s environment. Environment expansion in argv is not performed unless
`shell = true`.

Outputs are declared relative to the application directory. Absolute paths and paths escaping the
application root are rejected. The CLI creates declared output parent directories before a hook
runs and verifies after a successful run that declared outputs actually exist.

## `sundae-build`

`sundae-build` is the library shared by the CLI, `build.rs` integration, and tests. It owns:

- parsing and validating the hook section of `sundae.toml`;
- resolving which hooks apply to a target and profile;
- building the input/output DAG and computing changed input sets;
- running commands with captured output and process cleanup;
- writing stamps, dependency metadata, and a manifest of generated outputs for the rest of the build
  pipeline.

The CLI and `build.rs` call the same code. A project’s build script is therefore not a separate
implementation of hook semantics, only an invocation point.

`sundae-build` never parses or merges user Rust code. Hooks that generate Rust write ordinary files
into a directory the application includes explicitly, such as a generated module or `include!`
target. Sundae’s build tooling writes only manifests, stamps, and dependency metadata with documented
formats. This keeps the boundary between arbitrary hook codegen and framework-generated code visible.

## Deferred

- Hooks declared by libraries or dependencies.
- Built-in hook recipes. The generic mechanism should prove useful before named recipes become
  stable API.
- Sandboxing hooks. A hook is arbitrary code the application author chose to run; the design
  focuses on clear ownership, visible configuration, and process cleanup.
- Remote or content-addressed hook caches.
- An explicit readiness or structured-log protocol for long-running hooks.
