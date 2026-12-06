//! The command palette both clients open over a stream (the `help` stream hotkey,
//! Ctrl+Alt+Shift+H by default; Ctrl+K, or ⌘K on a Mac; the Android menu button swiped up or
//! held, a four-finger tap set to it, or Back held on a TV) and the desktop launcher's search
//! (Ctrl+K or ⌘K), which finds games and the launcher's actions together.
//!
//! Each client lists its own actions with its own words; this module decides what the palette
//! shows for a query ([`rank`]), when Ctrl+K or ⌘K opens it ([`k_opens`]) and how a chord's keys
//! are named on the system it runs on ([`KeyNames`]). Android asks through
//! [`crate::stream_menu::json`].

use serde::{Deserialize, Serialize};

use crate::shortcuts;

/// How the keys of a chord are named. Windows, Linux, ChromeOS and Android name them as their
/// keyboards print them (Ctrl, Alt); a Mac's keyboard prints Control and Option, and its menus
/// draw ⌃ and ⌥. Keys Nightjar sends to the PC keep their Windows names everywhere: the PC is
/// Windows, whatever the device is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyNames {
    #[default]
    Pc,
    /// Control, Option, Shift, Command.
    MacWords,
    /// ⌃ ⌥ ⇧ ⌘, written together as Mac menus do: ⌃⌥⇧Q.
    MacSymbols,
}

impl KeyNames {
    /// What this device calls its keys: the Mac's words or symbols on macOS (`symbols` is the
    /// Mac's key names setting), the PC's names elsewhere.
    pub fn of(macos: bool, symbols: bool) -> Self {
        match (macos, symbols) {
            (false, _) => Self::Pc,
            (true, false) => Self::MacWords,
            (true, true) => Self::MacSymbols,
        }
    }

    /// The keys of a chord as each key cap reads, in English (each client translates the words).
    /// `command` is the launcher's platform key (Command on a Mac, Ctrl elsewhere); a stream
    /// hotkey's Ctrl is the Control key on a Mac too. With symbols the whole chord is one cap.
    pub fn caps(self, keys: &[String]) -> Vec<String> {
        let (modifiers, others): (Vec<&String>, Vec<&String>) = keys.iter().partition(|key| is_modifier_name(key));
        let ordered: Vec<&String> = modifiers.into_iter().chain(others).collect();
        match self {
            Self::Pc => ordered.iter().map(|key| pc_label(key)).collect(),
            Self::MacWords => ordered.iter().map(|key| mac_word(key).map_or_else(|| pc_label(key), str::to_string)).collect(),
            Self::MacSymbols => vec![ordered.iter().map(|key| mac_symbol(key).map_or_else(|| pc_label(key), str::to_string)).collect()],
        }
    }

    /// A chord as text: `Ctrl+Alt+Shift+Q`, `Control+Option+Shift+Q` or `⌃⌥⇧Q`.
    pub fn text(self, keys: &[String]) -> String {
        self.caps(keys).join("+")
    }
}

/// The launcher's command key, as the palette's key names take it (Ctrl on a PC, ⌘ on a Mac).
pub const COMMAND: &str = "COMMAND";

fn is_modifier_name(name: &str) -> bool {
    name.eq_ignore_ascii_case(COMMAND) || shortcuts::is_modifier(name)
}

fn pc_label(name: &str) -> String {
    if name.eq_ignore_ascii_case(COMMAND) { "Ctrl".to_string() } else { shortcuts::key_label(name) }
}

fn mac_word(name: &str) -> Option<&'static str> {
    Some(match shortcuts::key_code(name) {
        _ if name.eq_ignore_ascii_case(COMMAND) => "Command",
        Some(0xA2 | 0xA3) => "Control",
        Some(0xA4 | 0xA5) => "Option",
        _ => return None,
    })
}

fn mac_symbol(name: &str) -> Option<&'static str> {
    Some(match shortcuts::key_code(name) {
        _ if name.eq_ignore_ascii_case(COMMAND) => "⌘",
        Some(0xA2 | 0xA3) => "⌃",
        Some(0xA4 | 0xA5) => "⌥",
        Some(0xA0 | 0xA1) => "⇧",
        Some(0x09) => "⇥",
        Some(0x1B) => "⎋",
        Some(0x0D) => "↩",
        Some(0x08) => "⌫",
        Some(0x2E) => "⌦",
        _ => return None,
    })
}

/// Whether Ctrl+K or ⌘K opens the palette in a stream. On a Mac, ⌘K always does: Command reaches
/// the PC only with Send system keys on, as the Windows key, and Win+K is rarely wanted there.
/// Elsewhere Ctrl+K opens it while `ctrl_k_palette` is on (the default); turned off, Ctrl+K goes
/// to the PC, where browsers, chat apps and editors use it. `command` and `ctrl` are the keys held
/// with K, and nothing else may be held.
pub fn k_opens(macos: bool, ctrl_k_palette: bool, command: bool, ctrl: bool) -> bool {
    if macos { command && !ctrl } else { ctrl && !command && ctrl_k_palette }
}

/// One thing the palette can list, in the client's own words.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub struct Candidate {
    /// Stable, for the recent list.
    pub id: String,
    pub label: String,
    /// Other words it is found by (another name, what it is about), not shown.
    #[serde(default)]
    pub keywords: String,
}

/// How many recently run actions the palette remembers and lists first with no query.
pub const RECENT: usize = 3;

/// How well a candidate matches the query's words, best first, or `None`: the whole label, its
/// start, a word of it starting with the first word, the words anywhere in it, then words that
/// only start a word of its keywords. Matching ignores case.
fn score(candidate: &Candidate, words: &[String]) -> Option<u8> {
    let label = candidate.label.to_lowercase();
    let keywords = candidate.keywords.to_lowercase();
    let in_label = |word: &String| label.contains(word.as_str());
    let starts_word = |text: &str, word: &str| text.split(|c: char| !c.is_alphanumeric()).any(|part| part.starts_with(word));
    if !words.iter().all(|word| in_label(word) || starts_word(&keywords, word)) {
        return None;
    }
    let whole = words.join(" ");
    Some(if label == whole {
        0
    } else if label.starts_with(&whole) {
        1
    } else if words.iter().all(in_label) && starts_word(&label, &words[0]) {
        2
    } else if words.iter().all(in_label) {
        3
    } else {
        4
    })
}

/// The candidates a query finds, by their place in `candidates`, best first; ties keep the order
/// the client listed them in. With no query: the recently run ones (`recent`, most recent first,
/// at most [`RECENT`]) first, then the rest in the client's order.
pub fn rank(query: &str, candidates: &[Candidate], recent: &[String]) -> Vec<usize> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    if words.is_empty() {
        let first: Vec<usize> = recent
            .iter()
            .take(RECENT)
            .filter_map(|id| candidates.iter().position(|c| &c.id == id))
            .collect();
        return first.iter().copied().chain((0..candidates.len()).filter(|i| !first.contains(i))).collect();
    }
    let mut found: Vec<(u8, usize)> = candidates.iter().enumerate().filter_map(|(i, c)| score(c, &words).map(|s| (s, i))).collect();
    found.sort();
    found.into_iter().map(|(_, i)| i).collect()
}

/// The recent list after `id` ran: it first, without an earlier entry for it, at most [`RECENT`].
pub fn remember(recent: &[String], id: &str) -> Vec<String> {
    std::iter::once(id.to_string()).chain(recent.iter().filter(|r| *r != id).cloned()).take(RECENT).collect()
}

/// Where the stream palette shows: over the stream, centred (a sheet from the bottom on a phone
/// held upright), or as the Control Center with its search field focused.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    ControlCenter,
    /// Also what an unknown saved value reads as; keep it last: serde wants the catch-all there.
    #[default]
    #[serde(other)]
    OverStream,
}

impl Style {
    /// The saved value, as both clients store it.
    pub fn parse(text: &str) -> Self {
        if text.trim() == "control_center" { Self::ControlCenter } else { Self::OverStream }
    }
}

/// How long Back is held on a TV remote to open the palette instead of the Control Center.
pub const BACK_HOLD_MS: u64 = 600;

/// How far the Android menu button is dragged up, in dp, to open the palette instead of the
/// Control Center, and how long it is held still for the same.
pub const MENU_BUTTON_SWIPE_DP: f32 = 48.0;
pub const MENU_BUTTON_HOLD_MS: u64 = 500;
