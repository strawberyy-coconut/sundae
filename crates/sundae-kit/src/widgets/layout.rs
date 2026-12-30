use iced_widget::core::{Length, Padding, Renderer};

use crate::{Element, Space};

/// A styled vertical layout builder.
pub struct Column<'a, Message, R: Renderer + 'a = iced_widget::Renderer> {
    children: Vec<Element<'a, Message, R>>,
    spacing: iced_widget::core::Pixels,
    padding: Padding,
    width: Option<Length>,
    height: Option<Length>,
}

/// Create a column from elements.
pub fn column<'a, Message, R: Renderer + 'a>(
    children: impl IntoIterator<Item = impl Into<Element<'a, Message, R>>>,
) -> Column<'a, Message, R> {
    Column {
        children: children.into_iter().map(Into::into).collect(),
        spacing: iced_widget::core::Pixels(0.0),
        padding: Padding::new(0.0),
        width: None,
        height: None,
    }
}

impl<'a, Message, R: Renderer + 'a> Column<'a, Message, R> {
    /// Set spacing between children.
    pub fn spacing(mut self, space: Space) -> Self {
        self.spacing = space.as_pixels();
        self
    }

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

    fn into_iced(self) -> iced_widget::Column<'a, Message, iced_widget::Theme, R> {
        let mut widget = iced_widget::Column::with_children(self.children)
            .spacing(self.spacing)
            .padding(self.padding);
        if let Some(width) = self.width {
            widget = widget.width(width);
        }
        if let Some(height) = self.height {
            widget = widget.height(height);
        }
        widget
    }
}

impl<'a, Message: 'a, R: Renderer + 'a> From<Column<'a, Message, R>> for Element<'a, Message, R> {
    fn from(column: Column<'a, Message, R>) -> Self {
        column.into_iced().into()
    }
}

/// A styled horizontal layout builder.
pub struct Row<'a, Message, R: Renderer + 'a = iced_widget::Renderer> {
    children: Vec<Element<'a, Message, R>>,
    spacing: iced_widget::core::Pixels,
    padding: Padding,
    width: Option<Length>,
    height: Option<Length>,
}

/// Create a row from elements.
pub fn row<'a, Message, R: Renderer + 'a>(
    children: impl IntoIterator<Item = impl Into<Element<'a, Message, R>>>,
) -> Row<'a, Message, R> {
    Row {
        children: children.into_iter().map(Into::into).collect(),
        spacing: iced_widget::core::Pixels(0.0),
        padding: Padding::new(0.0),
        width: None,
        height: None,
    }
}

impl<'a, Message, R: Renderer + 'a> Row<'a, Message, R> {
    /// Set spacing between children.
    pub fn spacing(mut self, space: Space) -> Self {
        self.spacing = space.as_pixels();
        self
    }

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

    fn into_iced(self) -> iced_widget::Row<'a, Message, iced_widget::Theme, R> {
        let mut widget = iced_widget::Row::with_children(self.children)
            .spacing(self.spacing)
            .padding(self.padding);
        if let Some(width) = self.width {
            widget = widget.width(width);
        }
        if let Some(height) = self.height {
            widget = widget.height(height);
        }
        widget
    }
}

impl<'a, Message: 'a, R: Renderer + 'a> From<Row<'a, Message, R>> for Element<'a, Message, R> {
    fn from(row: Row<'a, Message, R>) -> Self {
        row.into_iced().into()
    }
}

/// A layered stack builder.
pub struct Stack<'a, Message, R: Renderer + 'a = iced_widget::Renderer> {
    children: Vec<Element<'a, Message, R>>,
    width: Option<Length>,
    height: Option<Length>,
    clip: bool,
}

/// Create a stack of overlapping elements.
pub fn stack<'a, Message, R: Renderer + 'a>(
    children: impl IntoIterator<Item = impl Into<Element<'a, Message, R>>>,
) -> Stack<'a, Message, R> {
    Stack {
        children: children.into_iter().map(Into::into).collect(),
        width: None,
        height: None,
        clip: false,
    }
}

impl<'a, Message, R: Renderer + 'a> Stack<'a, Message, R> {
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

    /// Whether overflowing children are clipped.
    pub fn clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    fn into_iced(self) -> iced_widget::Stack<'a, Message, iced_widget::Theme, R> {
        let mut widget = iced_widget::Stack::with_children(self.children).clip(self.clip);
        if let Some(width) = self.width {
            widget = widget.width(width);
        }
        if let Some(height) = self.height {
            widget = widget.height(height);
        }
        widget
    }
}

impl<'a, Message: 'a, R: Renderer + 'a> From<Stack<'a, Message, R>> for Element<'a, Message, R> {
    fn from(stack: Stack<'a, Message, R>) -> Self {
        stack.into_iced().into()
    }
}
