//! The launcher search's Actions: under the games it finds, the launcher's own actions that have
//! keys (Help, Add a PC, Settings, the zoom, full screen, a screenshot), ranked for the query by
//! `nightjar_policy::palette::rank`, each with its keys. Running one does what its keys do; full
//! screen and the screenshot are the app's, through `Command::RunAction`.

use nightjar_policy::palette::{self, Candidate};

use super::*;
use crate::glyphs::Icon as Glyph;
use crate::menu_style;
use crate::shortcuts::{Action, Chord, KEYS};

/// The actions the search finds, in the Help page's order: the ones that run something.
const RUNNABLE: [Action; 8] = [
    Action::Help,
    Action::AddPc,
    Action::OpenSettings,
    Action::ZoomIn,
    Action::ZoomOut,
    Action::ZoomReset,
    Action::Fullscreen,
    Action::Screenshot,
];

fn glyph(action: Action) -> Glyph {
    match action {
        Action::Help => Glyph::Help,
        Action::AddPc => Glyph::Plus,
        Action::OpenSettings => Glyph::Sliders,
        Action::ZoomIn | Action::ZoomOut | Action::ZoomReset => Glyph::Gauge,
        Action::Fullscreen => Glyph::Screen,
        _ => Glyph::Image,
    }
}

/// An action's first chord, where it has one in the launcher.
fn chord(action: Action) -> Option<Chord> {
    KEYS.iter()
        .find(|b| b.action == action)
        .and_then(|b| b.chords.first().copied())
}

impl Launcher {
    /// The Actions group under the games, for a search with words; nothing without them or
    /// without a match. `lead`: no game matched, so the first action takes the focus the
    /// results get (Enter or Down from the field).
    pub(super) fn search_actions(&mut self, ui: &mut Ui, lead: bool, commands: &mut Vec<Command>) {
        if !self.search_open || self.library_query.trim().is_empty() {
            return;
        }
        let candidates: Vec<Candidate> = RUNNABLE
            .iter()
            .map(|action| Candidate {
                id: format!("{action:?}"),
                label: tr(action.label()).to_owned(),
                keywords: action.label().to_owned(),
            })
            .collect();
        let found = palette::rank(&self.library_query, &candidates, &[]);
        if found.is_empty() {
            return;
        }
        menu_style::caption(ui, tr("Actions"));
        let mut picked = None;
        menu_style::group(ui, |ui| {
            for (place, index) in found.into_iter().enumerate() {
                let action = RUNNABLE[index];
                let keys = chord(action).map(Chord::text);
                let row = menu_style::action_keys(
                    ui,
                    glyph(action),
                    &candidates[index].label,
                    keys.as_deref(),
                );
                self.focus_item(
                    &row,
                    &format!("search-action-{action:?}"),
                    lead && place == 0,
                );
                if row.clicked() {
                    picked = Some(action);
                }
            }
        });
        if let Some(action) = picked {
            self.run_search_action(ui.ctx(), action, commands);
        }
    }

    /// Does what the action's keys do in the launcher.
    fn run_search_action(
        &mut self,
        ctx: &egui::Context,
        action: Action,
        commands: &mut Vec<Command>,
    ) {
        match action {
            Action::Help => self.open_help(commands),
            Action::AddPc => {
                if self.screen != Screen::Hosts {
                    self.switch(Screen::Hosts);
                }
                self.add_host_dialog();
            }
            Action::OpenSettings => {
                commands.extend(self.screen.save_command());
                self.open_settings();
            }
            Action::ZoomIn | Action::ZoomOut | Action::ZoomReset => {
                let step = match action {
                    Action::ZoomIn => 1,
                    Action::ZoomOut => -1,
                    _ => 0,
                };
                if self.zoom_step(ctx, step) {
                    commands.push(Command::SaveSettings);
                }
            }
            other => commands.push(Command::RunAction(other)),
        }
    }
}
