# UI kit

The kit is Sundae’s opinionated widget and styling layer over iced. It gives applications a stable
vocabulary of controls and design tokens while leaving layout, paint, text, and widget state to iced.
It is not a renderer abstraction and does not implement a parallel widget model.

## What the kit owns

- The common widget set used by pages: text, buttons, text inputs, images, columns, rows, stacks,
  containers, scrollables, and layout helpers.
- Typed styling props and theme tokens, so the same source styling applies on native and web.
- Asset-aware widgets: an image accepts a logical `Asset`; the target resolves it to embedded bytes
  or a served file.
- A consistent way to attach messages to interaction: press, change, submit, focus, and blur where
  the underlying iced widget provides them.

The kit does not own page state. A text input’s value is a prop supplied from the page model;
editing emits a message that updates that model. Widget-local state such as caret position, IME
composition, focus, hover, and scrolling stays in iced. This split follows the Elm model: durable
application data is owned by a reducer, while ephemeral interaction state that the platform manages
stays with the platform widget.

Kit widgets style themselves from copied theme tokens and own their content when given owned
strings (`String`, `format!`, or `&'static str`), so ordinary views return the owned `View<Message>`
alias with no lifetime annotations. `text_input` accepts owned or borrowed placeholder and value
strings (`Cow`) and copies them into the widget, so cloning a page’s draft string is enough to keep
the input element owned. Borrowed `Element<'a, Message>` values remain available when a view
deliberately borrows shared or route data for one render.

## Typed styling

Styling is expressed through Rust values and theme tokens rather than class strings:

```rust
button("Save")
    .padding(space::MD)
    .radius(radius::LG)
    .background(palette::PRIMARY)
    .text_color(palette::ON_PRIMARY)
    .on_press(Message::Save)
```

A token set is an application-level design decision. The kit supplies a default theme and the
mechanisms to define or override tokens, spacing scales, radii, typography roles, and component
styles. A page can use a token directly or use a component whose style already refers to tokens.

Benefits of typed styling:

- A misspelled token or unsupported style value is a compile error.
- Native and web use the same style computation because both use iced’s render stack.
- Styles can be inspected, tested, and varied by theme state without a separate scanner or build
  step.
- Applying an arbitrary string class from application markup is not part of the model.

Platform targets may add target-specific presentation where the iced widget supports it, but a
page’s style source does not branch just because it is running on web. A future need for raw
platform styling should be an explicit capability on a target-specific widget, not a stringly-typed
class that silently does nothing elsewhere.

### Theme model

Theme is an immutable value made of token groups: palette, spacing, radii, typography roles, and
component style defaults. The active theme lives in app shared state, is extracted read-only by
pages and layouts like any other shared projection, and is passed to kit widgets when they build
their style. There is no global current-theme mutable cell.

Light and dark are two token values (or two palettes selected by a token function); switching is an
ordinary update to the theme field in app shared state. Per-instance component overrides are style
values passed at widget construction. The exact token names and override API remain to be sketched
against real views.

## Widgets and capabilities

A widget can depend on capabilities the running target provides: text input and IME, image loading,
clipboard, file selection, or a scroll area. Capabilities are coarse, named traits for real platform
operations such as `Storage`, `Clipboard`, or `FileDialog`, supplied by the target or driver. A kit
widget that needs an optional capability is compiled for targets that implement the required trait,
and a missing capability produces a bound error naming the trait. It is not a control that renders
and does nothing. Micro-capabilities are not introduced until a widget or target needs to separate
one operation.

The kit is built on iced’s renderer traits and target drivers. There is no Sundae-defined `Render`
trait that every renderer must implement and no contract for emitting a second widget tree. Target
crates provide the iced runtime setup and any platform capability implementations; the kit and pages
remain target-independent source.

Native accessibility follows what iced and the chosen windowing stack provide. The kit should not
promise an accessibility tree or semantic platform controls until that capability exists in the
underlying stack. Keeping widget names coherent and messages typed leaves room to add a semantic
mapping later without changing page code.

## Incremental adoption

The kit covers the common widget set with typed styling and theme support, not every iced widget.
Applications can use raw iced elements directly and mix them with kit widgets in the same view; the
kit does not define a sealed element type that raw iced must be wrapped in. The facade re-exports the
core element and message types needed to do this, not the entire iced API. The boundary between kit
widgets and direct iced widgets is decided by real application use, and a direct iced widget remains
a valid choice when the kit does not add typed styling or an asset/capability benefit.

## Assets in widgets

Widgets accept logical assets from `asset!` declarations:

```rust
image(assets::LOGO).size(64)
```

The widget does not choose where the bytes come from. In a native build the target resolves the
asset to embedded data; in a web build it resolves to a URL or handle understood by the iced image
loader. Intrinsic image dimensions from the asset declaration let the kit reserve layout space before
decoding completes. See [Assets](assets.md).

## Composition

Pages and layouts compose widgets into elements. Reusable visual components can be plain functions
that accept typed props and return an element; they do not need their own route, message enum, or
framework state scope. A component that owns a small piece of interaction state can receive that
state from its page as props. State is lifted into a page, layout, or app domain only when it needs
to be shared or persist.

This keeps the framework’s state machinery aligned with real ownership rather than turning every
visual component into a stateful actor.

## Deferred

- A full catalog of application widgets beyond the common set; additions follow real application use.
- The concrete token names and component style override API.
- The exact list of optional capability traits beyond the coarse initial set.
- Native accessibility integrations that iced does not expose.
- A styling compatibility layer for utility-class strings.
- Platform-specific styling escape hatches beyond explicit capability-gated widgets.
