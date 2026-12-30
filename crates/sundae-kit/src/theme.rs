use iced_core::{Color, Padding, Pixels, border};

/// A spacing token measured in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Space(pub u16);

impl Space {
    /// Create a spacing token.
    pub const fn new(px: u16) -> Self {
        Self(px)
    }

    /// The raw pixel count.
    pub const fn px(self) -> u16 {
        self.0
    }

    /// Convert to iced [`Pixels`].
    pub const fn as_pixels(self) -> Pixels {
        Pixels(self.0 as f32)
    }

    /// Convert to uniform iced [`Padding`].
    pub const fn as_padding(self) -> Padding {
        Padding::new(self.0 as f32)
    }
}

impl From<Space> for Pixels {
    fn from(space: Space) -> Self {
        space.as_pixels()
    }
}

impl From<Space> for Padding {
    fn from(space: Space) -> Self {
        space.as_padding()
    }
}

/// A corner radius token measured in logical pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Radius(pub u16);

impl Radius {
    /// Create a radius token.
    pub const fn new(px: u16) -> Self {
        Self(px)
    }

    /// The raw pixel count.
    pub const fn px(self) -> u16 {
        self.0
    }

    /// Convert to an iced border radius.
    pub const fn as_border_radius(self) -> border::Radius {
        border::Radius {
            top_left: self.0 as f32,
            top_right: self.0 as f32,
            bottom_right: self.0 as f32,
            bottom_left: self.0 as f32,
        }
    }
}

impl From<Radius> for border::Radius {
    fn from(radius: Radius) -> Self {
        radius.as_border_radius()
    }
}

/// A font size token measured in logical pixels.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FontSize(pub u16);

impl FontSize {
    /// Create a font size token.
    pub const fn new(px: u16) -> Self {
        Self(px)
    }

    /// The raw pixel size.
    pub const fn px(self) -> u16 {
        self.0
    }

    /// Convert to iced [`Pixels`].
    pub const fn as_pixels(self) -> Pixels {
        Pixels(self.0 as f32)
    }
}

impl From<FontSize> for Pixels {
    fn from(size: FontSize) -> Self {
        size.as_pixels()
    }
}

/// Default spacing scale constants.
pub mod space {
    use super::Space;

    /// No spacing.
    pub const NONE: Space = Space::new(0);
    /// Extra small spacing.
    pub const XS: Space = Space::new(4);
    /// Small spacing.
    pub const SM: Space = Space::new(8);
    /// Medium spacing.
    pub const MD: Space = Space::new(12);
    /// Large spacing.
    pub const LG: Space = Space::new(16);
    /// Extra large spacing.
    pub const XL: Space = Space::new(24);
    /// Extra extra large spacing.
    pub const XXL: Space = Space::new(32);
}

/// Default corner radius constants.
pub mod radius {
    use super::Radius;

    /// No rounding.
    pub const NONE: Radius = Radius::new(0);
    /// Small radius.
    pub const SM: Radius = Radius::new(4);
    /// Medium radius.
    pub const MD: Radius = Radius::new(8);
    /// Large radius.
    pub const LG: Radius = Radius::new(12);
    /// Extra large radius.
    pub const XL: Radius = Radius::new(16);
    /// Fully rounded/pill radius.
    pub const FULL: Radius = Radius::new(9999);
}

/// Semantic colors for a theme.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    /// Primary action background.
    pub primary: Color,
    /// Primary action hover/pressed background.
    pub primary_strong: Color,
    /// Content placed on the primary color.
    pub on_primary: Color,
    /// Secondary action background.
    pub secondary: Color,
    /// Secondary action hover/pressed background.
    pub secondary_strong: Color,
    /// Content placed on the secondary color.
    pub on_secondary: Color,
    /// Destructive action background.
    pub danger: Color,
    /// Destructive action hover/pressed background.
    pub danger_strong: Color,
    /// Content placed on the danger color.
    pub on_danger: Color,
    /// Application background.
    pub background: Color,
    /// Elevated surface background.
    pub surface: Color,
    /// Primary text color.
    pub text: Color,
    /// Secondary or helper text color.
    pub muted_text: Color,
    /// Border and divider color.
    pub border: Color,
    /// Disabled control background.
    pub disabled: Color,
    /// Disabled control content.
    pub on_disabled: Color,
}

impl Palette {
    /// The default light palette.
    pub const fn light() -> Self {
        Self {
            primary: Color::from_rgb8(0x25, 0x63, 0xEB),
            primary_strong: Color::from_rgb8(0x1D, 0x4E, 0xD8),
            on_primary: Color::from_rgb8(0xFF, 0xFF, 0xFF),
            secondary: Color::from_rgb8(0xE8, 0xED, 0xF5),
            secondary_strong: Color::from_rgb8(0xD9, 0xE1, 0xEC),
            on_secondary: Color::from_rgb8(0x1B, 0x1F, 0x24),
            danger: Color::from_rgb8(0xDC, 0x26, 0x26),
            danger_strong: Color::from_rgb8(0xB9, 0x1C, 0x1C),
            on_danger: Color::from_rgb8(0xFF, 0xFF, 0xFF),
            background: Color::from_rgb8(0xF7, 0xF8, 0xFA),
            surface: Color::from_rgb8(0xFF, 0xFF, 0xFF),
            text: Color::from_rgb8(0x1B, 0x1F, 0x24),
            muted_text: Color::from_rgb8(0x5C, 0x67, 0x73),
            border: Color::from_rgb8(0xD5, 0xDA, 0xE1),
            disabled: Color::from_rgb8(0xE5, 0xE7, 0xEB),
            on_disabled: Color::from_rgb8(0x9C, 0xA3, 0xAF),
        }
    }

    /// The default dark palette.
    pub const fn dark() -> Self {
        Self {
            primary: Color::from_rgb8(0x60, 0xA5, 0xFA),
            primary_strong: Color::from_rgb8(0x3B, 0x82, 0xF6),
            on_primary: Color::from_rgb8(0x0B, 0x12, 0x20),
            secondary: Color::from_rgb8(0x24, 0x2A, 0x33),
            secondary_strong: Color::from_rgb8(0x30, 0x38, 0x45),
            on_secondary: Color::from_rgb8(0xF3, 0xF5, 0xF7),
            danger: Color::from_rgb8(0xF8, 0x71, 0x71),
            danger_strong: Color::from_rgb8(0xEF, 0x44, 0x44),
            on_danger: Color::from_rgb8(0x1F, 0x0A, 0x0A),
            background: Color::from_rgb8(0x0F, 0x11, 0x15),
            surface: Color::from_rgb8(0x17, 0x1A, 0x21),
            text: Color::from_rgb8(0xF3, 0xF5, 0xF7),
            muted_text: Color::from_rgb8(0x9A, 0xA4, 0xB2),
            border: Color::from_rgb8(0x2B, 0x30, 0x3A),
            disabled: Color::from_rgb8(0x2A, 0x2F, 0x38),
            on_disabled: Color::from_rgb8(0x6B, 0x72, 0x80),
        }
    }
}

/// Spacing scale in a [`Theme`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Spacing {
    /// No spacing.
    pub none: Space,
    /// Extra small spacing.
    pub xs: Space,
    /// Small spacing.
    pub sm: Space,
    /// Medium spacing.
    pub md: Space,
    /// Large spacing.
    pub lg: Space,
    /// Extra large spacing.
    pub xl: Space,
    /// Extra extra large spacing.
    pub xxl: Space,
}

impl Spacing {
    /// The default spacing scale.
    pub const DEFAULT: Self = Self {
        none: space::NONE,
        xs: space::XS,
        sm: space::SM,
        md: space::MD,
        lg: space::LG,
        xl: space::XL,
        xxl: space::XXL,
    };
}

impl Default for Spacing {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Radius scale in a [`Theme`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Radii {
    /// No rounding.
    pub none: Radius,
    /// Small radius.
    pub sm: Radius,
    /// Medium radius.
    pub md: Radius,
    /// Large radius.
    pub lg: Radius,
    /// Extra large radius.
    pub xl: Radius,
    /// Fully rounded/pill radius.
    pub full: Radius,
}

impl Radii {
    /// The default radius scale.
    pub const DEFAULT: Self = Self {
        none: radius::NONE,
        sm: radius::SM,
        md: radius::MD,
        lg: radius::LG,
        xl: radius::XL,
        full: radius::FULL,
    };
}

impl Default for Radii {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Typography size roles in a [`Theme`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Typography {
    /// Large display/title text.
    pub title: FontSize,
    /// Section heading text.
    pub heading: FontSize,
    /// Body text.
    pub body: FontSize,
    /// Control/label text.
    pub label: FontSize,
    /// Helper/caption text.
    pub caption: FontSize,
}

impl Typography {
    /// The default typography scale.
    pub const DEFAULT: Self = Self {
        title: FontSize::new(28),
        heading: FontSize::new(22),
        body: FontSize::new(16),
        label: FontSize::new(14),
        caption: FontSize::new(12),
    };
}

impl Default for Typography {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Default component spacing and radius tokens in a [`Theme`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Components {
    /// Default button corner radius.
    pub button_radius: Radius,
    /// Default button padding.
    pub button_padding: Space,
    /// Default text input corner radius.
    pub input_radius: Radius,
    /// Default text input padding.
    pub input_padding: Space,
    /// Default card corner radius.
    pub card_radius: Radius,
    /// Default card padding.
    pub card_padding: Space,
}

impl Components {
    /// The default component tokens.
    pub const DEFAULT: Self = Self {
        button_radius: radius::MD,
        button_padding: space::SM,
        input_radius: radius::MD,
        input_padding: space::SM,
        card_radius: radius::LG,
        card_padding: space::LG,
    };
}

impl Default for Components {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The immutable kit design theme.
///
/// The active theme is ordinary application state passed read-only to widgets;
/// there is no global mutable theme cell. Applications can construct or modify
/// a value and store it in app shared state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    /// Semantic colors.
    pub palette: Palette,
    /// Spacing scale.
    pub spacing: Spacing,
    /// Corner radius scale.
    pub radii: Radii,
    /// Typography size roles.
    pub typography: Typography,
    /// Default component tokens.
    pub components: Components,
}

impl Theme {
    /// The default light theme.
    pub const fn light() -> Self {
        Self {
            palette: Palette::light(),
            spacing: Spacing::DEFAULT,
            radii: Radii::DEFAULT,
            typography: Typography::DEFAULT,
            components: Components::DEFAULT,
        }
    }

    /// The default dark theme.
    pub const fn dark() -> Self {
        Self {
            palette: Palette::dark(),
            spacing: Spacing::DEFAULT,
            radii: Radii::DEFAULT,
            typography: Typography::DEFAULT,
            components: Components::DEFAULT,
        }
    }
}

impl Default for Theme {
    fn default() -> Self {
        Self::light()
    }
}
