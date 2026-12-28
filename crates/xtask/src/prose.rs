//! Made-up English prose for the large test project: paragraphs, speech,
//! a little emphasis, now and then a heading, a quote, a list, a scene break
//! or a marker. All of it comes from a seeded generator, so the same seed
//! always gives the same text.

use crate::rng::Rng;

const NAMES: &[&str] = &[
    "Mara", "Tobin", "Elsa", "Corin", "Ysolde", "Bram", "Ilse", "Fenn", "Odile", "Hask", "Nell",
    "Ruan", "Sabe", "Wynn", "Ada", "Jory", "Liesl", "Quill", "Tamsin", "Varo",
];

const PLACES: &[&str] = &[
    "the harbour",
    "the old mill",
    "the north road",
    "the chapel",
    "the market",
    "the ferry",
    "the lighthouse",
    "the orchard",
    "the quarry",
    "the inn",
    "the bridge",
    "the archive",
    "the watchtower",
    "the salt flats",
    "the kitchen",
    "the stables",
    "the square",
];

const NOUNS: &[&str] = &[
    "lamp", "letter", "door", "window", "rope", "candle", "map", "ledger", "coat", "knife", "cup",
    "bell", "key", "stair", "wall", "shadow", "voice", "river", "boat", "wind", "rain", "fire",
    "table", "chair", "book", "page", "coin", "ring", "horse", "cart", "field", "hill", "stone",
    "tree", "branch", "bird", "dog", "child", "soldier", "priest", "clerk", "sailor", "widow",
    "stranger", "brother", "sister", "mother", "father", "captain", "gate", "tower", "wagon",
    "basket", "blanket", "bottle", "bread", "smoke", "ash", "dust", "salt", "glass", "mirror",
    "clock", "song", "silence", "promise", "secret", "rumour", "debt", "name", "road", "path",
];

const ADJECTIVES: &[&str] = &[
    "old", "cold", "quiet", "narrow", "heavy", "pale", "bright", "dark", "wet", "dry", "broken",
    "empty", "crowded", "small", "tall", "thin", "warm", "bitter", "sweet", "strange", "familiar",
    "careful", "tired", "restless", "grey", "golden", "crooked", "patient", "distant", "low",
    "sharp", "soft", "loud", "hollow", "rusted", "faded", "steady", "sudden", "slow", "late",
];

const VERBS: &[&str] = &[
    "opened",
    "closed",
    "carried",
    "lifted",
    "dropped",
    "watched",
    "followed",
    "held",
    "touched",
    "found",
    "lost",
    "turned",
    "pulled",
    "pushed",
    "crossed",
    "passed",
    "left",
    "kept",
    "hid",
    "counted",
    "folded",
    "studied",
    "mended",
    "noticed",
    "ignored",
    "remembered",
    "set down",
    "picked up",
    "put away",
    "looked at",
    "listened to",
    "waited for",
    "reached for",
];

const MOTIONS: &[&str] = &[
    "walked",
    "ran",
    "climbed",
    "waited",
    "stopped",
    "listened",
    "laughed",
    "sighed",
    "shivered",
    "hesitated",
    "knelt",
    "stood",
    "sat",
    "turned away",
    "looked back",
    "nodded",
    "frowned",
];

const TRAVELS: &[&str] = &[
    "walked",
    "ran",
    "went back",
    "hurried",
    "rode",
    "drove",
    "came",
    "crept",
    "turned back",
];

const ADVERBS: &[&str] = &[
    "slowly",
    "quickly",
    "quietly",
    "carefully",
    "again",
    "at last",
    "for a while",
    "once more",
    "without a word",
    "in the end",
    "almost at once",
    "before dawn",
    "after a moment",
];

const SAID: &[&str] = &[
    "said",
    "asked",
    "whispered",
    "answered",
    "muttered",
    "called",
    "replied",
    "told her",
    "told him",
];

const TODO_NOTES: &[&str] = &[
    "check the tide tables",
    "is this the same inn as before?",
    "name the ferryman",
    "too long, cut by half",
    "how many days since the fire?",
    "describe the weather",
    "move this to the next chapter",
    "who has the key now?",
];

const RETCON_NOTES: &[&str] = &[
    "she was left-handed all along",
    "the bridge burned in the spring, not the autumn",
    "make him the elder brother",
    "the letter was never sent",
    "the mill belongs to the widow",
];

/// One of `items`, chosen by `rng`.
fn pick<'a>(rng: &mut Rng, items: &[&'a str]) -> &'a str {
    items[rng.below(items.len())]
}

fn capitalise(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

/// A noun phrase such as `the cold lamp`, sometimes set in italics.
fn thing(rng: &mut Rng) -> String {
    let phrase = if rng.chance(2, 5) {
        format!("{} {}", pick(rng, ADJECTIVES), pick(rng, NOUNS))
    } else {
        pick(rng, NOUNS).to_owned()
    };
    let article = if rng.chance(1, 4) { "a" } else { "the" };
    let article = if article == "a" && phrase.starts_with(['a', 'e', 'i', 'o', 'u']) {
        "an"
    } else {
        article
    };
    if rng.chance(1, 40) {
        format!("{article} *{phrase}*")
    } else if rng.chance(1, 90) {
        format!("{article} **{phrase}**")
    } else {
        format!("{article} {phrase}")
    }
}

fn subject(rng: &mut Rng) -> String {
    match rng.below(4) {
        0 => thing(rng),
        1 => pick(rng, &["she", "he", "they"]).to_owned(),
        _ => pick(rng, NAMES).to_owned(),
    }
}

/// One sentence of narration, without its final stop.
fn clause(rng: &mut Rng) -> String {
    match rng.below(7) {
        0 => format!("{} {} {}", subject(rng), pick(rng, VERBS), thing(rng)),
        1 => format!(
            "{} {} to {}",
            subject(rng),
            pick(rng, TRAVELS),
            pick(rng, PLACES)
        ),
        2 => format!(
            "{} {} {}",
            subject(rng),
            pick(rng, MOTIONS),
            pick(rng, ADVERBS)
        ),
        3 => format!(
            "{} {} {} and {} {}",
            subject(rng),
            pick(rng, VERBS),
            thing(rng),
            pick(rng, VERBS),
            thing(rng)
        ),
        4 => format!(
            "at {} {} {} {}",
            pick(rng, PLACES),
            pick(rng, NAMES),
            pick(rng, VERBS),
            thing(rng)
        ),
        5 => format!(
            "{} was {} and {}",
            thing(rng),
            pick(rng, ADJECTIVES),
            pick(rng, ADJECTIVES)
        ),
        _ => format!(
            "nobody {} {}, not even {}",
            pick(rng, VERBS),
            thing(rng),
            pick(rng, NAMES)
        ),
    }
}

fn sentence(rng: &mut Rng) -> String {
    let mut text = capitalise(&clause(rng));
    if rng.chance(1, 5) {
        text.push_str(", ");
        text.push_str(&clause(rng));
    } else if rng.chance(1, 12) {
        text.push_str(" — ");
        text.push_str(&clause(rng));
    }
    text.push(if rng.chance(1, 15) { '?' } else { '.' });
    text
}

/// A marker with its note, or nothing.
fn marker(rng: &mut Rng) -> Option<String> {
    if rng.chance(1, 120) {
        Some(format!("[TODO: {}]", pick(rng, TODO_NOTES)))
    } else if rng.chance(1, 400) {
        Some(format!("[RETCON: {}]", pick(rng, RETCON_NOTES)))
    } else {
        None
    }
}

fn narration(rng: &mut Rng) -> String {
    let count = 2 + rng.below(6);
    let mut sentences: Vec<String> = (0..count).map(|_| sentence(rng)).collect();
    if let Some(marker) = marker(rng) {
        let at = rng.below(sentences.len() + 1);
        sentences.insert(at, marker);
    }
    sentences.join(" ")
}

/// A paragraph of speech: curly quotes, a speaker, now and then a line cut
/// short by a dash.
fn speech(rng: &mut Rng) -> String {
    let speaker = pick(rng, NAMES);
    let said = pick(rng, SAID);
    let first = capitalise(&clause(rng));
    match rng.below(5) {
        0 => format!("“{first},” {speaker} {said}. “{}”", sentence(rng)),
        1 => format!("“{first}—”"),
        2 => format!("{speaker} {said}, “{first}?”"),
        3 => format!(
            "“{first}.” {} “Don’t tell {}.”",
            sentence(rng),
            pick(rng, NAMES)
        ),
        _ => format!("“{first},” {speaker} {said}, “and that’s all I know.”"),
    }
}

fn list(rng: &mut Rng) -> String {
    let numbered = rng.chance(1, 3);
    let count = 2 + rng.below(4);
    (0..count)
        .map(|i| {
            let item = capitalise(&thing(rng));
            if numbered {
                format!("{}. {item}", i + 1)
            } else {
                format!("- {item}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// A scene's body of about `words` words, as Markdown blocks separated by
/// blank lines, ending with one line end.
pub fn body(rng: &mut Rng, words: usize) -> String {
    let mut blocks: Vec<String> = Vec::new();
    let mut written = 0;
    if rng.chance(1, 25) {
        blocks.push(format!("## {}", capitalise(&thing(rng))));
    }
    while written < words {
        let block = match rng.below(100) {
            0..=54 => narration(rng),
            55..=89 => speech(rng),
            90..=92 if !blocks.is_empty() => format!("> {}", sentence(rng)),
            93..=94 => list(rng),
            95 if written > 150 && written + 150 < words => "* * *".to_owned(),
            _ => narration(rng),
        };
        written += block.split_whitespace().count();
        blocks.push(block);
    }
    let mut text = blocks.join("\n\n");
    text.push('\n');
    text
}

/// A title of two to five words, such as `The Pale Letter`.
pub fn title(rng: &mut Rng) -> String {
    let noun = capitalise(pick(rng, NOUNS));
    match rng.below(6) {
        0 => format!("The {noun}"),
        1 => format!("The {} {noun}", capitalise(pick(rng, ADJECTIVES))),
        2 => format!("{}’s {noun}", pick(rng, NAMES)),
        3 => format!("{noun} and {}", capitalise(pick(rng, NOUNS))),
        4 => {
            let place = pick(rng, PLACES).strip_prefix("the ").unwrap_or_default();
            let words: Vec<String> = place.split(' ').map(capitalise).collect();
            format!("At the {}", words.join(" "))
        }
        _ => format!("What the {noun} Kept"),
    }
}
