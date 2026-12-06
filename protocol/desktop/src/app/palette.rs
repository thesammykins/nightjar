//! The command palette over a stream: what it lists (the stream hotkeys' actions with their
//! chords as bound, then the chords it sends to the PC: the built-in ones and the saved
//! shortcuts), where it shows (by itself over the stream, or in the Control Center's frame, as
//! the Palette style setting says) and what running a row does: the same code its hotkey runs
//! (`Streaming::run_action`), or the Control Center's way of sending a shortcut. It draws through
//! `nightjar_desktop_ui::ui::command_palette`; Escape or B, and the palette's keys again, are
//! `menu_step`'s, as for the Control Center.

use nightjar_desktop_ui::glyphs::{Icon, Piece};
use nightjar_desktop_ui::ui::command_palette::{self as view, Entry, Group};
use nightjar_policy::palette::{KeyNames, Style};

use super::*;

/// What a row runs.
enum Run {
    Action(Action),
    Send(shortcuts::Shortcut),
}

fn icon(action: Action) -> Icon {
    match action {
        Action::StreamControls => Icon::Sliders,
        Action::Disconnect => Icon::Leave,
        Action::Capture => Icon::Keyboard,
        Action::MouseMode | Action::MouseModeLock => Icon::Mouse,
        Action::Overlay => Icon::Overlay,
        Action::SendClipboard => Icon::ClipboardUp,
        Action::FetchClipboard => Icon::ClipboardDown,
        Action::Fullscreen => Icon::Screen,
        Action::Minimize => Icon::Corner,
        _ => Icon::Help,
    }
}

/// A chord sent to the PC as key caps, in the PC's names whatever this device is.
fn pc_keys(keys: &[String]) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for cap in KeyNames::Pc.caps(keys) {
        if !pieces.is_empty() {
            pieces.push(Piece::Plus);
        }
        pieces.push(Piece::Key(cap));
    }
    pieces
}

/// The palette's rows and what each runs: the stream's actions (the palette itself left out, and
/// one that cannot run now), then the saved shortcuts and the built-in chords not saved again.
fn entries(s: &Streaming, saved: &shortcuts::Shortcuts) -> (Vec<Entry>, Vec<Run>) {
    let mut list = Vec::new();
    let mut runs = Vec::new();
    for bound in shortcuts::hotkeys() {
        let Some(action) = Action::from_hotkey(bound.id) else {
            continue;
        };
        if action == Action::StreamShortcuts || !s.offers(action) {
            continue;
        }
        let keys = bound
            .keys
            .as_ref()
            .map(|keys| glyphs::chord(shortcuts::Chord::of_keys(keys), false))
            .unwrap_or_default();
        list.push(Entry {
            id: format!("stream:{}", bound.id),
            icon: icon(action),
            label: tr(action.label()).to_owned(),
            keywords: bound
                .keys
                .as_ref()
                .map(|keys| KeyNames::Pc.text(keys))
                .unwrap_or_default(),
            state: s.action_state(action).map(str::to_owned),
            keys,
            group: Group::Stream,
        });
        runs.push(Run::Action(action));
    }
    let send = |list: &mut Vec<Entry>, runs: &mut Vec<Run>, shortcut: shortcuts::Shortcut| {
        list.push(Entry {
            id: format!("send:{}", shortcut.id),
            icon: Icon::Keyboard,
            label: shortcut.name.clone(),
            keywords: KeyNames::Pc.text(&shortcut.keys),
            state: None,
            keys: pc_keys(&shortcut.keys),
            group: Group::SendToPc,
        });
        runs.push(Run::Send(shortcut));
    };
    for shortcut in &saved.data {
        send(&mut list, &mut runs, shortcut.clone());
    }
    for built in nightjar_policy::shortcuts::built_ins(&saved.data) {
        let name = stream_menu::built_in_label(built.id).to_owned();
        let keys = built.keys.iter().map(|k| k.to_string()).collect();
        send(
            &mut list,
            &mut runs,
            shortcuts::Shortcut {
                id: built.id.into(),
                name,
                keys,
            },
        );
    }
    (list, runs)
}

/// One frame of the open palette, in the style the settings chose.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show(
    ctx: &egui::Context,
    window: *mut SDL_Window,
    s: &mut Streaming,
    overlay: &mut StreamOverlay,
    pads: &mut Gamepads,
    saved: &shortcuts::Shortcuts,
    title: &str,
) {
    if !overlay.palette.shown {
        overlay.palette.open();
    }
    let (list, runs) = entries(s, saved);
    let swap = pads.swap_face_buttons;
    // Escape or B: to the Control Center the palette was opened over, else to the stream.
    let back = if s.palette == Some(stream::Sheet::FromMenu) {
        tr("Back")
    } else {
        tr("Back to the stream")
    };
    let input = overlay.input;
    let (picked, leave) = match overlay.palette_style {
        Style::OverStream => {
            let shown = view::panel(ctx, &mut overlay.palette, &list, input, swap, back);
            (shown.picked, shown.scrim_clicked)
        }
        Style::ControlCenter => {
            let mut picked = None;
            let mut page = std::mem::take(&mut overlay.palette);
            control_center::show_page(
                ctx,
                s,
                overlay,
                pads,
                saved.data.len(),
                tr("Command palette"),
                title,
                |ui| {
                    picked = view::results(ui, &mut page, &list, input, swap, back, None);
                },
            );
            overlay.palette = page;
            (picked, false)
        }
    };
    if leave {
        s.close_palette(window, pads);
        overlay.sync_to_stream(s);
        return;
    }
    let Some(index) = picked else { return };
    overlay.palette.ran(&list[index].id);
    overlay.palette.shown = false;
    match &runs[index] {
        Run::Action(action) => s.run_from_palette(*action, window, pads),
        Run::Send(shortcut) => {
            s.palette = None;
            if s.menu_visible {
                s.toggle_menu(window, pads);
            }
            s.send_shortcut(shortcut);
        }
    }
    overlay.sync_to_stream(s);
}

/// Keeps the palette's state with the stream's: closed, the next opening starts afresh.
pub(crate) fn follow(s: &Streaming, overlay: &mut StreamOverlay) {
    if s.palette.is_none() || !s.menu_visible {
        overlay.palette.shown = false;
    }
}
