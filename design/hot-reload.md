# Hot reload (future design)

Status: design principle only. Hot reload is not implemented and is deliberately
not part of the CLI or the target contract.

## Position

- **Not the CLI's job.** The `sundae` CLI is a build/bundle tool. It has no dev
  server, no file watcher, no reload endpoint, no process manager, and no
  hot-reload logic. `sundae bundle` invokes a registered target and reports the
  output folder.
- **Not part of the target contract.** `sundae-target` exposes only
  `Target::bundle`. A target does not need to support development sessions or
  reload to be a target.
- **Target-independent.** If hot reload is added later it is a standalone
  concern — its own crate/module and design — that targets or application hosts
  can opt into. It must not depend on `sundae-vanilla-target`,
  `sundae-web-target`, or the CLI, and core/runtime must not depend on a target
  crate to use it.
- **Seams, not implementations.** A future design would define target-agnostic
  seams such as a reload signal/channel and a policy for what reloads (static
  file refresh, module swap, state preservation). Each target or host decides how to
  deliver reload (for example a dev server refresh channel or a native
  rebuild/restart loop) without the CLI participating.

## What is not hot reload

Optional target-local development conveniences — a static file server for a web
bundle, a rebuild-and-restart script, or page refresh helpers — are ordinary
application or target tooling. They are not hot reload, must not be wired into
the CLI, and must not become the mechanism the future hot-reload design depends
on.

## Open questions

- Reload signalling transport and subscription integration with the iced runtime.
- Static-file refresh vs. code/module reload vs. state preservation boundaries.
- Which reload actions can be expressed without target-specific knowledge in
  core.
