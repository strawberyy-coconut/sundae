use iced_widget::core::text::Renderer as TextRenderer;
use iced_widget::core::{Background, Border, Length, Shadow};
use iced_widget::scrollable::{AutoScroll, Direction, Rail, Scrollbar, Scroller, Style};

use crate::{Element, Theme};

/// Scroll direction for the kit scrollable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollDirection {
    /// Vertical scrolling only.
    Vertical,
    /// Horizontal scrolling only.
    Horizontal,
    /// Both axes.
    Both,
}

impl From<ScrollDirection> for Direction {
    fn from(direction: ScrollDirection) -> Self {
        match direction {
            ScrollDirection::Vertical => Direction::Vertical(Scrollbar::default()),
            ScrollDirection::Horizontal => Direction::Horizontal(Scrollbar::default()),
            ScrollDirection::Both => Direction::Both {
                vertical: Scrollbar::default(),
                horizontal: Scrollbar::default(),
            },
        }
    }
}

/// A themed scrollable builder over iced's scrollable widget.
pub struct Scrollable<'a, Message, R: TextRenderer + 'a = iced_widget::Renderer> {
    content: Element<'a, Message, R>,
    direction: ScrollDirection,
    width: Option<Length>,
    height: Option<Length>,
    style: Style,
}

/// Create a themed scrollable.
pub fn scrollable<'a, Message, R: TextRenderer + 'a>(
    theme: &Theme,
    content: impl Into<Element<'a, Message, R>>,
) -> Scrollable<'a, Message, R> {
    let rail = Rail {
        background: None,
        border: Border::default(),
        scroller: Scroller {
            background: Background::Color(theme.palette.border),
            border: Border::default(),
        },
    };
    let style = Style {
        container: iced_widget::container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: Some(Background::Color(theme.palette.background)),
        auto_scroll: AutoScroll {
            background: Background::Color(theme.palette.surface),
            border: Border {
                color: theme.palette.border,
                width: 1.0,
                radius: theme.radii.md.into(),
            },
            shadow: Shadow::default(),
            icon: theme.palette.muted_text,
        },
    };
    Scrollable {
        content: content.into(),
        direction: ScrollDirection::Vertical,
        width: None,
        height: None,
        style,
    }
}

impl<'a, Message, R: TextRenderer + 'a> Scrollable<'a, Message, R> {
    /// Set the scroll direction.
    pub fn direction(mut self, direction: ScrollDirection) -> Self {
        self.direction = direction;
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

    fn into_iced(self) -> iced_widget::Scrollable<'a, Message, iced_widget::Theme, R> {
        let style = self.style;
        let mut widget: iced_widget::Scrollable<'a, Message, iced_widget::Theme, R> =
            iced_widget::Scrollable::new(self.content)
                .direction(Direction::from(self.direction))
                .style(move |_, _| style);
        if let Some(width) = self.width {
            widget = widget.width(width);
        }
        if let Some(height) = self.height {
            widget = widget.height(height);
        }
        widget
    }
}

impl<'a, Message: 'a, R: TextRenderer + 'a> From<Scrollable<'a, Message, R>>
    for Element<'a, Message, R>
{
    fn from(scrollable: Scrollable<'a, Message, R>) -> Self {
        scrollable.into_iced().into()
    }
}
