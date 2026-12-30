use iced_widget::core::image::{Handle, Renderer as ImageRenderer};
use iced_widget::core::{ContentFit, Length};

use crate::{Element, Radius};
use sundae_core::Asset;

/// An asset-aware image widget.
///
/// The widget receives a logical [`Asset`] and resolves its compiled bytes to
/// an iced image handle. Pages never branch on whether the target embeds or
/// serves the asset.
pub struct Image {
    inner: iced_widget::image::Image<Handle>,
}

/// Create an image from a logical asset.
pub fn image(asset: Asset) -> Image {
    Image {
        inner: iced_widget::image::Image::new(Handle::from_bytes(asset.bytes())),
    }
}

impl Image {
    /// Set the width.
    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.inner = self.inner.width(width);
        self
    }

    /// Set the height.
    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.inner = self.inner.height(height);
        self
    }

    /// Set both width and height to a fixed logical pixel size.
    pub fn size(mut self, pixels: u16) -> Self {
        let length = Length::Fixed(f32::from(pixels));
        self.inner = self.inner.width(length).height(length);
        self
    }

    /// Set the corner radius.
    pub fn radius(mut self, radius: Radius) -> Self {
        self.inner = self.inner.border_radius(radius.as_border_radius());
        self
    }

    /// Set how the image fits its bounds.
    pub fn content_fit(mut self, fit: ContentFit) -> Self {
        self.inner = self.inner.content_fit(fit);
        self
    }

    /// Set image opacity in the `0.0..=1.0` range.
    pub fn opacity(mut self, opacity: f32) -> Self {
        self.inner = self.inner.opacity(opacity);
        self
    }
}

impl<'a, Message: 'a, R> From<Image> for Element<'a, Message, R>
where
    R: ImageRenderer<Handle = Handle> + 'a,
{
    fn from(image: Image) -> Self {
        image.inner.into()
    }
}
