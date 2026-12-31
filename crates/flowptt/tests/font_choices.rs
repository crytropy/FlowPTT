use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use flowptt::bundled_font;
use flowptt::font_choices::{self, InstalledFonts};
use gpui::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineLayout, Pixels,
    PlatformTextSystem, RenderGlyphParams, Size, TextRenderingMode, TextSystem, font,
};
use ttf_parser::{Face, Tag};

const HEADLESS_HAS_NO_FONTS: bool = cfg!(windows);
const A_HUNDREDTH_OF_AN_EM: u16 = 10;

struct CountsListings {
    platform: Arc<dyn PlatformTextSystem>,
    listings: AtomicUsize,
}

impl PlatformTextSystem for CountsListings {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> gpui::Result<()> {
        self.platform.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.listings.fetch_add(1, Ordering::SeqCst);
        self.platform.all_font_names()
    }

    fn font_id(&self, descriptor: &Font) -> gpui::Result<FontId> {
        self.platform.font_id(descriptor)
    }

    fn font_metrics(&self, font_id: FontId) -> FontMetrics {
        self.platform.font_metrics(font_id)
    }

    fn typographic_bounds(&self, font_id: FontId, glyph_id: GlyphId) -> gpui::Result<Bounds<f32>> {
        self.platform.typographic_bounds(font_id, glyph_id)
    }

    fn advance(&self, font_id: FontId, glyph_id: GlyphId) -> gpui::Result<Size<f32>> {
        self.platform.advance(font_id, glyph_id)
    }

    fn glyph_for_char(&self, font_id: FontId, ch: char) -> Option<GlyphId> {
        self.platform.glyph_for_char(font_id, ch)
    }

    fn glyph_raster_bounds(
        &self,
        params: &RenderGlyphParams,
    ) -> gpui::Result<Bounds<DevicePixels>> {
        self.platform.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        raster_bounds: Bounds<DevicePixels>,
    ) -> gpui::Result<(Size<DevicePixels>, Vec<u8>)> {
        self.platform.rasterize_glyph(params, raster_bounds)
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        self.platform.layout_line(text, font_size, runs)
    }

    fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
        self.platform.recommended_rendering_mode(font_id, font_size)
    }
}

fn main() {
    let platform = gpui_kit::platform::current_platform(!HEADLESS_HAS_NO_FONTS);
    fonts_are_listed_once_however_often_one_is_looked_for(platform.text_system());
    let text_system = TextSystem::new(platform.text_system());
    text_system
        .add_fonts(vec![bundled_font::DATA.into()])
        .unwrap();
    only_aligned_fonts_are_offered_and_the_bundled_one_is_left_out(&text_system);
    a_font_is_found_by_any_of_its_names(&text_system);
    an_installed_font_is_found_even_when_gpui_falls_back_to_it(&text_system);
    another_aligned_font_is_offered(&text_system);
    a_font_with_one_character_too_wide_is_left_out(&text_system);
}

fn fonts_are_listed_once_however_often_one_is_looked_for(platform: Arc<dyn PlatformTextSystem>) {
    let counting = Arc::new(CountsListings {
        platform,
        listings: AtomicUsize::new(0),
    });
    let text_system = TextSystem::new(counting.clone());
    let used_when_missing = text_system.resolve_font(&font("No Such Font"));
    let fallback = text_system.get_font_for_id(used_when_missing).unwrap();

    let installed = InstalledFonts::listed_by(&text_system);
    let listings_so_far = counting.listings.load(Ordering::SeqCst);
    for _ in 0..3 {
        assert!(installed.has("Arial", &text_system));
        assert!(installed.has(fallback.family.as_ref(), &text_system));
        assert!(!installed.has("No Such Font", &text_system));
    }
    assert_eq!(counting.listings.load(Ordering::SeqCst), listings_so_far);
}

fn only_aligned_fonts_are_offered_and_the_bundled_one_is_left_out(text_system: &TextSystem) {
    let installed = text_system.all_font_names();
    let started = Instant::now();
    let offered =
        InstalledFonts::listed_by(text_system).aligned_besides_the_bundled_one(text_system);
    println!(
        "{} of {} fonts in {:?}: {offered:?}",
        offered.len(),
        installed.len(),
        started.elapsed()
    );
    assert!(installed.iter().any(|name| name == "Arial"));
    for left_out in ["Arial", "Sarasa Mono TC", "等距更紗黑體 TC"] {
        assert!(!offered.iter().any(|name| name == left_out), "{left_out}");
    }
}

fn a_font_is_found_by_any_of_its_names(text_system: &TextSystem) {
    let used = |family| font_choices::installed_or_bundled(family, text_system);
    assert_eq!(used("Arial"), "Arial");
    assert_eq!(used("Sarasa Mono TC"), "Sarasa Mono TC");
    assert_eq!(used("No Such Font"), "Sarasa Mono TC");
    let has_mingliu = text_system
        .all_font_names()
        .iter()
        .any(|name| name == "細明體");
    if has_mingliu {
        assert_eq!(used("細明體"), "細明體");
        assert_eq!(used("MingLiU"), "MingLiU");
    } else {
        println!("skipped: MingLiU is not installed");
    }
}

fn an_installed_font_is_found_even_when_gpui_falls_back_to_it(text_system: &TextSystem) {
    let used_when_missing = text_system.resolve_font(&font("No Such Font"));
    let fallback = text_system.get_font_for_id(used_when_missing).unwrap();
    let family = fallback.family.as_ref();
    println!("GPUI falls back to {family}");
    assert!(
        text_system
            .all_font_names()
            .iter()
            .any(|name| name == family)
    );
    assert_eq!(
        font_choices::installed_or_bundled(family, text_system),
        family
    );
}

fn table_of_the_bundled_font(tag: &[u8; 4]) -> Range<usize> {
    let face = Face::parse(bundled_font::DATA, 0).unwrap();
    let table = face
        .raw_face()
        .table_records
        .into_iter()
        .find(|table| table.tag == Tag::from_bytes(tag))
        .unwrap();
    let start = table.offset as usize;
    start..start + table.length as usize
}

fn bundled_font_renamed(name: &str) -> Vec<u8> {
    let in_the_file =
        |name: &str| -> Vec<u8> { name.encode_utf16().flat_map(u16::to_be_bytes).collect() };
    let mut font = bundled_font::DATA.to_vec();
    let names = &mut font[table_of_the_bundled_font(b"name")];
    for known in ["Sarasa", "等距更紗黑體"] {
        let known = in_the_file(known);
        for start in 0..names.len() - known.len() {
            let found = &mut names[start..start + known.len()];
            if found == known {
                found.copy_from_slice(&in_the_file(name));
            }
        }
    }
    font
}

fn widen(character: char, font: &mut [u8]) {
    let face = Face::parse(bundled_font::DATA, 0).unwrap();
    let glyph = face.glyph_index(character).unwrap();
    let last_width = face.tables().hhea.number_of_metrics - 1;
    let start = table_of_the_bundled_font(b"hmtx").start + 4 * usize::from(glyph.0.min(last_width));
    let width = face.glyph_hor_advance(glyph).unwrap() + A_HUNDREDTH_OF_AN_EM;
    font[start..start + 2].copy_from_slice(&width.to_be_bytes());
}

fn is_among(name: &str, families: &[String]) -> bool {
    families.iter().any(|family| family.starts_with(name))
}

fn another_aligned_font_is_offered(text_system: &TextSystem) {
    let font = bundled_font_renamed("Copy A");
    text_system.add_fonts(vec![font.into()]).unwrap();
    let offered =
        InstalledFonts::listed_by(text_system).aligned_besides_the_bundled_one(text_system);
    assert!(is_among("Copy A", &offered), "{offered:?}");
}

fn a_font_with_one_character_too_wide_is_left_out(text_system: &TextSystem) {
    for (name, character) in [("Copy B", 'i'), ("Copy C", 'W'), ("Copy D", '中')] {
        let mut font = bundled_font_renamed(name);
        widen(character, &mut font);
        text_system.add_fonts(vec![font.into()]).unwrap();
        assert!(is_among(name, &text_system.all_font_names()), "{name}");
        let offered =
            InstalledFonts::listed_by(text_system).aligned_besides_the_bundled_one(text_system);
        assert!(!is_among(name, &offered), "{character} in {offered:?}");
    }
}
