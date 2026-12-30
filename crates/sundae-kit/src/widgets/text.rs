use iced_widget::core::text::Renderer as TextRenderer;
use iced_widget::text::IntoFragment;

use crate::Theme;

/// Kit text widget over iced's text widget.
pub type Text<'a, R = iced_widget::Renderer> = iced_widget::Text<'a, iced_widget::Theme, R>;

/// Body text using theme body size and text color.
pub fn text<'a, R: TextRenderer>(theme: &Theme, content: impl IntoFragment<'a>) -> Text<'a, R> {
    iced_widget::text::<iced_widget::Theme, R>(content)
        .size(theme.typography.body.as_pixels())
        .color(theme.palette.text)
}

/// Title text using the title role.
pub fn title<'a, R: TextRenderer>(theme: &Theme, content: impl IntoFragment<'a>) -> Text<'a, R> {
    iced_widget::text::<iced_widget::Theme, R>(content)
        .size(theme.typography.title.as_pixels())
        .color(theme.palette.text)
}

/// Heading text using the heading role.
pub fn heading<'a, R: TextRenderer>(theme: &Theme, content: impl IntoFragment<'a>) -> Text<'a, R> {
    iced_widget::text::<iced_widget::Theme, R>(content)
        .size(theme.typography.heading.as_pixels())
        .color(theme.palette.text)
}

/// Label text using the label role.
pub fn label<'a, R: TextRenderer>(theme: &Theme, content: impl IntoFragment<'a>) -> Text<'a, R> {
    iced_widget::text::<iced_widget::Theme, R>(content)
        .size(theme.typography.label.as_pixels())
        .color(theme.palette.text)
}

/// Caption/helper text using the caption role and muted color.
pub fn caption<'a, R: TextRenderer>(theme: &Theme, content: impl IntoFragment<'a>) -> Text<'a, R> {
    iced_widget::text::<iced_widget::Theme, R>(content)
        .size(theme.typography.caption.as_pixels())
        .color(theme.palette.muted_text)
}
