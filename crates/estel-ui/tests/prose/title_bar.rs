//! The title bar over the real text system: the name in its typeface, and a
//! long story title that never takes the place to move the window from.

use estel_ui::prose::typography::ParagraphStyle;
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{FontWeight, SharedString, TextRun, font, px};

use super::page::{Page, project_of};

fn bounds(page: &mut Page, id: &'static str) -> (f32, f32) {
    page.with_window(move |window, _| {
        let b = window.find(id).bounds();
        (f32::from(b.origin.x), f32::from(b.size.width))
    })
}

fn titled(title: &str) -> Page {
    let folder = project_of(&[("a.md".to_owned(), "One.\n".to_owned())]);
    let manifest = folder.path().join(".story").join("manifest.yaml");
    let text = std::fs::read_to_string(&manifest).expect("the manifest");
    let text = text.replacen("title: Test", &format!("title: {title}"), 1);
    std::fs::write(&manifest, text).expect("the manifest");
    let (session, _) = WorkspaceSession::open_project(folder.path()).expect("a project");
    Page::with_session(
        folder,
        session,
        ThemeName::SlateDark,
        ParagraphStyle::WebSerialBlock,
    )
}

#[test]
fn the_name_is_set_in_inter_13_px_semibold_after_the_16_px_mark() {
    let mut page = titled("Iron and Rust");
    let (_, width) = bounds(&mut page, "title-bar-wordmark");
    let shaped = page.with_window(|window, _| {
        let mut inter = font("Inter");
        inter.weight = FontWeight::SEMIBOLD;
        let run = TextRun {
            len: "Estel".len(),
            font: inter,
            color: gpui_kit::black(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line =
            window
                .text_system()
                .shape_line(SharedString::from("Estel"), px(13.0), &[run], None);
        f32::from(line.width)
    });
    assert!(shaped > 20.0, "the name has real width: {shaped}");
    assert!(
        (width - (16.0 + 8.0 + shaped)).abs() < 0.5,
        "{width} for a name of {shaped}"
    );
}

#[test]
fn a_long_title_is_cut_short_and_the_middle_stays_to_move_the_window() {
    let long = "The Very Long Chronicle of the Iron Road and Everything That Happened Along It \
                Before the Rust Took the Valley and the River Turned Red Under the Old Bridge";
    let mut page = titled(long);
    page.resize(1024.0, 680.0);
    let (story_x, story_w) = bounds(&mut page, "title-bar-story");
    let (caption_x, caption_w) = bounds(&mut page, "title-bar-caption");
    let (buttons_x, _) = bounds(&mut page, "title-bar-buttons");
    assert!(caption_w >= 48.0, "the middle keeps room: {caption_w}");
    assert!(
        story_x + story_w <= caption_x,
        "the title ends before the middle"
    );
    assert!(
        caption_x + caption_w <= buttons_x,
        "the middle ends before the buttons"
    );
}
