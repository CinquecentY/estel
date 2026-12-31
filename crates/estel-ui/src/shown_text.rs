//! Every piece of wording the program itself shows or speaks: notices,
//! names, spoken labels and tooltips. The code uses these constants, so the
//! list below is the only place the wording lives, and a test reads all of
//! it. What the writer types, the names of their folders and stories, file
//! contents and lines written to standard error are not the program's
//! wording and are not here.
//!
//! A shown string written anywhere else is not checked.

/// The name of the program, as the title bar and the system show it.
pub const ESTEL: &str = "Estel";

/// Where a notice puts the name of a folder.
pub const FOLDER: &str = "{folder}";

/// Where a toast puts a number.
pub const COUNT: &str = "{count}";

pub const NOT_FOUND_TITLE: &str = "Folder not found";
pub const NOT_PROJECT_TITLE: &str = "This folder isn’t an Estel project";
pub const NOT_PROJECT_BODY: &str =
    "“{folder}” has no story in it. Start a new project, or choose another folder.";
pub const ALREADY_OPEN_TITLE: &str = "This project is already open";
pub const ALREADY_OPEN_BODY: &str = "“{folder}” is open in another Estel window.";
pub const CANNOT_OPEN_TITLE: &str = "This story can’t be opened";
pub const DAMAGED_BODY: &str =
    "Its reading order can’t be read. The file .story/manifest.yaml was left untouched.";
pub const UNWRITABLE_BODY: &str = "Its folder can’t be written to. Nothing was changed.";

/// The buttons of the dialog for a folder that did not open.
pub const CANCEL: &str = "Cancel";
pub const CHOOSE_ANOTHER: &str = "Choose Another…";
/// The foreign folder's third button.
pub const NEW_PROJECT_MORE: &str = "New Project…";

/// The launcher: its wordmark, its actions and the list of projects.
pub const WORDMARK: &str = "estel";
pub const TAGLINE: &str = "Native local fiction studio";

/// The launcher's backdrop: what stands between a project's title and its
/// scene, and its first page with the outline's lines and the three names
/// it underlines, each list split at `|`.
pub const TITLE_SEPARATOR: &str = " · ";
pub const BACKDROP_HEADER: &str = "Jane Austen · Pride and Prejudice (1813)";
pub const BACKDROP_TITLE: &str = "Pride and Prejudice";
pub const BACKDROP_TEXT: &str = "It is a truth universally acknowledged, that a single man in possession of a good fortune, must be in want of a wife.\n\n“My dear Mr. Bennet,” said his lady to him one day, “have you heard that Netherfield Park is let at last?”\n\nMr. Bennet replied that he had not.\n\n“But it is,” returned she; “for Mrs. Long has just been here, and she told me all about it.”";
pub const BACKDROP_OUTLINE: &str =
    "Volume I|Chapter 1|Chapter 2|Chapter 3|Chapter 4|Chapter 5|Chapter 6";
pub const BACKDROP_NAMES: &str = "Mr. Bennet|Netherfield Park|Mrs. Long";
pub const GET_STARTED: &str = "Get started";
pub const NEW_PROJECT: &str = "New Project";
pub const OPEN_PROJECT: &str = "Open Project Folder";
pub const OPEN_COMMAND_PALETTE: &str = "Open Command Palette";
pub const RECENT_PROJECTS: &str = "Recent projects";
/// The switch between rows and cover tiles, and the mark on a tile without
/// a cover.
pub const RECENT_PROJECTS_VIEW: &str = "Recent projects view";
pub const SHOW_AS_ROWS: &str = "Show as Rows";
pub const SHOW_AS_TILES: &str = "Show as Cover Tiles";
pub const ASTERISM: &str = "\u{2042}";
/// The menu of a recent project, and the card of one whose folder is gone.
pub const RECENT_PROJECT_MENU: &str = "Project menu";
pub const OPEN: &str = "Open";
pub const SET_COVER: &str = "Set Cover…";
pub const REMOVE_COVER: &str = "Remove Cover";
pub const SHOW_IN_FOLDER: &str = "Show in Folder";
pub const REMOVE_FROM_RECENT: &str = "Remove from Recent";
pub const LOCATE_FOLDER: &str = "Locate Folder…";
/// The toasts of a cover or a folder that did not do as asked.
pub const COVER_NOT_A_PICTURE: &str = "Couldn’t set the cover. Choose a PNG, JPEG or WebP picture.";
pub const COVER_NOT_WRITTEN: &str =
    "Couldn’t set the cover. Check that the project folder is writable and the disk isn’t full.";
pub const TRASH_FAILED: &str = "Couldn’t move to Trash";
pub const FOLDER_DID_NOT_OPEN: &str = "Couldn’t open the folder.";
/// The line of a recent project: “64,280 words · 2h ago” in a row,
/// “64k · 2h ago” under a tile.
pub const RECENT_WORDS: &str = "{count} words";
pub const THOUSANDS_SHORT: &str = "k";
pub const AGO: &str = "ago";
pub const AGE_MINUTES: &str = "m";
pub const AGE_HOURS: &str = "h";
pub const AGE_DAYS: &str = "d";
pub const AGE_WEEKS: &str = "w";
pub const AGE_MONTHS: &str = "mo";
pub const AGE_YEARS: &str = "y";
/// The New Project dialog.
pub const PROJECT_NAME: &str = "Project name";
pub const LOCATION: &str = "Location";
pub const CHOOSE: &str = "Choose…";
pub const CREATES_IN: &str = "Creates the folder";
pub const CREATE_PROJECT: &str = "Create Project";
pub const NAME_TAKEN: &str = "A folder with this name already exists.";
pub const CANNOT_CREATE: &str = "The project can’t be created here. Choose another location.";
/// The page of a project without scenes, and its dock.
pub const START_YOUR_STORY: &str = "Start your story";
pub const START_SENTENCE: &str =
    "Write in one continuous view. Estel splits it into scene files for you.";
pub const BEGIN_WITH: &str = "Begin with";
pub const NO_SCENES_YET: &str = "No scenes yet.";

/// A pin's right-click menu, and its spoken name.
pub const MARKER_MENU: &str = "Marker";
pub const EDIT_NOTE: &str = "Edit Note";
pub const KEEP_AS_TEXT: &str = "Keep as Text";
pub const DELETE_MARKER: &str = "Delete Marker";

/// The toast after a paste that holds scene-break lines.
pub const PASTED_WORDS: &str = "Pasted {count} words";
pub const PASTED_ONE_WORD: &str = "Pasted 1 word";
pub const MAKE_SCENE_BREAKS: &str = "Make {count} Scene Breaks";
pub const MAKE_ONE_SCENE_BREAK: &str = "Make 1 Scene Break";
pub const UNDO: &str = "Undo";

/// What the window buttons are called aloud.
pub const MINIMISE: &str = "Minimise";
pub const MAXIMISE: &str = "Maximise";
pub const RESTORE: &str = "Restore";
pub const CLOSE: &str = "Close";

/// The column of view icons down the left edge, as it is called aloud.
pub const ACTIVITY_RAIL: &str = "Activity rail";
/// The Manuscript view: its rail icon, its tooltip and its dock's title.
pub const MANUSCRIPT: &str = "Manuscript";
/// A dock's edge: its spoken name and its tooltip.
pub const RESIZE_PANEL: &str = "Resize panel";
pub const RESIZE_HINT: &str = "Drag to resize · double-click to reset";

/// The tab strip: its spoken name, the button at its right, the empty pane.
pub const TABS: &str = "Tabs";
pub const SPLIT_PANE: &str = "Split Pane";
pub const NO_TAB_OPEN: &str = "No tab open";
/// A tab's menu, its spoken name and its rows; `Close` is [`CLOSE`].
pub const TAB_MENU: &str = "Tab";
pub const KEEP_OPEN: &str = "Keep Open";
pub const OPEN_IN_OTHER_PANE: &str = "Open in Other Pane";
pub const MOVE_TO_OTHER_PANE: &str = "Move to Other Pane";
pub const CLOSE_OTHERS: &str = "Close Others";
pub const CLOSE_TO_THE_RIGHT: &str = "Close to the Right";
/// What the reading order's levels are called; the words live with the
/// labels they make.
pub const FULL_MANUSCRIPT: &str = estel_workspace::outline::FULL_MANUSCRIPT;
pub const UNTITLED_SCENE: &str = estel_workspace::outline::UNTITLED_SCENE;
pub const CHAPTER: &str = estel_workspace::outline::CHAPTER;
pub const ARC: &str = estel_workspace::outline::ARC;

// The Manuscript tree.
pub const FILTER_MANUSCRIPT: &str = "Filter manuscript…";
pub const NO_MATCHES: &str = "No matches";
/// The dock header's `+`, aloud, and its menu: also the menu of a
/// container row. A new container's name field opens holding the item's
/// words.
pub const ADD: &str = "Add";
pub const NEW_MENU: &str = "New";
pub const NEW_SCENE: &str = "New Scene";
pub const NEW_CHAPTER: &str = "New Chapter";
pub const NEW_ARC: &str = "New Arc";
/// The field a new row is named in, aloud.
pub const NAME: &str = "Name";

/// The bar above the page that names where the caret is, aloud.
pub const BREADCRUMB: &str = "Breadcrumb";
/// The day-label picker: its spoken name and what an unset one reads.
pub const CHRONOLOGY: &str = "Chronology";
/// The formatting bar, aloud, and its controls.
pub const FORMATTING: &str = "Formatting";
pub const PARAGRAPH_STYLE: &str = "Paragraph Style";
pub const BODY: &str = "Body";
pub const HEADING_1: &str = "Heading 1";
pub const HEADING_2: &str = "Heading 2";
pub const HEADING_3: &str = "Heading 3";
pub const QUOTE: &str = "Quote";
pub const BOLD: &str = "Bold";
pub const ITALIC: &str = "Italic";
pub const STRIKETHROUGH: &str = "Strikethrough";
pub const BULLET_LIST: &str = "Bullet List";
pub const NUMBERED_LIST: &str = "Numbered List";
pub const SCENE_BREAK: &str = "Scene Break";
/// The rail at the right edge of the page, aloud, and its menus.
/// What stands for the parts of the breadcrumb's path that do not fit, and
/// what goes between the parts when the path is read aloud.
pub const PATH_CUT: &str = "…";
pub const PATH_SEPARATOR: &str = " › ";
/// A formatting button that is on, aloud.
pub const PRESSED: &str = "pressed";
pub const STORY_TIMELINE: &str = "Story Timeline";
pub const HIDE_TIMELINE: &str = "Hide Story Timeline";
pub const SHOW_TIMELINE: &str = "Show Story Timeline";
/// The status bar, aloud, and its counts: “Manuscript: 64,280 w”.
pub const STATUS_BAR: &str = "Status bar";
pub const SCENE: &str = "Scene";
pub const SELECTION: &str = "Selection";
pub const WORDS: &str = "w";
pub const COUNT_DOT: &str = "·";

/// The window that offers unsaved text back after a crash.
pub const RECOVER_TITLE: &str = "Recover Unsaved Text";
pub const DECIDE_LATER: &str = "Decide later";
pub const DECIDE_LATER_HINT: &str = "Decide later (Esc) — recovery copies are kept";
pub const RECOVERED_FILES: &str = "Recovered files";
pub const FILES_HEADING: &str = "Files ({count})";
pub const TEXT_EDITED: &str = "Text edited";
pub const CLOSED_UNEXPECTEDLY: &str = "Estel closed unexpectedly";
pub const NOTHING_CHANGES: &str = "Nothing changes until you choose.";
pub const RECOVERED_AT: &str = "Recovered";
pub const VS_SAVED: &str = "vs saved";
pub const SCENE_NOT_FOUND: &str = "Scene not found";
pub const ADDED_WORDS: &str = "+";
pub const REMOVED_WORDS: &str = "−";
pub const WORDS_BETWEEN: &str = " / ";
pub const RESTORE_RECOVERED: &str = "Restore Recovered Text";
pub const DISCARD: &str = "Discard";
pub const DISCARD_HINT: &str = "Discard deletes the recovered copy.";
pub const ESC_TO_DECIDE_LATER: &str = "Esc to decide later";
pub const RECOVERED_TEXT: &str = "Recovered text";
/// The toast after journal files that could not be read were set aside.
pub const DAMAGED_ONE: &str = "Couldn’t read the recovered text of “{title}”. It was set aside.";
pub const DAMAGED_UNKNOWN: &str = "Couldn’t read the recovered text of a scene. It was set aside.";
pub const DAMAGED_MANY: &str =
    "Couldn’t read the recovered text of {count} scenes. It was set aside.";

/// The toast when a new scene, chapter or arc could not be made.
pub const COULDNT_CREATE_TITLED: &str =
    "Couldn’t create “{title}”. Check that the project folder is writable and the disk isn’t full.";
pub const COULDNT_CREATE_SCENE: &str =
    "Couldn’t create the scene. Check that the project folder is writable and the disk isn’t full.";
pub const COULDNT_CREATE_CHAPTER: &str = "Couldn’t create the chapter. Check that the project folder is writable and the disk isn’t full.";
pub const COULDNT_CREATE_ARC: &str =
    "Couldn’t create the arc. Check that the project folder is writable and the disk isn’t full.";

/// The save state at the right of the status bar.
pub const SAVING: &str = "Saving…";
pub const COULDNT_SAVE: &str = "Couldn’t save";
pub const RETRY: &str = "Retry";
pub const COULDNT_SAVE_TITLES: &str = "Couldn’t save: {titles}";
pub const AND_MORE: &str = "and {count} more";
pub const RECOVERY_PENDING: &str = "Recovery pending";
/// While the recovery journal cannot be written or is far behind the text.
pub const RECOVERY_OFF: &str = "Crash recovery is off";
pub const RECOVERY_OFF_TIP: &str =
    "Estel can’t write to this project’s recovery folder. Unsaved text would be lost in a crash.";
pub const REVIEW: &str = "Review";
/// The prompt when a close, a switch or a new project finds unsaved files.
pub const COULDNT_SAVE_FILES: &str = "Estel couldn’t save {count} files.";
pub const COULDNT_SAVE_ONE_FILE: &str = "Estel couldn’t save 1 file.";
pub const KEPT_IN_JOURNAL: &str = "Your unsaved text is kept in the recovery journal.";
pub const NOT_IN_JOURNAL: &str =
    "Some unsaved text is not in the recovery journal. If you close now, it will be lost.";
pub const CLOSE_ANYWAY: &str = "Close Anyway";
pub const RETRY_SAVE: &str = "Retry Save";

/// The Settings window.
pub const SETTINGS: &str = "Settings";
pub const GLOBAL_DEFAULTS: &str = "Global Defaults";
pub const APPEARANCE: &str = "Appearance & Typography";
pub const EDITOR_SAFETY: &str = "Editor & Safety";
pub const THEME: &str = "Theme";
pub const PROSE_TYPOGRAPHY: &str = "Prose typography";
pub const SLATE_DARK: &str = "Slate Dark";
pub const WARM_LIGHT: &str = "Warm Light";
pub const SEPIA_DARK: &str = "Sepia Dark";
pub const PROSE_FONT: &str = "Prose font";
pub const FONT_SIZE: &str = "Font size";
pub const LINE_HEIGHT: &str = "Line height";
pub const COLUMN_WIDTH: &str = "Column width";
pub const PARAGRAPH_STYLE_LABEL: &str = "Paragraph style";
pub const WEB_SERIAL_BLOCK: &str = "Web-Serial Block";
pub const BOOK_INDENT: &str = "Book Indent";
pub const UNIT_PX: &str = "px";
pub const UNIT_CH: &str = "ch";
pub const UNIT_S: &str = "s";
pub const SMART_TYPOGRAPHY: &str = "Smart typography";
pub const SMART_TYPOGRAPHY_NOTE: &str = "Curly quotes, dashes and ellipses as you type.";
pub const TYPEWRITER_CENTRING: &str = "Typewriter centring in Zen Mode";
pub const TYPEWRITER_CENTRING_NOTE: &str =
    "Keeps the line you are typing near the middle of the screen.";
pub const AUTOSAVE: &str = "Autosave after a pause";
pub const FORMATTING_TOOLBAR: &str = "Formatting toolbar";
pub const FORMATTING_TOOLBAR_NOTE: &str = "Bubble shows on selected text, with + on empty lines.";
pub const TOOLBAR_BAR: &str = "Bar";
pub const TOOLBAR_BUBBLE: &str = "Bubble";
pub const TOOLBAR_OFF: &str = "Off";
/// The spoken name of the `+` of an empty line and of its menu.
pub const LINE_FORMAT: &str = "Line format";
/// A field a story changes: its dot's hover text, in two parts, and the
/// spoken label of the dot.
pub const CHANGED_FOR_STORY: &str = "Changed for this story";
pub const RESET: &str = "Reset";
pub const CHANGED_FOR_STORY_RESET: &str = "Changed for this story · Reset";
/// In Global Defaults, a field the open story changes.
pub const OVERRIDDEN_IN: &str = "Overridden in {story}";
/// The story tab's pill, spoken.
pub const CHANGES: &str = "{count} changes";
pub const ONE_CHANGE: &str = "1 change";
/// A story whose settings file cannot be read.
pub const STORY_SETTINGS_UNREADABLE: &str =
    "This story’s settings can’t be read, so Global Defaults are used.";
pub const STORY_SETTINGS_UNREADABLE_NOTE: &str = "This story’s settings can’t be read, so Global Defaults are used. The file .story/project.yaml was left untouched.";
pub const COULDNT_SAVE_STORY_SETTINGS: &str = "Couldn’t save this story’s settings. Check that the project folder is writable and the disk isn’t full.";
pub const COULDNT_SAVE_SETTINGS: &str = "Couldn’t save your settings. Check that Estel’s settings folder is writable and the disk isn’t full.";

/// Quick Open and the Command Palette: the surface, its groups, its
/// footer in two parts around the `>`, the empty pane's hint in two parts
/// around the key, and the names of the commands.
pub const QUICK_OPEN: &str = "Quick Open";
pub const COMMAND_PALETTE: &str = "Command Palette";
pub const RECENTLY_USED: &str = "Recently used";
pub const ALL_COMMANDS: &str = "All commands";
pub const TYPE_BEFORE: &str = "Type";
pub const FOR_COMMANDS: &str = "for commands";
pub const PRESS_BEFORE: &str = "Press";
pub const TO_JUMP_TO_A_SCENE: &str = "to jump to a scene";
pub const OPEN_PROJECT_MORE: &str = "Open Project Folder…";
pub const SETTINGS_MORE: &str = "Settings…";
pub const SAVE_NOW: &str = "Save Now";
pub const OPEN_FULL_MANUSCRIPT: &str = "Open Full Manuscript";
pub const TOGGLE_LEFT_DOCK: &str = "Toggle Left Dock";
pub const FILTER_MANUSCRIPT_COMMAND: &str = "Filter Manuscript";
pub const CLOSE_TAB: &str = "Close Tab";
pub const CLOSE_OTHER_TABS: &str = "Close Other Tabs";
pub const CLOSE_TABS_TO_THE_RIGHT: &str = "Close Tabs to the Right";
pub const KEEP_TAB_OPEN: &str = "Keep Tab Open";
pub const NEXT_TAB: &str = "Next Tab";
pub const PREVIOUS_TAB: &str = "Previous Tab";
pub const FOCUS_FIRST_PANE: &str = "Focus First Pane";
pub const FOCUS_SECOND_PANE: &str = "Focus Second Pane";
pub const STYLE_BODY: &str = "Paragraph Style: Body";
pub const STYLE_HEADING_1: &str = "Paragraph Style: Heading 1";
pub const STYLE_HEADING_2: &str = "Paragraph Style: Heading 2";
pub const STYLE_HEADING_3: &str = "Paragraph Style: Heading 3";
pub const STYLE_QUOTE: &str = "Paragraph Style: Quote";
pub const INSERT_SCENE_BREAK: &str = "Insert Scene Break";
pub const REDO: &str = "Redo";
pub const CUT: &str = "Cut";
pub const COPY: &str = "Copy";
pub const PASTE: &str = "Paste";
pub const PASTE_AS_PLAIN_TEXT: &str = "Paste as Plain Text";
pub const SELECT_ALL: &str = "Select All";
pub const TOGGLE_MARKER_NOTES: &str = "Toggle Marker Notes";

/// The Find strip under a page: its label, its field's name, its buttons,
/// a pattern that does not compile, and the command.
pub const FIND_LABEL: &str = "Find:";
pub const FIND: &str = "Find";
pub const PREVIOUS_MATCH: &str = "Previous Match";
pub const NEXT_MATCH: &str = "Next Match";
pub const MATCH_CASE: &str = "Match Case";
pub const WHOLE_WORD: &str = "Whole Word";
pub const REGEX: &str = "Regex";
pub const SCENE_ONLY: &str = "Scene only";
/// The words on the three toggles.
pub const MATCH_CASE_WORD: &str = "Aa";
pub const WHOLE_WORD_WORD: &str = "W";
pub const REGEX_WORD: &str = ".*";
pub const CLOSE_FIND: &str = "Close Find";
pub const INVALID_REGEX: &str = "Invalid regex";

/// Raw Markdown Peek: its strip in two parts round the dot, its button, a
/// scene it cannot show, the command, and the menu of the tab strip's
/// `···` button.
pub const RAW_MARKDOWN: &str = "Raw Markdown";
pub const READ_ONLY: &str = "Read-only";
pub const CLOSE_PEEK: &str = "Close Peek";
pub const CANNOT_SHOW_MARKDOWN: &str = "This scene can’t be shown as Markdown.";
pub const RAW_MARKDOWN_PEEK: &str = "Raw Markdown Peek";
pub const MORE: &str = "More";
pub const EDITOR_MENU: &str = "Editor menu";

/// Zen Mode: its name in the menu and the palette, and the hint on entering
/// round the keys that leave it: "Zen Mode · Ctrl K › Z to leave".
pub const ZEN_MODE: &str = "Zen Mode";
pub const TO_LEAVE: &str = "to leave";

/// Every constant above.
#[cfg(test)]
const ALL: &[&str] = &[
    ESTEL,
    NOT_FOUND_TITLE,
    NOT_PROJECT_TITLE,
    NOT_PROJECT_BODY,
    ALREADY_OPEN_TITLE,
    ALREADY_OPEN_BODY,
    CANNOT_OPEN_TITLE,
    DAMAGED_BODY,
    UNWRITABLE_BODY,
    CANCEL,
    CHOOSE_ANOTHER,
    NEW_PROJECT_MORE,
    WORDMARK,
    TAGLINE,
    TITLE_SEPARATOR,
    BACKDROP_HEADER,
    BACKDROP_TITLE,
    BACKDROP_TEXT,
    BACKDROP_OUTLINE,
    BACKDROP_NAMES,
    GET_STARTED,
    NEW_PROJECT,
    OPEN_PROJECT,
    OPEN_COMMAND_PALETTE,
    RECENT_PROJECTS,
    RECENT_PROJECTS_VIEW,
    SHOW_AS_ROWS,
    SHOW_AS_TILES,
    ASTERISM,
    RECENT_PROJECT_MENU,
    OPEN,
    SET_COVER,
    REMOVE_COVER,
    SHOW_IN_FOLDER,
    REMOVE_FROM_RECENT,
    LOCATE_FOLDER,
    COVER_NOT_A_PICTURE,
    COVER_NOT_WRITTEN,
    TRASH_FAILED,
    FOLDER_DID_NOT_OPEN,
    RECENT_WORDS,
    THOUSANDS_SHORT,
    AGO,
    AGE_MINUTES,
    AGE_HOURS,
    AGE_DAYS,
    AGE_WEEKS,
    AGE_MONTHS,
    AGE_YEARS,
    PROJECT_NAME,
    LOCATION,
    CHOOSE,
    CREATES_IN,
    CREATE_PROJECT,
    NAME_TAKEN,
    CANNOT_CREATE,
    START_YOUR_STORY,
    START_SENTENCE,
    BEGIN_WITH,
    NO_SCENES_YET,
    MARKER_MENU,
    EDIT_NOTE,
    KEEP_AS_TEXT,
    DELETE_MARKER,
    PASTED_WORDS,
    PASTED_ONE_WORD,
    MAKE_SCENE_BREAKS,
    MAKE_ONE_SCENE_BREAK,
    UNDO,
    MINIMISE,
    MAXIMISE,
    RESTORE,
    CLOSE,
    ACTIVITY_RAIL,
    MANUSCRIPT,
    RESIZE_PANEL,
    RESIZE_HINT,
    TABS,
    SPLIT_PANE,
    NO_TAB_OPEN,
    TAB_MENU,
    KEEP_OPEN,
    OPEN_IN_OTHER_PANE,
    MOVE_TO_OTHER_PANE,
    CLOSE_OTHERS,
    CLOSE_TO_THE_RIGHT,
    FILTER_MANUSCRIPT,
    NO_MATCHES,
    ADD,
    NEW_MENU,
    NEW_SCENE,
    NEW_CHAPTER,
    NEW_ARC,
    NAME,
    FULL_MANUSCRIPT,
    UNTITLED_SCENE,
    CHAPTER,
    ARC,
    BREADCRUMB,
    CHRONOLOGY,
    FORMATTING,
    PARAGRAPH_STYLE,
    BODY,
    HEADING_1,
    HEADING_2,
    HEADING_3,
    QUOTE,
    BOLD,
    ITALIC,
    STRIKETHROUGH,
    BULLET_LIST,
    NUMBERED_LIST,
    SCENE_BREAK,
    PATH_CUT,
    PATH_SEPARATOR,
    PRESSED,
    STORY_TIMELINE,
    HIDE_TIMELINE,
    SHOW_TIMELINE,
    STATUS_BAR,
    SCENE,
    SELECTION,
    WORDS,
    COUNT_DOT,
    RECOVER_TITLE,
    DECIDE_LATER,
    DECIDE_LATER_HINT,
    RECOVERED_FILES,
    FILES_HEADING,
    TEXT_EDITED,
    CLOSED_UNEXPECTEDLY,
    NOTHING_CHANGES,
    RECOVERED_AT,
    VS_SAVED,
    SCENE_NOT_FOUND,
    ADDED_WORDS,
    REMOVED_WORDS,
    WORDS_BETWEEN,
    RESTORE_RECOVERED,
    DISCARD,
    DISCARD_HINT,
    ESC_TO_DECIDE_LATER,
    RECOVERED_TEXT,
    DAMAGED_ONE,
    DAMAGED_UNKNOWN,
    DAMAGED_MANY,
    SAVING,
    COULDNT_SAVE,
    RETRY,
    COULDNT_SAVE_TITLES,
    AND_MORE,
    RECOVERY_PENDING,
    REVIEW,
    COULDNT_SAVE_FILES,
    COULDNT_SAVE_ONE_FILE,
    KEPT_IN_JOURNAL,
    CLOSE_ANYWAY,
    RETRY_SAVE,
    NOT_IN_JOURNAL,
    COULDNT_CREATE_TITLED,
    COULDNT_CREATE_SCENE,
    COULDNT_CREATE_CHAPTER,
    COULDNT_CREATE_ARC,
    RECOVERY_OFF,
    RECOVERY_OFF_TIP,
    SETTINGS,
    GLOBAL_DEFAULTS,
    APPEARANCE,
    EDITOR_SAFETY,
    THEME,
    PROSE_TYPOGRAPHY,
    SLATE_DARK,
    WARM_LIGHT,
    SEPIA_DARK,
    PROSE_FONT,
    FONT_SIZE,
    LINE_HEIGHT,
    COLUMN_WIDTH,
    PARAGRAPH_STYLE_LABEL,
    WEB_SERIAL_BLOCK,
    BOOK_INDENT,
    UNIT_PX,
    UNIT_CH,
    UNIT_S,
    SMART_TYPOGRAPHY,
    SMART_TYPOGRAPHY_NOTE,
    TYPEWRITER_CENTRING,
    TYPEWRITER_CENTRING_NOTE,
    AUTOSAVE,
    FORMATTING_TOOLBAR,
    FORMATTING_TOOLBAR_NOTE,
    TOOLBAR_BAR,
    TOOLBAR_BUBBLE,
    TOOLBAR_OFF,
    LINE_FORMAT,
    CHANGED_FOR_STORY,
    RESET,
    CHANGED_FOR_STORY_RESET,
    OVERRIDDEN_IN,
    CHANGES,
    ONE_CHANGE,
    STORY_SETTINGS_UNREADABLE,
    STORY_SETTINGS_UNREADABLE_NOTE,
    COULDNT_SAVE_STORY_SETTINGS,
    COULDNT_SAVE_SETTINGS,
    QUICK_OPEN,
    COMMAND_PALETTE,
    RECENTLY_USED,
    ALL_COMMANDS,
    TYPE_BEFORE,
    FOR_COMMANDS,
    PRESS_BEFORE,
    TO_JUMP_TO_A_SCENE,
    OPEN_PROJECT_MORE,
    SETTINGS_MORE,
    SAVE_NOW,
    OPEN_FULL_MANUSCRIPT,
    TOGGLE_LEFT_DOCK,
    FILTER_MANUSCRIPT_COMMAND,
    CLOSE_TAB,
    CLOSE_OTHER_TABS,
    CLOSE_TABS_TO_THE_RIGHT,
    KEEP_TAB_OPEN,
    NEXT_TAB,
    PREVIOUS_TAB,
    FOCUS_FIRST_PANE,
    FOCUS_SECOND_PANE,
    STYLE_BODY,
    STYLE_HEADING_1,
    STYLE_HEADING_2,
    STYLE_HEADING_3,
    STYLE_QUOTE,
    INSERT_SCENE_BREAK,
    REDO,
    CUT,
    COPY,
    PASTE,
    PASTE_AS_PLAIN_TEXT,
    SELECT_ALL,
    TOGGLE_MARKER_NOTES,
    FIND_LABEL,
    FIND,
    PREVIOUS_MATCH,
    NEXT_MATCH,
    MATCH_CASE,
    WHOLE_WORD,
    REGEX,
    SCENE_ONLY,
    MATCH_CASE_WORD,
    WHOLE_WORD_WORD,
    REGEX_WORD,
    CLOSE_FIND,
    INVALID_REGEX,
    RAW_MARKDOWN,
    READ_ONLY,
    CLOSE_PEEK,
    CANNOT_SHOW_MARKDOWN,
    RAW_MARKDOWN_PEEK,
    MORE,
    EDITOR_MENU,
    ZEN_MODE,
    TO_LEAVE,
];

/// The empty pane's hint, with `keys` written as the keymap shows the key
/// of Quick Open in plain text.
pub fn no_tab_hint(keys: &str) -> String {
    format!("{NO_TAB_OPEN} · {PRESS_BEFORE} {keys} {TO_JUMP_TO_A_SCENE}")
}

/// `count` with a comma between thousands, as counts are shown.
pub fn thousands(count: usize) -> String {
    let digits = count.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// `count` as a count of words: “64,280 w”.
pub fn words(count: usize) -> String {
    format!("{} {WORDS}", thousands(count))
}

/// The status bar's two counts: the manuscript's, or the selection's while
/// text is selected, then the scene's.
pub fn status_counts(
    manuscript: usize,
    selection: Option<usize>,
    scene: usize,
) -> (String, String) {
    let first = match selection {
        Some(count) => format!("{SELECTION}: {}", words(count)),
        None => format!("{MANUSCRIPT}: {}", words(manuscript)),
    };
    (first, format!("{SCENE}: {}", words(scene)))
}

/// The count of a scene's container, shown over the status bar's counts:
/// “Chapter 14: 4,120 w”.
pub fn container_count(name: &str, count: usize) -> String {
    format!("{name}: {}", words(count))
}

/// The paste toast's line and its first link, with the real counts.
pub fn paste_toast(words: usize, breaks: usize) -> (String, String) {
    let line = if words == 1 {
        PASTED_ONE_WORD.to_owned()
    } else {
        PASTED_WORDS.replace(COUNT, &thousands(words))
    };
    let link = if breaks == 1 {
        MAKE_ONE_SCENE_BREAK.to_owned()
    } else {
        MAKE_SCENE_BREAKS.replace(COUNT, &thousands(breaks))
    };
    (line, link)
}

/// How many words were added and removed: “+84 w / −6 w”, each part apart.
pub fn word_changes(added: usize, removed: usize) -> (String, String) {
    (
        format!("{ADDED_WORDS}{}", words(added)),
        format!("{REMOVED_WORDS}{}", words(removed)),
    )
}

/// The line above the recovered text: “Recovered 18:51 vs saved 18:40 · ”,
/// or with the scene gone “Recovered 18:51 · Scene not found · ”.
pub fn recovered_line(recovered: &str, saved: Option<&str>) -> String {
    match saved {
        Some(saved) => format!("{RECOVERED_AT} {recovered} {VS_SAVED} {saved} {COUNT_DOT} "),
        None => format!("{RECOVERED_AT} {recovered} {COUNT_DOT} {SCENE_NOT_FOUND} {COUNT_DOT} "),
    }
}

/// What a row of the recovered files says under its name: “Text edited”,
/// with the time when one scene has more than one copy.
pub fn edited_line(time: Option<&str>) -> String {
    match time {
        Some(time) => format!("{TEXT_EDITED} {COUNT_DOT} {time}"),
        None => TEXT_EDITED.to_owned(),
    }
}

pub fn recovered_files(count: usize) -> String {
    FILES_HEADING.replace(COUNT, &thousands(count))
}

/// The toast after damaged journal files were set aside: the scene's title
/// when there is one, how many when there are more.
pub fn damaged_toast(titles: &[Option<String>]) -> String {
    match titles {
        [Some(title)] => DAMAGED_ONE.replace("{title}", title),
        [None] => DAMAGED_UNKNOWN.to_owned(),
        _ => DAMAGED_MANY.replace(COUNT, &thousands(titles.len())),
    }
}

/// The tooltip of “Couldn’t save”: the titles of up to five scenes, then
/// how many more.
pub fn couldnt_save_titles(titles: &[String]) -> String {
    const SHOWN: usize = 5;
    let mut list = titles
        .iter()
        .take(SHOWN)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if titles.len() > SHOWN {
        list.push(' ');
        list.push_str(&AND_MORE.replace(COUNT, &thousands(titles.len() - SHOWN)));
    }
    COULDNT_SAVE_TITLES.replace("{titles}", &list)
}

/// The toast after a new scene, chapter or arc could not be made: its
/// title when the writer gave it one, otherwise its kind.
pub fn couldnt_create(kind: estel_io::creation::Kind, title: Option<&str>) -> String {
    use estel_io::creation::Kind;
    match title.and_then(estel_io::creation::settled_name) {
        Some(title) => COULDNT_CREATE_TITLED.replace("{title}", &title),
        None => match kind {
            Kind::Scene => COULDNT_CREATE_SCENE,
            Kind::Chapter => COULDNT_CREATE_CHAPTER,
            Kind::Arc => COULDNT_CREATE_ARC,
        }
        .to_owned(),
    }
}

/// The hover text of a mark in Global Defaults, with the story's title.
pub fn overridden_in(story: &str) -> String {
    OVERRIDDEN_IN.replace("{story}", story)
}

/// The story tab's pill, as a screen reader says it.
pub fn changes(count: usize) -> String {
    if count == 1 {
        ONE_CHANGE.to_owned()
    } else {
        CHANGES.replace(COUNT, &count.to_string())
    }
}

/// The heading of the prompt about files that could not be saved.
pub fn couldnt_save_files(count: usize) -> String {
    if count == 1 {
        COULDNT_SAVE_ONE_FILE.to_owned()
    } else {
        COULDNT_SAVE_FILES.replace(COUNT, &thousands(count))
    }
}

#[cfg(test)]
mod tests {
    use super::{ALL, container_count, paste_toast, status_counts, thousands};

    #[test]
    fn the_status_bar_reads_manuscript_or_selection_then_scene() {
        let read = |(a, b): (String, String)| format!("{a} · {b}");
        assert_eq!(
            read(status_counts(64_280, None, 1_842)),
            "Manuscript: 64,280 w · Scene: 1,842 w"
        );
        assert_eq!(
            read(status_counts(64_280, Some(17), 1_842)),
            "Selection: 17 w · Scene: 1,842 w"
        );
        assert_eq!(
            read(status_counts(0, None, 0)),
            "Manuscript: 0 w · Scene: 0 w"
        );
        assert_eq!(container_count("Chapter 14", 4120), "Chapter 14: 4,120 w");
    }

    #[test]
    fn counts_get_a_comma_between_thousands_and_the_toast_its_numbers() {
        assert_eq!(thousands(0), "0");
        assert_eq!(thousands(999), "999");
        assert_eq!(thousands(2140), "2,140");
        assert_eq!(thousands(1_234_567), "1,234,567");
        assert_eq!(
            paste_toast(2140, 3),
            (
                "Pasted 2,140 words".to_owned(),
                "Make 3 Scene Breaks".to_owned()
            )
        );
        assert_eq!(
            paste_toast(1, 1),
            ("Pasted 1 word".to_owned(), "Make 1 Scene Break".to_owned())
        );
    }

    #[test]
    fn the_recovery_wording_reads_as_the_design_writes_it() {
        use super::*;
        let (added, removed) = word_changes(84, 6);
        assert_eq!(
            format!(
                "{}{added}{WORDS_BETWEEN}{removed}",
                recovered_line("18:51", Some("18:40"))
            ),
            "Recovered 18:51 vs saved 18:40 · +84 w / −6 w"
        );
        assert_eq!(
            recovered_line("18:51", None),
            "Recovered 18:51 · Scene not found · "
        );
        assert_eq!(edited_line(Some("18:51")), "Text edited · 18:51");
        assert_eq!(recovered_files(2), "Files (2)");
        assert_eq!(
            damaged_toast(&[Some("The Gate".into())]),
            "Couldn’t read the recovered text of “The Gate”. It was set aside."
        );
        assert_eq!(
            damaged_toast(&[None]),
            "Couldn’t read the recovered text of a scene. It was set aside."
        );
        assert_eq!(
            damaged_toast(&[None, Some("A".into()), None]),
            "Couldn’t read the recovered text of 3 scenes. It was set aside."
        );
        let titles: Vec<String> = ["A", "B", "C", "D", "E", "F", "G", "H"]
            .map(String::from)
            .to_vec();
        assert_eq!(couldnt_save_titles(&titles[..1]), "Couldn’t save: A");
        assert_eq!(couldnt_save_titles(&titles[..2]), "Couldn’t save: A, B");
        assert_eq!(
            couldnt_save_titles(&titles[..6]),
            "Couldn’t save: A, B, C, D, E and 1 more"
        );
        assert_eq!(
            couldnt_save_titles(&titles),
            "Couldn’t save: A, B, C, D, E and 3 more"
        );
        assert_eq!(couldnt_save_files(1), "Estel couldn’t save 1 file.");
        use estel_io::creation::Kind;
        let check = "Check that the project folder is writable and the disk isn’t full.";
        for kind in [Kind::Scene, Kind::Chapter, Kind::Arc] {
            assert_eq!(
                couldnt_create(kind, Some(" The Lantern ")),
                format!("Couldn’t create “The Lantern”. {check}")
            );
            // Named as the title would be stored: one line, trimmed.
            assert_eq!(
                couldnt_create(kind, Some("  The\nLantern \r\n")),
                format!("Couldn’t create “The Lantern”. {check}")
            );
        }
        for (kind, word) in [
            (Kind::Scene, "scene"),
            (Kind::Chapter, "chapter"),
            (Kind::Arc, "arc"),
        ] {
            let plain = format!("Couldn’t create the {word}. {check}");
            assert_eq!(couldnt_create(kind, None), plain);
            assert_eq!(couldnt_create(kind, Some("  ")), plain);
        }
        assert_eq!(couldnt_save_files(2), "Estel couldn’t save 2 files.");
    }

    #[test]
    fn the_programs_own_wording_uses_typographic_quotes_and_apostrophes() {
        for text in ALL {
            assert!(
                !text.contains(['\'', '"']),
                "straight quote or apostrophe in shown text: {text}"
            );
        }
    }

    /// Whether `text` writes a shortcut itself, as only the keymap may.
    fn writes_a_shortcut(text: &str) -> bool {
        [
            "Ctrl+", "Shift+", "Alt+", "Cmd", "\u{2318}", "\u{2325}", "\u{21E7}", "\u{2303}",
        ]
        .iter()
        .any(|written| text.contains(written))
    }

    #[test]
    fn no_shown_text_writes_a_shortcut_itself() {
        for text in ALL {
            assert!(
                !writes_a_shortcut(text),
                "shortcut written into shown text: {text}"
            );
        }
    }

    #[test]
    fn the_shortcut_guard_catches_every_written_form() {
        for text in [
            "Bold  Ctrl+B",
            "Press Shift+F10",
            "Alt+F4 closes",
            "Cmd W",
            "\u{2318}W",
            "\u{2325}F",
            "\u{21E7}\u{2318}M",
            "\u{2303}\u{2318}F",
        ] {
            assert!(writes_a_shortcut(text), "{text}");
        }
        assert!(!writes_a_shortcut("Esc to decide later"));
    }

    #[test]
    fn every_constant_of_the_module_is_in_the_list() {
        let source = include_str!("shown_text.rs");
        let declared = source
            .lines()
            .filter(|line| {
                line.starts_with("pub const ")
                    && !line.starts_with("pub const FOLDER:")
                    && !line.starts_with("pub const COUNT:")
            })
            .count();
        assert_eq!(declared, ALL.len());
    }

    #[test]
    fn the_launcher_writes_no_word_of_its_lines_outside_this_module() {
        let entry = include_str!("launcher/entry.rs");
        let recent = include_str!("../../estel-io/src/recent.rs");
        for (file, text) in [("entry.rs", entry), ("recent.rs", recent)] {
            let code = text.split("#[cfg(test)]").next().unwrap_or_default();
            for written in [
                "\" words\"",
                "\"{} words\"",
                "\" · \"",
                " ago\"",
                "\"k\"",
                "}k\"",
            ] {
                assert!(!code.contains(written), "{file} writes {written}");
            }
        }
    }
}
