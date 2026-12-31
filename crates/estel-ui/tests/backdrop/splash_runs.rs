//! How each splash line is drawn: plain words, markers in their editing
//! look, and keys and file names in mono.

use estel_ui::keymap::Platform;
use estel_ui::launcher::splash::{Run, runs};
use estel_ui::theme::{Theme, ThemeName, Token};

fn p(text: &str) -> Run {
    Run::Plain(text.into())
}

fn m(text: &str) -> Run {
    Run::Mono(text.into())
}

fn k(text: &str, token: Token) -> Run {
    Run::Marker(text.into(), token)
}

/// Every line of the pool, as board and keymap say it is drawn, written
/// out by hand. The keys differ by system.
fn expected(mac: bool) -> Vec<Vec<Run>> {
    let (p_key, zen) = if mac {
        ("\u{2318}P", "\u{2318}K Z")
    } else {
        ("Ctrl+P", "Ctrl+K Z")
    };
    vec![
        vec![p("Where long stories get written.")],
        vec![p("One chapter at a time.")],
        vec![p("Second drafts welcome.")],
        vec![p("Chekhov\u{2019}s gun is still loaded.")],
        vec![p("Take a breather. The lines will follow.")],
        vec![
            p("Don\u{2019}t be afraid of "),
            k("[RETCON]", Token::MarkerRetcon),
            p("s."),
        ],
        vec![k(
            "[IDEA: Add your own marker types in Settings.]",
            Token::CanonLore,
        )],
        vec![p("Check your Stash.")],
        vec![p("Hover a name to see what they\u{2019}re all about.")],
        vec![m("F2"), p(" once, rename everywhere.")],
        vec![m(p_key), p(" knows where it all is.")],
        vec![m(zen), p(" in, "), m(zen), p(" out.")],
        vec![p("History remembers every draft.")],
        vec![p("It\u{2019}s just folders on disk.")],
        vec![p("Long story short, it\u{2019}s all in your computer.")],
        vec![p("Wi-Fi optional. Talent may vary.")],
        vec![p("No account. No trial. Simple.")],
        vec![p("Free. Not \u{201C}free for 21 days.\u{201D}")],
        vec![p("No quotas here. Get wild.")],
        vec![p("Zero browser tabs required.")],
        vec![m("final_v3_REAL.docx"), p("? Never again.")],
        vec![k("[TODO: Insert witty message here.]", Token::MarkerTodo)],
        vec![p("Reading this instead of writing?")],
        vec![p("One\u{2026} more\u{2026} scene.")],
        vec![p("Also try a fresh cup of tea.")],
    ]
}

#[test]
fn every_line_splits_into_the_runs_it_is_drawn_in() {
    let pool: Vec<&str> = estel_assets::SPLASH_LINES.lines().collect();
    for (platform, mac) in [(Platform::WindowsLinux, false), (Platform::Mac, true)] {
        for (line, expected) in pool.iter().zip(expected(mac)) {
            assert_eq!(runs(line, platform), expected, "{line} on {platform:?}");
        }
    }
}

#[test]
fn a_marker_not_registered_or_badly_formed_is_plain_text() {
    let w = Platform::WindowsLinux;
    assert_eq!(runs("A [NOTE] here.", w), vec![p("A [NOTE] here.")]);
    assert_eq!(runs("Open [TODO here.", w), vec![p("Open [TODO here.")]);
    assert_eq!(
        runs("[todo] and [Retcon: x]", w),
        vec![
            k("[todo]", Token::MarkerTodo),
            p(" and "),
            k("[Retcon: x]", Token::MarkerRetcon)
        ]
    );
    assert_eq!(
        runs("notes.txt, v1.2 and F2x.", w),
        vec![m("notes.txt"), p(", v1.2 and F2x.")]
    );
}

#[test]
fn the_marker_colours_are_the_boards_in_every_theme() {
    // From the board's colour tables: todo, retcon, lore. Warm Light's todo
    // is the darker amber the owner chose for contrast, not the board's.
    let board = [
        (ThemeName::SlateDark, [0xD9A24B, 0xE07070, 0xA78BFA]),
        (ThemeName::WarmLight, [0x9B6610, 0xB83838, 0x6D4CC2]),
        (ThemeName::SepiaDark, [0xE5844F, 0xE07070, 0xB094E0]),
    ];
    for (name, colours) in board {
        let theme = Theme::new(name);
        for (token, rgb) in [Token::MarkerTodo, Token::MarkerRetcon, Token::CanonLore]
            .into_iter()
            .zip(colours)
        {
            let c = theme.color(token);
            let got = (u32::from(c.red) << 16) | (u32::from(c.green) << 8) | u32::from(c.blue);
            assert_eq!(got, rgb, "{name:?} {token:?}");
            assert_eq!(c.alpha, 1.0);
        }
    }
}
