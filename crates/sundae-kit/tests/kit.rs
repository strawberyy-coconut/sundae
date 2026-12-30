use iced_widget::core::Padding;
use sundae_core::{Asset, Dimensions};
use sundae_kit::prelude::*;
use sundae_kit::{
    Color, Element, FontSize, Length, Pixels, Radius, ScrollDirection, Space, Theme, button,
    caption, card, column, container, heading, image, label, radius, row, scrollable, space, stack,
    text, text_input, title,
};

type Renderer = iced_widget::Renderer;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Message {
    Save,
    NameChanged(String),
    Submit,
}

const LOGO: Asset = Asset::new(
    "/assets/logo.png",
    "image/png",
    "0123456789abcdef",
    Some(Dimensions {
        width: 64,
        height: 32,
    }),
    &[0x89, b'P', b'N', b'G'],
);

#[test]
fn default_theme_provides_typed_tokens() {
    let light = Theme::light();
    let dark = Theme::dark();
    assert_eq!(Theme::default(), light);
    assert_ne!(light.palette.background, dark.palette.background);
    assert_ne!(light.palette.primary, dark.palette.primary);

    assert_eq!(light.spacing.md, space::MD);
    assert_eq!(light.radii.lg, radius::LG);
    assert_eq!(light.typography.body, FontSize::new(16));
    assert_eq!(light.components.button_radius, radius::MD);

    let custom = Theme {
        spacing: Spacing {
            md: Space::new(20),
            ..light.spacing
        },
        palette: Palette {
            primary: Color::from_rgb8(1, 2, 3),
            ..light.palette
        },
        ..light
    };
    assert_eq!(custom.spacing.md, Space::new(20));
    assert_eq!(custom.palette.primary, Color::from_rgb8(1, 2, 3));
    assert_eq!(custom.spacing.lg, light.spacing.lg);
}

#[test]
fn typed_tokens_convert_to_iced_values() {
    assert_eq!(Pixels::from(Space::new(12)), Pixels(12.0));
    assert_eq!(Padding::from(space::MD), Padding::new(12.0));
    assert_eq!(Pixels::from(FontSize::new(18)), Pixels(18.0));

    let converted: iced_core::border::Radius = radius::LG.into();
    assert_eq!(converted.top_left, 12.0);
    assert_eq!(converted.bottom_right, 12.0);
    assert_eq!(Radius::new(6).px(), 6);
    assert_eq!(space::XXL.px(), 32);
}

#[test]
fn widgets_convert_into_kit_and_raw_iced_elements() {
    let theme = Theme::light();

    let title_text: Element<'_, Message, Renderer> = title(&theme, "Account").into();
    let heading_text: Element<'_, Message, Renderer> = heading(&theme, "Profile").into();
    let body_text: Element<'_, Message, Renderer> = text(&theme, "Hello").into();
    let label_text: Element<'_, Message, Renderer> = label(&theme, "Name").into();
    let caption_text: Element<'_, Message, Renderer> = caption(&theme, "Required").into();

    let input: Element<'_, Message, Renderer> =
        text_input::<Message, Renderer>(&theme, "Your name", "Ada")
            .on_input(Message::NameChanged)
            .on_submit(Message::Submit)
            .padding(theme.spacing.sm)
            .size(theme.typography.body)
            .radius(theme.components.input_radius)
            .border_color(theme.palette.border)
            .focused_border_color(theme.palette.primary)
            .into();

    let owned_input: View<Message, Renderer> =
        text_input::<Message, Renderer>(&theme, "Your name", String::from("Ada"))
            .on_input(Message::NameChanged)
            .on_submit(Message::Submit)
            .into();
    let owned_view: View<Message, Renderer> =
        column([owned_input, text(&theme, String::from("Owned")).into()]).into();
    let _ = owned_view;

    let primary: Element<'_, Message, Renderer> = button(&theme, text(&theme, "Save"))
        .on_press(Message::Save)
        .padding(theme.spacing.sm)
        .radius(theme.components.button_radius)
        .background(theme.palette.primary)
        .hover_background(theme.palette.primary_strong)
        .text_color(theme.palette.on_primary)
        .width(Length::Fill)
        .into();

    let secondary: Element<'_, Message, Renderer> = button(&theme, text(&theme, "Cancel"))
        .secondary(&theme)
        .on_press(Message::Save)
        .into();

    let danger: Element<'_, Message, Renderer> = button(&theme, text(&theme, "Delete"))
        .danger(&theme)
        .on_press(Message::Save)
        .into();

    let disabled: Element<'_, Message, Renderer> = button(&theme, text(&theme, "Disabled")).into();

    let form: Element<'_, Message, Renderer> = column([
        label_text,
        input,
        row([secondary, primary]).spacing(theme.spacing.sm).into(),
        danger,
        disabled,
    ])
    .spacing(theme.spacing.md)
    .padding(theme.spacing.lg)
    .into();

    let card_element: Element<'_, Message, Renderer> =
        card(&theme, form).width(Length::Fill).into();

    let image_element: Element<'_, Message, Renderer> =
        image(LOGO).size(64).radius(theme.radii.md).into();

    let scrollable_element: Element<'_, Message, Renderer> = scrollable(
        &theme,
        column([title_text, heading_text, body_text, caption_text]),
    )
    .height(Length::Fill)
    .into();

    let layered: Element<'_, Message, Renderer> = stack([card_element, image_element])
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

    // Raw iced elements can be mixed directly with kit widgets.
    let raw: Element<'_, Message, Renderer> = iced_widget::text("raw iced").into();

    let root: Element<'_, Message, Renderer> = container(
        &theme,
        column([
            column([text(&theme, "Raw").into(), raw]).into(),
            scrollable_element,
            layered,
        ])
        .spacing(theme.spacing.lg),
    )
    .padding(theme.spacing.lg)
    .background(theme.palette.background)
    .into();

    let _ = root;
}

#[test]
fn card_and_container_styling_build_with_dark_theme() {
    let dark = Theme::dark();
    let inner: Element<'_, Message, Renderer> = button(&dark, text(&dark, "Continue")).into();

    let element: Element<'_, Message, Renderer> = container(&dark, inner)
        .padding(dark.spacing.md)
        .radius(dark.radii.md)
        .background(dark.palette.surface)
        .text_color(dark.palette.text)
        .border_color(dark.palette.border)
        .border_width(1.0)
        .width(Length::Fill)
        .into();

    let _ = element;
}

#[test]
fn scrolling_helpers_cover_both_axes() {
    let theme = Theme::light();
    let vertical: Element<'_, Message, Renderer> = scrollable(&theme, text(&theme, "vertical"))
        .direction(ScrollDirection::Vertical)
        .into();
    let horizontal: Element<'_, Message, Renderer> = scrollable(&theme, text(&theme, "horizontal"))
        .direction(ScrollDirection::Horizontal)
        .into();
    let both: Element<'_, Message, Renderer> = scrollable(&theme, text(&theme, "both"))
        .direction(ScrollDirection::Both)
        .into();
    let _ = (vertical, horizontal, both);
}
