//! The bundled fonts must be found by their exact family names. Without this,
//! GPUI quietly draws with another font when a name does not match a file.
//!
//! The headless test platform has no text system, so this opens the real one
//! of the operating system. On Linux it needs a display (CI runs it under a
//! virtual one).

use std::borrow::Cow;

use gpui_kit::platform::current_platform;
use gpui_kit::{FontStyle, FontWeight, font};

fn requested(bundled: &estel_assets::BundledFont) -> gpui_kit::Font {
    let mut requested = font(bundled.family);
    requested.weight = FontWeight(f32::from(bundled.weight));
    if bundled.italic {
        requested.style = FontStyle::Italic;
    }
    requested
}

#[test]
fn all_eleven_bundled_fonts_resolve_by_their_configured_names() {
    let text_system = current_platform(false).text_system();
    text_system
        .add_fonts(
            estel_assets::FONTS
                .iter()
                .map(|font| Cow::Borrowed(font.bytes))
                .collect(),
        )
        .expect("the bundled fonts install");

    let families = text_system.all_font_names();
    for bundled in &estel_assets::FONTS {
        assert!(
            families.iter().any(|name| name == bundled.family),
            "{} is not an installed family name",
            bundled.family
        );
        if let Err(error) = text_system.font_id(&requested(bundled)) {
            panic!(
                "{} weight {} italic {} did not resolve: {error}",
                bundled.family, bundled.weight, bundled.italic
            );
        }
    }
}

#[test]
fn a_family_that_does_not_exist_is_reported_as_missing() {
    let text_system = current_platform(false).text_system();
    let mut unknown = font("No Such Family");
    unknown.weight = FontWeight(400.0);
    assert!(text_system.font_id(&unknown).is_err());
}

#[test]
fn the_interface_font_resolves_to_the_bundled_inter_files() {
    let text_system = current_platform(false).text_system();
    text_system
        .add_fonts(
            estel_assets::FONTS
                .iter()
                .map(|font| Cow::Borrowed(font.bytes))
                .collect(),
        )
        .expect("the bundled fonts install");

    let bundled: Vec<&estel_assets::BundledFont> = estel_assets::FONTS
        .iter()
        .filter(|font| font.family == estel_ui::UI_FONT)
        .collect();
    assert_eq!(bundled.len(), 4, "Inter is bundled as four static files");

    let mut resolved = Vec::new();
    for file in bundled {
        let id = text_system
            .font_id(&requested(file))
            .unwrap_or_else(|error| panic!("Inter {} did not resolve: {error}", file.weight));
        resolved.push(id);
    }
    // Four different files, so no request fell back to one stand-in font.
    resolved.sort_by_key(|id| id.0);
    resolved.dedup();
    assert_eq!(resolved.len(), 4);
}
