use iced_widget::container::Style;
use iced_widget::core::{Background, Border, Color, Length, Padding, Renderer, alignment};

use crate::{Element, Radius, Space, Theme};

/// A styled container builder over iced's container widget.
pub struct Container<'a, Message, R: Renderer + 'a = iced_widget::Renderer> {
    content: Element<'a, Message, R>,
    padding: Padding,
    width: Option<Length>,
    height: Option<Length>,
    radius: Border,
    background: Option<Color>,
    text_color: Option<Color>,
    border_color: Color,
    border_width: f32,
    align_x: Option<alignment::Horizontal>,
    align_y: Option<alignment::Vertical>,
}

/// Create a container with default theme tokens.
pub fn container<'a, Message, R: Renderer + 'a>(
    theme: &Theme,
    content: impl Into<Element<'a, Message, R>>,
) -> Container<'a, Message, R> {
    Container {
        content: content.into(),
        padding: theme.spacing.none.as_padding(),
        width: None,
        height: None,
        radius: Border {
            radius: theme.radii.md.into(),
            ..Border::default()
        },
        background: None,
        text_color: None,
        border_color: theme.palette.border,
        border_width: 0.0,
        align_x: None,
        align_y: None,
    }
}

/// Create a card container with surface background, border, radius, and padding.
pub fn card<'a, Message, R: Renderer + 'a>(
    theme: &Theme,
    content: impl Into<Element<'a, Message, R>>,
) -> Container<'a, Message, R> {
    container(theme, content)
        .padding(theme.components.card_padding)
        .radius(theme.components.card_radius)
        .background(theme.palette.surface)
        .border_color(theme.palette.border)
        .border_width(1.0)
}

impl<'a, Message, R: Renderer + 'a> Container<'a, Message, R> {
    /// Set uniform padding.
    pub fn padding(mut self, space: Space) -> Self {
        self.padding = space.as_padding();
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
        self.background = Some(color);
        self
    }

    /// Set the text color for descendants.
    pub fn text_color(mut self, color: Color) -> Self {
        self.text_color = Some(color);
        self
    }

    /// Set the border color.
    pub fn border_color(mut self, color: Color) -> Self {
        self.border_color = color;
        self
    }

    /// Set the border width in logical pixels.
    pub fn border_width(mut self, width: f32) -> Self {
        self.border_width = width;
        self
    }

    /// Set horizontal content alignment.
    pub fn align_x(mut self, alignment: alignment::Horizontal) -> Self {
        self.align_x = Some(alignment);
        self
    }

    /// Set vertical content alignment.
    pub fn align_y(mut self, alignment: alignment::Vertical) -> Self {
        self.align_y = Some(alignment);
        self
    }

    fn into_iced(self) -> iced_widget::Container<'a, Message, iced_widget::Theme, R> {
        let style = Style {
            text_color: self.text_color,
            background: self.background.map(Background::Color),
            border: Border {
                color: self.border_color,
                width: self.border_width,
                radius: self.radius.radius,
            },
            ..Style::default()
        };
        let mut widget: iced_widget::Container<'a, Message, iced_widget::Theme, R> =
            iced_widget::Container::new(self.content)
                .padding(self.padding)
                .style(move |_| style);
        if let Some(width) = self.width {
            widget = widget.width(width);
        }
        if let Some(height) = self.height {
            widget = widget.height(height);
        }
        if let Some(align_x) = self.align_x {
            widget = widget.align_x(align_x);
        }
        if let Some(align_y) = self.align_y {
            widget = widget.align_y(align_y);
        }
        widget
    }
}

impl<'a, Message: 'a, R: Renderer + 'a> From<Container<'a, Message, R>>
    for Element<'a, Message, R>
{
    fn from(container: Container<'a, Message, R>) -> Self {
        container.into_iced().into()
    }
}
