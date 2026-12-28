use gpui::{TextSystem, font, px};

use crate::bundled_font;

const NOT_INSTALLED: &str = "ptt-gpui-font-that-is-not-installed";
const ONE_EM: f32 = 1000.0;
const LARGEST_DIFFERENCE: f32 = 1.0;

pub struct InstalledFonts {
    names: Vec<String>,
}

impl InstalledFonts {
    pub fn listed_by(text_system: &TextSystem) -> Self {
        Self {
            names: text_system.all_font_names(),
        }
    }

    pub fn aligned_besides_the_bundled_one(&self, text_system: &TextSystem) -> Vec<String> {
        let mut families = self.names.clone();
        families.retain(|family| {
            !bundled_font::ALL_FAMILY_NAMES.contains(&family.as_str())
                && is_aligned(family, text_system)
        });
        families
    }

    pub fn has(&self, family: &str, text_system: &TextSystem) -> bool {
        is_found_by_name(family, text_system) || self.lists(family)
    }

    fn lists(&self, family: &str) -> bool {
        self.names.iter().any(|name| name == family)
    }
}

fn is_aligned(family: &str, text_system: &TextSystem) -> bool {
    let font_id = text_system.resolve_font(&font(family.to_owned()));
    [('i', 0.5), ('W', 0.5), ('中', 1.0)]
        .into_iter()
        .all(|(character, ems)| {
            text_system
                .advance(font_id, px(ONE_EM), character)
                .is_ok_and(|advance| {
                    (f32::from(advance.width) - ems * ONE_EM).abs() <= LARGEST_DIFFERENCE
                })
        })
}

fn is_found_by_name(family: &str, text_system: &TextSystem) -> bool {
    let id_of = |family: &str| text_system.resolve_font(&font(family.to_owned()));
    id_of(family) != id_of(NOT_INSTALLED)
}

fn is_installed(family: &str, text_system: &TextSystem) -> bool {
    is_found_by_name(family, text_system) || InstalledFonts::listed_by(text_system).lists(family)
}

pub fn installed_or_bundled(family: &str, text_system: &TextSystem) -> String {
    if is_installed(family, text_system) {
        family.to_owned()
    } else {
        tracing::error!("the chosen font is not installed, so the bundled one is used");
        bundled_font::FAMILY.to_owned()
    }
}
