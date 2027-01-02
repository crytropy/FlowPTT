use bbs_screen::Color;
use gpui::{
    AnyElement, App, InteractiveElement, IntoElement, ParentElement, SharedString, Styled,
    TextSystem, div, rgb,
};
use gpui_kit::component::ActiveTheme;

use super::{
    SettingsPage,
    controls::{Row, group},
    fixed_sizes,
};
use crate::{
    bundled_font,
    palette::Palette,
    segments::{choice_button, choice_group},
    settings::{FontSettings, Settings},
};

const FOLLOWS_THE_WINDOW: &str = "window";
const COLORS_ON_A_CAPSULE: [Color; 4] = [
    Color::BrightRed,
    Color::BrightGreen,
    Color::BrightYellow,
    Color::BrightCyan,
];

impl SettingsPage {
    pub(super) fn appearance(&self, cx: &App) -> AnyElement {
        let font = &self.store.read(cx).settings().font;
        let family = self.dropdown(
            "字型",
            self.font_options(font, cx.text_system()),
            |settings| settings.font.family.clone().into(),
            |settings, family| settings.font.family = family.to_owned(),
            cx,
        );
        let size = self.dropdown("字級", size_options(font), shown_size, choose_size, cx);
        let blinking = self.switch(
            "游標閃爍",
            |settings| settings.cursor_blinks,
            |settings, blinks| settings.cursor_blinks = blinks,
            cx,
        );
        div()
            .flex()
            .flex_col()
            .gap_4()
            .child(self.preview.clone())
            .child(group(
                "字體",
                [
                    Row::new("字型").control(family),
                    Row::new("字級").control(size),
                ],
                cx,
            ))
            .child(group(
                "顏色與游標",
                [
                    Row::new("色盤").control(self.palettes(cx)),
                    Row::new("游標閃爍").control(blinking),
                ],
                cx,
            ))
            .into_any_element()
    }

    fn palettes(&self, cx: &App) -> impl IntoElement + use<> {
        let theme = cx.theme();
        let chosen = self.store.read(cx).settings().palette;
        let capsules = Palette::ALL.map(|palette| {
            let store = self.store.clone();
            let is_chosen = palette == chosen;
            let (edge, surface) = if is_chosen {
                (theme.primary, theme.primary.opacity(0.1))
            } else {
                (theme.border, theme.transparent)
            };
            let (hovered, ring) = (theme.secondary, theme.ring);
            let dots = COLORS_ON_A_CAPSULE
                .map(|color| div().size_2().rounded_xs().bg(rgb(palette.rgb(color))));
            choice_button(palette_name(palette), is_chosen, move |cx| {
                store.update(cx, |store, cx| {
                    store.change(|settings| settings.palette = palette, cx);
                });
            })
            .gap_2()
            .h_8()
            .px_3()
            .rounded(theme.radius_full())
            .border_color(edge)
            .bg(surface)
            .hover(move |style| if is_chosen { style } else { style.bg(hovered) })
            .focus_visible(move |style| style.border_color(ring))
            .child(div().flex().gap_0p5().children(dots))
            .child(palette_name(palette))
        });
        choice_group("色盤").flex_wrap().gap_2().children(capsules)
    }

    fn font_options(
        &self,
        font: &FontSettings,
        text_system: &TextSystem,
    ) -> Vec<(SharedString, SharedString)> {
        let mut families = vec![bundled_font::FAMILY];
        families.extend(self.font_families.iter().map(String::as_str));
        families.push(&font.family);
        let mut options: Vec<(SharedString, SharedString)> = Vec::new();
        for family in families {
            if options.iter().all(|(listed, _)| listed != family) {
                let name = if family == bundled_font::FAMILY {
                    "更紗等寬黑體 TC（內附）".into()
                } else if self.is_known_to_be_missing(family, text_system) {
                    format!("{family}（沒有安裝，現在用內附的）").into()
                } else {
                    SharedString::from(family.to_owned())
                };
                options.push((family.to_owned().into(), name));
            }
        }
        options
    }

    fn is_known_to_be_missing(&self, family: &str, text_system: &TextSystem) -> bool {
        self.installed_fonts
            .as_ref()
            .is_some_and(|installed| !installed.has(family, text_system))
    }
}

fn size_options(font: &FontSettings) -> Vec<(SharedString, SharedString)> {
    std::iter::once((FOLLOWS_THE_WINDOW.into(), "跟著視窗大小".into()))
        .chain(fixed_sizes(font.size))
        .collect()
}

fn shown_size(settings: &Settings) -> SharedString {
    match settings.font.size {
        Some(size) => size.to_string().into(),
        None => FOLLOWS_THE_WINDOW.into(),
    }
}

fn choose_size(settings: &mut Settings, chosen: &str) {
    settings.font.size = chosen.parse().ok();
}

fn palette_name(palette: Palette) -> &'static str {
    match palette {
        Palette::Pcman => "PCMan",
        Palette::Vga => "VGA",
        Palette::Campbell => "Campbell",
    }
}
