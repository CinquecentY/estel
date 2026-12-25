//! Shared by the tests that shape real text. The headless test platform has
//! no text system, so these open the real one of the operating system. On
//! Linux that needs a display (CI runs the tests under a virtual one).

use std::borrow::Cow;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::platform::current_platform;
use gpui_kit::{
    Font, FontStyle, FontWeight, ShapedLine, SharedString, TextRun, TextSystem, WindowTextSystem,
    font, px,
};

/// A text system holding the real fonts of the system and the bundled ones.
pub fn text_system() -> Rc<WindowTextSystem> {
    let platform = current_platform(false).text_system();
    let system = Arc::new(TextSystem::new(platform));
    system
        .add_fonts(
            estel_assets::FONTS
                .iter()
                .map(|font| Cow::Borrowed(font.bytes))
                .collect(),
        )
        .expect("the bundled fonts install");
    Rc::new(WindowTextSystem::new(system))
}

pub fn font_of(family: &str, weight: f32, italic: bool) -> Font {
    let mut requested = font(family.to_owned());
    requested.weight = FontWeight(weight);
    if italic {
        requested.style = FontStyle::Italic;
    }
    requested
}

/// One line of Merriweather 400 at 16.5 px, as body text is shaped.
pub fn body_line(system: &WindowTextSystem, text: &str) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: font_of("Merriweather", 400.0, false),
        color: gpui_kit::black(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    system.shape_line(
        SharedString::from(text.to_owned()),
        px(16.5),
        std::slice::from_ref(&run),
        None,
    )
}

/// The blocks of a scene file's text.
pub fn blocks_of(markdown: &str) -> Vec<estel_core::Block> {
    estel_core::SceneDoc::parse(markdown)
        .expect("a readable scene")
        .blocks
}
