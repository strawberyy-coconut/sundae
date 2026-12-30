use sundae::{Color, Element, Theme, View, button, text};

#[derive(Clone)]
enum Message {
    Save,
}

#[test]
fn facade_reexports_kit_tokens_and_widgets() {
    let theme = Theme::light();
    assert_eq!(theme.palette.primary, Color::from_rgb8(0x25, 0x63, 0xEB));

    let element: Element<'_, Message> = button(&theme, text(&theme, "Save"))
        .on_press(Message::Save)
        .into();
    let _ = element;

    let owned: View<Message> = button(&theme, text(&theme, "Save"))
        .on_press(Message::Save)
        .into();
    let _ = owned;
}
