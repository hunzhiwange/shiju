use regex::Regex;
use std::sync::LazyLock;

const ADJECTIVES: &[&str] = &[
    "brave", "calm", "clever", "cosmic", "crisp", "curious", "eager", "gentle", "glowing", "happy",
    "hidden", "jolly", "kind", "lucky", "mighty", "misty", "neon", "nimble", "playful", "proud",
    "quick", "quiet", "shiny", "silent", "stellar", "sunny", "swift", "tidy", "witty",
];

const NOUNS: &[&str] = &[
    "cabin", "cactus", "canyon", "circuit", "comet", "eagle", "engine", "falcon", "forest",
    "garden", "harbor", "island", "knight", "lagoon", "meadow", "moon", "mountain", "nebula",
    "orchid", "otter", "panda", "pixel", "planet", "river", "rocket", "sailor", "squid", "star",
    "tiger", "wizard", "wolf",
];

pub(super) fn random_name() -> String {
    use std::time::{SystemTime, UNIX_EPOCH};

    let seed =
        SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().subsec_nanos() as usize;
    let adj = ADJECTIVES[seed % ADJECTIVES.len()];
    let noun = NOUNS[(seed / 97) % NOUNS.len()];
    format!("{}-{}", adj, noun)
}

pub(super) fn slug(input: &str) -> String {
    static RE_NON: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^a-z0-9]+").unwrap());
    static RE_LEAD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^-+").unwrap());
    static RE_TRAIL: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"-+$").unwrap());

    let lower = input.trim().to_ascii_lowercase();
    let dashed = RE_NON.replace_all(&lower, "-").to_string();
    let dashed = RE_LEAD.replace_all(&dashed, "").to_string();
    RE_TRAIL.replace_all(&dashed, "").to_string()
}
