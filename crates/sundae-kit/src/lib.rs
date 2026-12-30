//! Typed styling, theme tokens, and base widgets for Sundae.
//!
//! The kit is a thin opinionated layer over iced's widgets. It does not define
//! a second widget or paint model: widgets are iced elements styled from an
//! immutable [`Theme`] value passed read-only by the application. The active
//! theme lives in application state; there is no global mutable theme cell.

#![forbid(unsafe_code)]

mod theme;
mod widgets;

pub use iced_widget::core::{
    Alignment, Background, Border, Color, ContentFit, Length, Padding, Pixels, Shadow, alignment,
    border,
};
pub use theme::{
    Components, FontSize, Palette, Radii, Radius, Space, Spacing, Theme, Typography, radius, space,
};
pub use widgets::{
    Button, Column, Container, Image, Row, ScrollDirection, Scrollable, Stack, Text, TextInput,
    button, caption, card, column, container, heading, image, label, row, scrollable, stack, text,
    text_input, title,
};

/// The iced theme type used by kit elements.
pub type IcedTheme = iced_widget::Theme;

/// The kit element type: an ordinary iced element with the iced theme type.
pub type Element<'a, Message, Renderer = iced_widget::Renderer> =
    iced_widget::core::Element<'a, Message, iced_widget::Theme, Renderer>;

/// An owned kit element with no borrow lifetime.
///
/// Views return this by default so they do not need lifetime parameters.
/// Borrowed [`Element`] values remain available when a view deliberately
/// borrows state or shared data for one render.
pub type View<Message, Renderer = iced_widget::Renderer> =
    Element<'static, Message, Renderer>;

/// Common kit imports for page and layout modules.
pub mod prelude {
    pub use crate::{
        Alignment, Background, Border, Color, Components, Element, FontSize, Length, Padding,
        Palette, Pixels, Radii, Radius, Shadow, Space, Spacing, Theme, Typography, View, alignment,
        border, button, caption, card, column, container, heading, label, radius, row, scrollable,
        space, stack, text, text_input, title,
    };
}
