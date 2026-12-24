use gpui_kit::test::{TestQueryExt, TestWindowExt};
use gpui_kit::{AppContext, TestAppContext};

#[gpui_kit::test]
async fn main_window_opens_with_nothing_in_it(cx: &mut TestAppContext) {
    cx.update(gpui_kit::init);
    let (handle, _) = cx
        .update(estel_ui::open_main_window)
        .await
        .expect("the main window opens");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.elements().is_empty(), "the window shows nothing yet");
    })
    .expect("the window is open");
}
