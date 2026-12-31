# Project policy

These are release and contribution policies, not runtime architecture. They keep the support
surface honest while iced and Sundae are both pre-1.0.

## iced compatibility

Each Sundae release pins one exact iced version and states the tested version in its release notes.
A version range is not claimed until CI exercises every version in that range. Renderer, runtime,
and widget traits change between iced releases, so upgrading iced is an explicit Sundae release
change with the affected integration tested.

The current design drivers iced 0.14. The pin belongs in the workspace dependency and in the
published compatibility statement.

## Library and metaframework versions

The `sundae` library can release independently of the downstream metaframework crates. Each
metaframework release pins a compatible `sundae` version and the same iced pin, and the library
never depends on a metaframework crate (D69).

## Rust support

Sundae’s MSRV follows the MSRV of its pinned iced release. CI tests the MSRV and current stable.
A higher MSRV is raised only with a Sundae release note explaining the iced or dependency change
that requires it.

Supported compilation drivers for the first version:

- native hosts on Linux, macOS, and Windows as supported by the pinned iced stack;
- `wasm32-unknown-unknown` for the web driver.

Mobile, embedded, and other drivers can be built on the downstream driver contract but are not part
of the supported matrix until a driver implements and tests them.

## License and contributions

Sundae is dual-licensed under MIT OR Apache-2.0. Contributions are accepted under the same dual
license with a Developer Certificate of Origin sign-off; no separate copyright assignment or CLA
is required. Generated projects include the same license choice unless the application author
chooses otherwise.
