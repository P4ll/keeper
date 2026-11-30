use iced::widget::{container, rule};
use iced::{Color, Font, Pixels, Settings, Theme, border, theme};

const PAPER: Color = Color::from_rgb8(249, 247, 242);
pub(super) const SIDEBAR: Color = Color::from_rgb8(238, 235, 228);
pub(super) const LINE: Color = Color::from_rgb8(219, 214, 204);
pub(super) const INCOME: Color = Color::from_rgb8(33, 98, 77);
pub(super) const EXPENSE: Color = Color::from_rgb8(144, 70, 51);
const INK: Color = Color::from_rgb8(43, 42, 37);
pub(super) const MUTED: Color = Color::from_rgb8(99, 95, 85);
pub(super) const MONO: Font = Font::with_name("Menlo");

pub(super) fn keeper() -> Theme {
    Theme::custom(
        "Keeper".to_owned(),
        theme::Palette {
            background: PAPER,
            text: INK,
            primary: INCOME,
            success: INCOME,
            danger: EXPENSE,
            ..theme::Palette::LIGHT
        },
    )
}

pub(super) fn settings() -> Settings {
    Settings {
        default_font: Font::with_name("System Font"),
        default_text_size: Pixels(14.0),
        ..Settings::default()
    }
}

pub(super) fn card(_: &Theme) -> container::Style {
    container::Style::default()
        .background(Color::WHITE)
        .border(border::rounded(8).width(1).color(LINE))
}

pub(super) fn divider(theme: &Theme) -> rule::Style {
    rule::Style {
        color: LINE,
        ..rule::default(theme)
    }
}
