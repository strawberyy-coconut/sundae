use std::borrow::Cow;
use std::marker::PhantomData;

use iced_widget::core::text::Renderer as TextRenderer;
use iced_widget::core::{Background, Border, Color, Length, Padding, Pixels};
use iced_widget::text_input::{Status, Style};

use crate::{Element, FontSize, Radius, Space, Theme};

/// A styled text input builder over iced's text input widget.
pub struct TextInput<'a, Message, R: TextRenderer + 'a = iced_widget::Renderer> {
    placeholder: Cow<'a, str>,
    value: Cow<'a, str>,
    on_input: Option<Box<dyn Fn(String) -> Message + 'a>>,
    on_submit: Option<Message>,
    secure: bool,
    width: Option<Length>,
    padding: Padding,
    size: Option<Pixels>,
    radius: Border,
    background: Color,
    hovered_background: Color,
    focused_background: Color,
    disabled_background: Color,
    border_color: Color,
    focused_border_color: Color,
    disabled_border_color: Color,
    text_color: Color,
    placeholder_color: Color,
    selection_color: Color,
    disabled_text_color: Color,
    marker: PhantomData<fn() -> R>,
}

/// Create a text input using theme tokens.
pub fn text_input<'a, Message, R: TextRenderer + 'a>(
    theme: &Theme,
    placeholder: impl Into<Cow<'a, str>>,
    value: impl Into<Cow<'a, str>>,
) -> TextInput<'a, Message, R> {
    TextInput {
        placeholder: placeholder.into(),
        value: value.into(),
        on_input: None,
        on_submit: None,
        secure: false,
        width: None,
        padding: theme.components.input_padding.as_padding(),
        size: None,
        radius: Border {
            radius: theme.components.input_radius.into(),
            ..Border::default()
        },
        background: theme.palette.surface,
        hovered_background: theme.palette.surface,
        focused_background: theme.palette.surface,
        disabled_background: theme.palette.disabled,
        border_color: theme.palette.border,
        focused_border_color: theme.palette.primary,
        disabled_border_color: theme.palette.disabled,
        text_color: theme.palette.text,
        placeholder_color: theme.palette.muted_text,
        selection_color: theme.palette.primary,
        disabled_text_color: theme.palette.on_disabled,
        marker: PhantomData,
    }
}

impl<'a, Message, R: TextRenderer + 'a> TextInput<'a, Message, R> {
    /// Set the input change handler.
    pub fn on_input(mut self, handler: impl Fn(String) -> Message + 'a) -> Self {
        self.on_input = Some(Box::new(handler));
        self
    }

    /// Set the submit message emitted on Enter.
    pub fn on_submit(mut self, message: Message) -> Self {
        self.on_submit = Some(message);
        self
    }

    /// Hide the input value visually.
    pub fn secure(mut self, secure: bool) -> Self {
        self.secure = secure;
        self
    }

    /// Set the width.
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// Set uniform padding.
    pub fn padding(mut self, space: Space) -> Self {
        self.padding = space.as_padding();
        self
    }

    /// Set the text size.
    pub fn size(mut self, size: FontSize) -> Self {
        self.size = Some(size.as_pixels());
        self
    }

    /// Set the corner radius.
    pub fn radius(mut self, radius: Radius) -> Self {
        self.radius = Border {
            radius: radius.into(),
            ..self.radius
        };
        self
    }

    /// Set the background color.
    pub fn background(mut self, color: Color) -> Self {
        self.background = color;
        self.hovered_background = color;
        self.focused_background = color;
        self
    }

    /// Set the border color when unfocused.
    pub fn border_color(mut self, color: Color) -> Self {
        self.border_color = color;
        self
    }

    /// Set the border color when focused.
    pub fn focused_border_color(mut self, color: Color) -> Self {
        self.focused_border_color = color;
        self
    }

    /// Set the value text color.
    pub fn text_color(mut self, color: Color) -> Self {
        self.text_color = color;
        self
    }

    /// Set the placeholder text color.
    pub fn placeholder_color(mut self, color: Color) -> Self {
        self.placeholder_color = color;
        self
    }

    /// Set the selection highlight color.
    pub fn selection_color(mut self, color: Color) -> Self {
        self.selection_color = color;
        self
    }

    fn into_iced(self) -> iced_widget::TextInput<'a, Message, iced_widget::Theme, R>
    where
        Message: Clone + 'a,
        R: TextRenderer + 'a,
    {
        let base_border = Border {
            color: self.border_color,
            width: 1.0,
            radius: self.radius.radius,
        };
        let active = Style {
            background: Background::Color(self.background),
            border: base_border,
            icon: self.placeholder_color,
            placeholder: self.placeholder_color,
            value: self.text_color,
            selection: self.selection_color,
        };
        let hovered = Style {
            background: Background::Color(self.hovered_background),
            ..active
        };
        let focused = Style {
            background: Background::Color(self.focused_background),
            border: Border {
                color: self.focused_border_color,
                ..base_border
            },
            ..active
        };
        let disabled = Style {
            background: Background::Color(self.disabled_background),
            border: Border {
                color: self.disabled_border_color,
                ..base_border
            },
            icon: self.disabled_text_color,
            placeholder: self.disabled_text_color,
            value: self.disabled_text_color,
            ..active
        };

        let mut widget: iced_widget::TextInput<'a, Message, iced_widget::Theme, R> =
            iced_widget::TextInput::new(self.placeholder.as_ref(), self.value.as_ref());
        widget = widget
            .padding(self.padding)
            .secure(self.secure)
            .style(move |_, status| match status {
                Status::Active => active,
                Status::Hovered => hovered,
                Status::Focused { .. } => focused,
                Status::Disabled => disabled,
            });
        if let Some(handler) = self.on_input {
            widget = widget.on_input(handler);
        }
        if let Some(message) = self.on_submit {
            widget = widget.on_submit(message);
        }
        if let Some(width) = self.width {
            widget = widget.width(width);
        }
        if let Some(size) = self.size {
            widget = widget.size(size);
        }
        widget
    }
}

impl<'a, Message, R> From<TextInput<'a, Message, R>> for Element<'a, Message, R>
where
    Message: Clone + 'a,
    R: TextRenderer + 'a,
{
    fn from(input: TextInput<'a, Message, R>) -> Self {
        input.into_iced().into()
    }
}
