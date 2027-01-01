//! The splash line of a program start: the tagline first, then a line of
//! the pool, written down once per start.

use std::time::Duration;

use estel_io::config::{GlobalConfig, Read};
use estel_ui::launcher::splash::{self, Splash};
use estel_ui::theme::ThemeName;
use estel_workspace::WorkspaceSession;
use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, TestAppContext};

use crate::support::{label, refuse_writes};
use crate::{Settings, Win, open, with};

const TAGLINE: &str = "Native local fiction studio";

async fn launcher(cx: &mut TestAppContext, settings: &Settings) -> Win {
    open(
        cx,
        WorkspaceSession::empty(),
        settings,
        ThemeName::SlateDark,
    )
    .await
}

fn shown(cx: &mut TestAppContext, win: &Win) -> String {
    label(cx, win, "launcher-splash").expect("the line is drawn")
}

fn config(settings: &Settings) -> GlobalConfig {
    match GlobalConfig::read(&settings.config_file()) {
        Read::Readable(config) => config,
        _ => panic!("config.yaml reads"),
    }
}

/// The program starts again: nothing is kept in memory from before.
fn restart(cx: &mut TestAppContext) {
    cx.update(|cx| cx.remove_global::<Splash>());
}

#[gpui_kit::test]
async fn the_first_launch_shows_the_tagline_and_later_ones_a_new_pool_line(
    cx: &mut TestAppContext,
) {
    let settings = Settings::new();
    let win = launcher(cx, &settings).await;
    assert_eq!(shown(cx, &win), TAGLINE);
    let written = config(&settings);
    assert_eq!(written.first_launch_completed, Some(true));
    assert_eq!(written.last_splash_index, None);
    assert!(!estel_assets::SPLASH_LINES.contains(TAGLINE));

    let mut last: Option<i64> = None;
    for start in 0..12 {
        restart(cx);
        let win = launcher(cx, &settings).await;
        let index = config(&settings).last_splash_index.expect("an index");
        let at = usize::try_from(index).unwrap();
        assert!(splash::usable().contains(&at), "start {start}: {at}");
        assert_ne!(Some(index), last, "start {start}");
        assert_eq!(shown(cx, &win), splash::line(at).unwrap(), "start {start}");
        last = Some(index);
    }
}

#[gpui_kit::test]
async fn a_second_window_of_the_same_start_writes_nothing_and_shows_the_same_line(
    cx: &mut TestAppContext,
) {
    let settings = Settings::new();
    std::fs::write(
        settings.config_file(),
        "first_launch_completed: true\nlast_splash_index: 3\n",
    )
    .unwrap();
    let first = launcher(cx, &settings).await;
    let line = shown(cx, &first);
    let bytes = std::fs::read(settings.config_file()).unwrap();
    let second = launcher(cx, &settings).await;
    assert_eq!(shown(cx, &second), line);
    assert_eq!(std::fs::read(settings.config_file()).unwrap(), bytes);
}

#[gpui_kit::test]
async fn the_line_stays_while_the_launcher_is_open(cx: &mut TestAppContext) {
    let settings = Settings::new();
    std::fs::write(
        settings.config_file(),
        "first_launch_completed: true\nlast_splash_index: 3\n",
    )
    .unwrap();
    // The switch between rows and tiles shows over a list.
    let list = estel_io::recent::touched(
        Vec::new(),
        &settings.0.path().join("gone"),
        "Gone",
        None,
        "2026-12-30T10:00:00Z".into(),
    );
    estel_io::recent::write(&settings.list_file(), &list).unwrap();
    let win = launcher(cx, &settings).await;
    let line = shown(cx, &win);
    cx.executor().advance_clock(Duration::from_secs(300));
    cx.run_until_parked();
    assert_eq!(shown(cx, &win), line);
    for view in [1usize, 0] {
        with(cx, &win, |window, cx| {
            window.click(("launcher-view", view), cx)
        });
        assert_eq!(shown(cx, &win), line, "view {view}");
    }
}

#[gpui_kit::test]
async fn a_damaged_config_shows_the_tagline_and_is_kept_before_it_is_written(
    cx: &mut TestAppContext,
) {
    let settings = Settings::new();
    std::fs::write(settings.config_file(), "first_launch_completed: [true\n").unwrap();
    let win = launcher(cx, &settings).await;
    assert_eq!(shown(cx, &win), TAGLINE);
    let kept: Vec<String> = std::fs::read_dir(settings.0.path())
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != "config.yaml" && name.contains("config"))
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let copy = std::fs::read_to_string(settings.0.path().join(&kept[0])).unwrap();
    assert_eq!(copy, "first_launch_completed: [true\n");
    assert_eq!(config(&settings).first_launch_completed, Some(true));
}

#[gpui_kit::test]
async fn a_config_that_cannot_be_written_never_stops_the_launch(cx: &mut TestAppContext) {
    let settings = Settings::new();
    std::fs::write(
        settings.config_file(),
        "first_launch_completed: true\nlast_splash_index: 3\n",
    )
    .unwrap();
    let Some(_refusing) = refuse_writes(&settings.config_file()) else {
        return;
    };
    let win = launcher(cx, &settings).await;
    let line = shown(cx, &win);
    assert_ne!(line, splash::line(3).unwrap());
    assert!(
        splash::usable()
            .iter()
            .any(|&at| splash::line(at) == Some(&*line))
    );
}

#[gpui_kit::test]
async fn every_line_fits_on_one_line_in_the_smallest_window(cx: &mut TestAppContext) {
    const SCALE: f32 = 1.25;
    let settings = Settings::new();
    let win = launcher(cx, &settings).await;
    let visual = gpui_kit::VisualTestContext::from_window(win.handle, cx);
    visual.simulate_resize(gpui_kit::size(gpui_kit::px(1024.0), gpui_kit::px(680.0)));
    visual.simulate_scale_factor_change(SCALE);
    let mut splashes = vec![Splash::Tagline];
    splashes.extend(splash::usable().into_iter().map(Splash::Line));
    let mut wrong = Vec::new();
    for shown in splashes {
        cx.update(|cx| cx.set_global(shown));
        let (line, column) = with(cx, &win, |window, _| {
            (
                window.try_find("launcher-splash").unwrap().bounds(),
                window.try_find("launcher-column").unwrap().bounds(),
            )
        });
        let device = |length: gpui_kit::Pixels| f32::from(length) * SCALE;
        if device(line.size.height) > 18.0 * SCALE + 1.0 {
            wrong.push(format!(
                "{shown:?}: {} device px high",
                device(line.size.height)
            ));
        }
        if line.left() < column.left() || line.right() > column.right() {
            wrong.push(format!("{shown:?}: out of the column"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Every file of the settings folder with its bytes.
fn folder(settings: &Settings) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    let mut files: Vec<_> = std::fs::read_dir(settings.0.path())
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let bytes = std::fs::read(&path).unwrap_or_default();
            (path, bytes)
        })
        .collect();
    files.sort();
    files
}

#[gpui_kit::test]
async fn the_line_is_picked_when_the_window_opens_and_no_frame_writes(cx: &mut TestAppContext) {
    let settings = Settings::new();
    cx.update(gpui_kit::init);
    cx.update(estel_ui::prepare_app);
    let config_file = estel_ui::ConfigFile::read(settings.config_file());
    let (handle, view) = cx
        .update(|cx| {
            estel_ui::open_main_window_keeping_place(
                cx,
                ThemeName::SlateDark,
                WorkspaceSession::empty(),
                config_file,
            )
        })
        .await
        .expect("the window opens");
    let win = Win { handle, view };
    // Picked and written down before the launcher's first frame.
    assert!(cx.update(|cx| cx.has_global::<Splash>()));
    assert_eq!(config(&settings).first_launch_completed, Some(true));
    let before = folder(&settings);
    for _ in 0..3 {
        crate::draw(cx, &win);
    }
    assert_eq!(folder(&settings), before, "no frame writes a file");
    // A frame only reads the pick: with none made, it makes none.
    restart(cx);
    crate::draw(cx, &win);
    assert!(
        !cx.update(|cx| cx.has_global::<Splash>()),
        "no pick in a frame"
    );
    assert_eq!(folder(&settings), before, "no frame writes a file");
    cx.update_window(win.handle, |_, window, _| window.remove_window())
        .unwrap();
    cx.run_until_parked();

    // A start straight into a project picks nothing and writes nothing.
    let story = crate::support::project(&[("a.md", "One.\n")]);
    let before = std::fs::read(settings.config_file()).unwrap();
    let (session, _) = WorkspaceSession::open_project(story.path()).unwrap();
    let win = open(cx, session, &settings, ThemeName::SlateDark).await;
    crate::draw(cx, &win);
    assert!(!cx.update(|cx| cx.has_global::<Splash>()));
    assert_eq!(std::fs::read(settings.config_file()).unwrap(), before);
}
