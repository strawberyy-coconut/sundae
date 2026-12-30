use iced_widget::button::{Status, Style};
use iced_widget::core::{Background, Border, Color, Length, Padding, Renderer};

use crate::{Element, Radius, Space, Theme};

/// A styled button builder over iced's button widget.
pub struct Button<'a, Message, R: Renderer + 'a = iced_widget::Renderer> {
    content: Element<'a, Message, R>,
    on_press: Option<Message>,
    width: Option<Length>,
    height: Option<Length>,
    padding: Padding,
    radius: Border,
    background: Color,
    hover_background: Color,
    pressed_background: Color,
    disabled_background: Color,
    text_color: Color,
    disabled_text_color: Color,
}

/// Create a primary button using theme tokens.
pub fn button<'a, Message, R: Renderer + 'a>(
    theme: &Theme,
    content: impl Into<Element<'a, Message, R>>,
) -> Button<'a, Message, R> {
    Button {
        content: content.into(),
        on_press: None,
        width: None,
        height: None,
        padding: theme.components.button_padding.as_padding(),
        radius: Border {
            radius: theme.components.button_radius.into(),
            ..Border::default()
        },
        background: theme.palette.primary,
        hover_background: theme.palette.primary_strong,
        pressed_background: theme.palette.primary_strong,
        disabled_background: theme.palette.disabled,
        text_color: theme.palette.on_primary,
        disabled_text_color: theme.palette.on_disabled,
    }
}

impl<'a, Message, R: Renderer + 'a> Button<'a, Message, R> {
    /// Set the message emitted when the button is pressed.
    pub fn on_press(mut self, message: Message) -> Self {
        self.on_press = Some(message);
        self
    }

    /// Set the press message optionally, producing a disabled button for `None`.
    pub fn on_press_maybe(mut self, message: Option<Message>) -> Self {
        self.on_press = message;
        self
    }

    /// Set the button padding.
    pub fn padding(mut self, space: Space) -> Self {
        self.padding = space.as_padding();
        self
    }

    /// Set the button corner radius.
    pub fn radius(mut self, radius: Radius) -> Self {
        self.radius = Border {
            radius: radius.into(),
            ..self.radius
        };
        self
    }

    /// Set the active background color.
    pub fn background(mut self, color: Color) -> Self {
        self.background = color;
        self
    }

    /// Set the hovered background color.
    pub fn hover_background(mut self, color: Color) -> Self {
        self.hover_background = color;
        self
    }

    /// Set the pressed background color.
    pub fn pressed_background(mut self, color: Color) -> Self {
        self.pressed_background = color;
        self
    }

    /// Set the disabled background color.
    pub fn disabled_background(mut self, color: Color) -> Self {
        self.disabled_background = color;
        self
    }

    /// Set the active text color.
    pub fn text_color(mut self, color: Color) -> Self {
        self.text_color = color;
        self
    }

    /// Set the width.
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = Some(width.into());
        self
    }

    /// Set the height.
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = Some(height.into());
        self
    }

    /// Restyle the button as a primary action using `theme`.
    pub fn primary(mut self, theme: &Theme) -> Self {
        self.background = theme.palette.primary;
        self.hover_background = theme.palette.primary_strong;
        self.pressed_background = theme.palette.primary_strong;
        self.text_color = theme.palette.on_primary;
        self
    }

    /// Restyle the button as a secondary action using `theme`.
    pub fn secondary(mut self, theme: &Theme) -> Self {
        self.background = theme.palette.secondary;
        self.hover_background = theme.palette.secondary_strong;
        self.pressed_background = theme.palette.secondary_strong;
        self.text_color = theme.palette.on_secondary;
        self
    }

    /// Restyle the button as a destructive action using `theme`.
    pub fn danger(mut self, theme: &Theme) -> Self {
        self.background = theme.palette.danger;
        self.hover_background = theme.palette.danger_strong;
        self.pressed_background = theme.palette.danger_strong;
        self.text_color = theme.palette.on_danger;
        self
    }

    fn into_iced(self) -> iced_widget::Button<'a, Message, iced_widget::Theme, R>
    where
        Message: Clone + 'a,
        R: Renderer + 'a,
    {
        let active = Style {
            background: Some(Background::Color(self.background)),
            text_color: self.text_color,
            border: self.radius,
            ..Style::default()
        };
        let hovered = Style {
            background: Some(Background::Color(self.hover_background)),
            ..active
        };
        let pressed = Style {
            background: Some(Background::Color(self.pressed_background)),
            ..active
        };
        let disabled = Style {
            background: Some(Background::Color(self.disabled_background)),
            text_color: self.disabled_text_color,
            ..active
        };

        let mut widget: iced_widget::Button<'a, Message, iced_widget::Theme, R> =
            iced_widget::Button::new(self.content);
        widget = widget
            .padding(self.padding)
            .on_press_maybe(self.on_press)
            .style(move |_, status| match status {
                Status::Active => active,
                Status::Hovered => hovered,
                Status::Pressed => pressed,
                Status::Disabled => disabled,
            });
        if let Some(width) = self.width {
            widget = widget.width(width);
        }
        if let Some(height) = self.height {
            widget = widget.height(height);
        }
        widget
    }
}

impl<'a, Message, R> From<Button<'a, Message, R>> for Element<'a, Message, R>
where
    Message: Clone + 'a,
    R: Renderer + 'a,
{
    fn from(button: Button<'a, Message, R>) -> Self {
        button.into_iced().into()
    }
}
