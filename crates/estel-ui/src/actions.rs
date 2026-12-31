//! Things the program can be told to do. The caret actions have keys the
//! program binds; the others have no key and no button. Tests send any of
//! them to a window, and a driver build also binds keys for the others.

use crate::prose::nav::Step;
use crate::prose::typography::ParagraphStyle;
use crate::theme::ThemeName;

/// Shows another theme. Nothing is saved.
#[derive(Clone, PartialEq, Debug, gpui_kit::Action)]
#[action(namespace = estel, no_json)]
pub struct SetTheme(pub ThemeName);

/// Shows the paragraphs in another style. Nothing is saved.
#[derive(Clone, PartialEq, Debug, gpui_kit::Action)]
#[action(namespace = estel, no_json)]
pub struct SetParagraphStyle(pub ParagraphStyle);

/// Gives the blocks of the selection a paragraph style. No key yet; the
/// formatting bar's style control runs it.
#[derive(Clone, PartialEq, Debug, gpui_kit::Action)]
#[action(namespace = estel, no_json)]
pub struct SetBlockStyle(pub estel_core::edit::Style);

/// Moves the caret, or with `extend` the end of the selection that is not
/// anchored, by one step.
#[derive(Clone, PartialEq, Debug, gpui_kit::Action)]
#[action(namespace = estel, no_json)]
pub struct MoveCaret {
    pub step: Step,
    pub extend: bool,
}

gpui_kit::actions!(
    estel,
    [
        NewProject,
        OpenProjectFolder,
        SaveAll,
        SelectAll,
        CopySelection,
        CutSelection,
        Paste,
        PasteAsPlainText,
        InsertNewline,
        InsertSoftBreak,
        DeleteBackward,
        DeleteForward,
        DeleteWordBackward,
        DeleteWordForward,
        IndentItem,
        OutdentItem,
        ToggleBold,
        ToggleItalic,
        ToggleStrike,
        ToggleBulletList,
        ToggleNumberedList,
        InsertSceneBreak,
        Undo,
        Redo,
        CollapseMarker,
        OpenContextMenu,
        ToggleMarkerNotes,
        StartChord,
        ToggleLeftDock,
        OpenSettings,
        QuickOpen,
        CommandPalette,
        PressRail,
        RailUp,
        RailDown,
        FocusNextRegion,
        FocusPreviousRegion,
        CloseTab,
        NextRecentTab,
        PreviousRecentTab,
        NextTab,
        PreviousTab,
        FocusFirstPane,
        FocusSecondPane,
        SplitPane,
        StripNext,
        StripPrevious,
        StripFirst,
        StripLast,
        StripActivate,
        StripLeave,
        Find,
        RawMarkdownPeek,
        ClosePeek,
        ToggleZenMode,
        Quit,
    ]
);

/// Scrolls Raw Markdown Peek by one step.
#[derive(Clone, PartialEq, Debug, gpui_kit::Action)]
#[action(namespace = estel, no_json)]
pub struct PeekScroll(pub crate::peek::PeekStep);
