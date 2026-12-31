# Hot reload (future design)

Status: design principle only. Hot reload is not implemented and is deliberately
not part of the drivers. Sundae ships no bundler or CLI (D80).

## Position

- **Not the drivers' job.** Drivers only provide platform hosting and history
  (and later persistent state storage). They have no dev server, file watcher,
  reload endpoint, process manager, or hot-reload logic.
- **Driver-independent.** If hot reload is added later it is a standalone
  concern — its own crate/module and design — that drivers or application hosts
  can opt into. It must not depend on `sundae-vanilla-driver` or
  `sundae-web-driver`, and core/runtime must not depend on a driver crate to use
  it.
- **Seams, not implementations.** A future design would define driver-agnostic
  seams such as a reload signal/channel and a policy for what reloads (static
  file refresh, module swap, state preservation). Each driver or host decides how to
  deliver reload (for example a dev server refresh channel or a native
  rebuild/restart loop) without any driver configuration participating.

## What is not hot reload

Optional driver-local development conveniences — a static file server for a web
output, a rebuild-and-restart script, or page refresh helpers — are ordinary
application or external tooling. They are not hot reload and must not become the
mechanism the future hot-reload design depends on.

## Open questions

- Reload signalling transport and subscription integration with the iced runtime.
- Static-file refresh vs. code/module reload vs. state preservation boundaries.
- Which reload actions can be expressed without driver-specific knowledge in
  core.
