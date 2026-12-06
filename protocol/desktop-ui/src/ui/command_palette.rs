//! The command palette over a stream: a search field, the actions it finds in groups (Recent,
//! Stream, Send to the PC) as rows with their state and keys, and a line naming the keys that
//! move, run and leave. It draws by itself in the middle of the stream ([`panel`], a sheet from
//! the bottom in a window narrower than tall), or inside the Control Center's frame
//! ([`results`]). What it lists and what a row runs are the host's (desktop/src/app/palette.rs);
//! `nightjar_policy::palette` ranks the rows. Drawn only while open: closed, it costs nothing.

use egui::{
    Align, Color32, CornerRadius, Id, Key, Layout, Modifiers, Order, Pos2, Rect, Sense, Stroke,
    StrokeKind, Ui, UiBuilder, pos2, vec2,
};
use nightjar_policy::control_center::Placement;
use nightjar_policy::palette::{self, Candidate};

use super::control_center::{self as center};
use super::design_tokens as tokens;
use super::{glass, icons, paint_focus_ring};
use crate::glyphs::{self, Icon, Piece};
use crate::input_source::InputSource;
use crate::strings::{en, tr};
use crate::theme::{
    ACCENT_TEXT, ON_SURFACE, ON_SURFACE_VARIANT, obsidian_ruby as ob, radius, regular, semibold,
    shade, text,
};

/// Where an action belongs in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// Nightjar's own stream actions, the stream hotkeys'.
    Stream,
    /// Key chords sent to the PC: the built-in ones and the user's saved shortcuts.
    SendToPc,
}

/// One action the palette can run, in the language in use.
#[derive(Clone, Debug)]
pub struct Entry {
    /// Stable, for the recent list.
    pub id: String,
    pub icon: Icon,
    pub label: String,
    /// Other words it is found by, not shown.
    pub keywords: String,
    /// What it is now (On, Off, the mouse mode), shown quietly beside its keys.
    pub state: Option<String>,
    /// Its keys as caps; empty while its hotkey is off.
    pub keys: Vec<Piece>,
    pub group: Group,
}

/// What the palette keeps between frames, and the recent actions for the app's run.
#[derive(Clone, Debug, Default)]
pub struct State {
    pub query: String,
    /// The selected row's place among the rows shown.
    pub selected: usize,
    /// Recently run, most recent first, at most [`palette::RECENT`].
    pub recent: Vec<String>,
    /// Whether it was open last frame: an opening starts with an empty field, focused.
    pub shown: bool,
    focus: bool,
}

impl State {
    /// The palette opened: an empty field with the focus, the first row selected.
    pub fn open(&mut self) {
        self.query.clear();
        self.selected = 0;
        self.focus = true;
        self.shown = true;
    }

    /// `id` ran: it heads the recent list.
    pub fn ran(&mut self, id: &str) {
        self.recent = palette::remember(&self.recent, id);
    }
}

/// The panel's width over a wide window.
pub const WIDTH: f32 = 560.0;
/// How far down the window the panel starts.
const TOP: f32 = 0.12;
const RADIUS: f32 = tokens::RADIUS_GROUP;
const PAD: f32 = 12.0;
const FIELD: f32 = 44.0;
const ROW: f32 = 44.0;
const TILE: f32 = 30.0;
const HEADER: f32 = 30.0;
const FOOTER: f32 = 36.0;
/// Between rows, headers, the field and the footer.
const GAP: f32 = 2.0;
/// Rows PageUp and PageDown move.
const PAGE: usize = 6;

fn group_name(group: Group) -> &'static str {
    match group {
        Group::Stream => en("Stream"),
        Group::SendToPc => en("Send to the PC"),
    }
}

/// The rows a query shows, in order, each with the heading it starts: with no query the recent
/// ones first, then each group in the host's order; with one, each group's matches best first.
fn rows(state: &State, entries: &[Entry]) -> Vec<(Option<&'static str>, usize)> {
    let candidates: Vec<Candidate> = entries
        .iter()
        .map(|e| Candidate {
            id: e.id.clone(),
            label: e.label.clone(),
            keywords: e.keywords.clone(),
        })
        .collect();
    let order = palette::rank(&state.query, &candidates, &state.recent);
    let recent = if state.query.trim().is_empty() {
        let mut found: Vec<&String> = state
            .recent
            .iter()
            .take(palette::RECENT)
            .filter(|id| entries.iter().any(|e| &e.id == *id))
            .collect();
        found.dedup();
        found.len()
    } else {
        0
    };
    let mut out: Vec<(Option<&'static str>, usize)> = order
        .iter()
        .take(recent)
        .enumerate()
        .map(|(place, &i)| ((place == 0).then_some(en("Recent")), i))
        .collect();
    for group in [Group::Stream, Group::SendToPc] {
        let mut first = true;
        for &i in order
            .iter()
            .skip(recent)
            .filter(|&&i| entries[i].group == group)
        {
            out.push((std::mem::take(&mut first).then_some(group_name(group)), i));
        }
    }
    out
}

/// The line under the rows: the keys or buttons that move, run and leave (`back`, what Escape or
/// B returns to).
fn footer(input: InputSource, swap: bool, back: &str) -> Vec<Piece> {
    let source = if input == InputSource::None {
        InputSource::Keyboard
    } else {
        input
    };
    let mut pieces = if matches!(source, InputSource::Pad(_)) {
        vec![Piece::DPad]
    } else {
        vec![Piece::Key("↑".to_owned()), Piece::Key("↓".to_owned())]
    };
    let dot = || Piece::Word("·".to_owned());
    pieces.push(Piece::Word(tr("Move").to_owned()));
    pieces.push(dot());
    pieces.extend(source.go(swap));
    pieces.push(Piece::Word(tr("Run").to_owned()));
    pieces.push(dot());
    pieces.extend(source.back(swap));
    pieces.push(Piece::Word(back.to_owned()));
    pieces
}

/// The height the field, the rows and the footer take, for a panel that fits them.
fn content_height(state: &State, entries: &[Entry]) -> f32 {
    let shown = rows(state, entries);
    let headers = shown.iter().filter(|(h, _)| h.is_some()).count() as f32;
    let list = if shown.is_empty() {
        ROW
    } else {
        shown.len() as f32 * ROW + headers * HEADER
    };
    let items = shown.len().max(1) as f32 + headers + 3.0;
    FIELD + PAD + list + PAD + FOOTER + items * GAP
}

/// The search field, the rows the query finds and the footer, at the width of `ui`. Arrows,
/// PageUp and PageDown move the selection (the D-pad arrives as arrows), Enter runs it (A
/// arrives as Enter); the pointer selects what it moves over and runs what it clicks. `list`
/// caps the rows' height and scrolls them; None leaves scrolling to the page around them.
/// Returns the entry to run.
pub fn results(
    ui: &mut Ui,
    state: &mut State,
    entries: &[Entry],
    input: InputSource,
    swap: bool,
    back: &str,
    list: Option<f32>,
) -> Option<usize> {
    ui.spacing_mut().item_spacing.y = GAP;
    let shown = rows(state, entries);
    let (up, down, page_up, page_down, enter) = ui.ctx().input_mut(|i| {
        (
            i.consume_key(Modifiers::NONE, Key::ArrowUp),
            i.consume_key(Modifiers::NONE, Key::ArrowDown),
            i.consume_key(Modifiers::NONE, Key::PageUp),
            i.consume_key(Modifiers::NONE, Key::PageDown),
            i.consume_key(Modifiers::NONE, Key::Enter),
        )
    });
    let last = shown.len().saturating_sub(1);
    let before = state.selected;
    if up {
        state.selected = state.selected.saturating_sub(1);
    }
    if down {
        state.selected = (state.selected + 1).min(last);
    }
    if page_up {
        state.selected = state.selected.saturating_sub(PAGE);
    }
    if page_down {
        state.selected = (state.selected + PAGE).min(last);
    }
    state.selected = state.selected.min(last);
    let moved = state.selected != before;
    let mut picked = enter
        .then(|| shown.get(state.selected).map(|(_, i)| *i))
        .flatten();

    if search_field(ui, state) {
        state.selected = 0;
    }
    ui.add_space(PAD);
    let mut draw_rows = |ui: &mut Ui| {
        if shown.is_empty() {
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::hover());
            ui.painter().text(
                pos2(rect.left() + PAD, rect.center().y),
                egui::Align2::LEFT_CENTER,
                tr("No actions match."),
                regular(text::BODY),
                *ON_SURFACE_VARIANT,
            );
        }
        for (place, (heading, index)) in shown.iter().enumerate() {
            if let Some(heading) = heading {
                let (rect, _) =
                    ui.allocate_exact_size(vec2(ui.available_width(), HEADER), Sense::hover());
                ui.painter().text(
                    pos2(rect.left() + PAD, rect.bottom() - 6.0),
                    egui::Align2::LEFT_BOTTOM,
                    tr(heading),
                    semibold(12.0),
                    *ON_SURFACE_VARIANT,
                );
            }
            let response = row(ui, &entries[*index], place == state.selected);
            if response.hovered() && ui.input(|i| i.pointer.delta() != egui::Vec2::ZERO) {
                state.selected = place;
            }
            if moved && place == state.selected {
                response.scroll_to_me(None);
            }
            if response.clicked() {
                picked = Some(*index);
            }
        }
    };
    match list {
        Some(height) => {
            egui::ScrollArea::vertical()
                .id_salt("command-palette-rows")
                .max_height(height.max(ROW))
                .auto_shrink([false, true])
                .show(ui, |ui| draw_rows(ui));
        }
        None => draw_rows(ui),
    }
    ui.add_space(PAD);
    let pieces = footer(input, swap, back);
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), FOOTER), Sense::hover());
    glyphs::paint(ui, pos2(rect.left() + PAD, rect.center().y), &pieces);
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Label, true, glyphs::spoken(&pieces))
    });
    picked
}

/// The field the query is typed in; true when the query changed.
fn search_field(ui: &mut Ui, state: &mut State) -> bool {
    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), FIELD), Sense::hover());
    let r = (FIELD / 2.0).min(radius::CONTROL as f32);
    ui.painter().rect_filled(
        rect,
        CornerRadius::same(r as u8),
        shade::TINT_CONTROL_FILL.get(),
    );
    let icon = Rect::from_center_size(
        pos2(rect.left() + PAD + 9.0, rect.center().y),
        vec2(18.0, 18.0),
    );
    icons::paint(ui.painter(), icons::Icon::Search, icon, *ON_SURFACE_VARIANT);
    let field = Rect::from_min_max(
        pos2(icon.right() + 10.0, rect.top()),
        pos2(rect.right() - PAD, rect.bottom()),
    );
    let hint = egui::RichText::new(tr("Search actions"))
        .font(regular(text::BODY))
        .color(*ON_SURFACE_VARIANT);
    let edit = egui::TextEdit::singleline(&mut state.query)
        .id(Id::unique("command-palette-field"))
        .frame(egui::Frame::NONE)
        .hint_text(hint)
        .font(regular(text::BODY))
        .text_color(*ON_SURFACE)
        .margin(egui::Margin::ZERO)
        .align(egui::Align2::LEFT_CENTER)
        // Up and Down move the selection: the field keeps the focus instead of passing it on.
        .event_filter(egui::EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..Default::default()
        })
        .min_size(field.size())
        .desired_width(field.width());
    let response = ui.put(field, edit);
    if std::mem::take(&mut state.focus) {
        response.request_focus();
    }
    if response.has_focus() {
        paint_focus_ring(ui.painter(), rect, r as u8);
    }
    response.changed()
}

/// One action: its icon in a round tile, its label, its state and its keys at the right. The
/// selected row takes the ruby tint.
fn row(ui: &mut Ui, entry: &Entry, selected: bool) -> egui::Response {
    // Not a focus stop: the field keeps the focus, so typing always reaches it, and the selection
    // is the palette's own.
    let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), ROW), Sense::CLICK);
    let painter = ui.painter();
    let corner = CornerRadius::same(radius::CONTROL);
    if selected {
        painter.rect_filled(rect, corner, shade::TINT_SELECTED_FILL.get());
        painter.rect_stroke(
            rect,
            corner,
            Stroke::new(1.0, shade::TINT_SELECTED_RIM_TOP.get()),
            StrokeKind::Inside,
        );
    } else if response.hovered() {
        painter.rect_filled(rect, corner, shade::TINT_CONTROL_FILL.get());
    }
    let ink = if selected { *ACCENT_TEXT } else { *ON_SURFACE };
    let tile = Rect::from_center_size(
        pos2(rect.left() + PAD / 2.0 + TILE / 2.0, rect.center().y),
        vec2(TILE, TILE),
    );
    painter.circle_filled(tile.center(), TILE / 2.0, shade::TINT_CONTROL_FILL.get());
    glyphs::icon(
        painter,
        Rect::from_center_size(tile.center(), vec2(16.0, 16.0)),
        entry.icon,
        if selected {
            *ACCENT_TEXT
        } else {
            *ON_SURFACE_VARIANT
        },
    );
    let keys_w = if entry.keys.is_empty() {
        0.0
    } else {
        glyphs::width(ui, &entry.keys)
    };
    let keys_left = rect.right() - PAD - keys_w;
    let state = entry
        .state
        .as_ref()
        .map(|s| painter.layout_no_wrap(s.clone(), regular(text::CAPTION), *ON_SURFACE_VARIANT));
    let state_w = state.as_ref().map_or(0.0, |g| g.size().x + PAD);
    let label_x = tile.right() + PAD;
    let label_w = (keys_left - state_w - PAD - label_x).max(40.0);
    let mut job =
        egui::text::LayoutJob::simple_singleline(entry.label.clone(), regular(text::BODY), ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(label_w);
    let label = painter.layout_job(job);
    painter.galley(
        pos2(label_x, rect.center().y - label.size().y / 2.0),
        label,
        ink,
    );
    if let Some(g) = state {
        let x = keys_left - (if keys_w > 0.0 { PAD } else { 0.0 }) - g.size().x;
        painter.galley(
            pos2(x, rect.center().y - g.size().y / 2.0),
            g,
            *ON_SURFACE_VARIANT,
        );
    }
    if !entry.keys.is_empty() {
        glyphs::paint(ui, pos2(keys_left, rect.center().y), &entry.keys);
    }
    let mut spoken = entry.label.clone();
    if let Some(s) = &entry.state {
        spoken = format!("{spoken}, {s}");
    }
    if !entry.keys.is_empty() {
        spoken = format!("{spoken}, {}", glyphs::spoken(&entry.keys));
    }
    response
        .widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &spoken));
    response
}

/// What the user did with the panel this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// The entry to run.
    pub picked: Option<usize>,
    /// A click on the stream beside the panel: back as Escape goes.
    pub scrim_clicked: bool,
}

/// The palette by itself over the stream: centred near the top of a wide window, in the Control
/// Center's Smoked Obsidian, or a sheet from the bottom where the Control Center would be one.
pub fn panel(
    ctx: &egui::Context,
    state: &mut State,
    entries: &[Entry],
    input: InputSource,
    swap: bool,
    back: &str,
) -> Shown {
    let screen = ctx.content_rect();
    let sheet = center::geometry(screen);
    let bottom_sheet = sheet.placement == Placement::Sheet;
    let rect = if bottom_sheet {
        sheet.panel
    } else {
        let width = WIDTH.min(screen.width() - 2.0 * center::MARGIN);
        let top = screen.top() + (screen.height() * TOP).round();
        let height = (content_height(state, entries) + 2.0 * PAD)
            .min(screen.bottom() - center::MARGIN - top);
        Rect::from_min_size(
            pos2(screen.center().x - width / 2.0, top),
            vec2(width, height),
        )
    };
    let mut shown = Shown::default();
    egui::Area::new(Id::unique("command-palette"))
        .order(Order::Middle)
        .fixed_pos(screen.min)
        .constrain(false)
        .fade_in(false)
        .show(ctx, |ui| {
            ui.set_clip_rect(screen);
            ui.painter().rect_filled(screen, 0, ob::DRAWER_SCRIM);
            shown.scrim_clicked = ui
                .interact(screen, Id::unique("command-palette-scrim"), Sense::click())
                .clicked();
            // The panel itself takes its clicks, so only the stream beside it goes back.
            ui.interact(rect, Id::unique("command-palette-panel"), Sense::click());
            paint_panel(ui, rect, bottom_sheet);
            let inner = rect.shrink(PAD);
            let mut child = ui.new_child(
                UiBuilder::new()
                    .max_rect(inner)
                    .layout(Layout::top_down(Align::Min)),
            );
            let list = inner.height() - FIELD - 2.0 * PAD - FOOTER - 3.0 * GAP;
            shown.picked = results(&mut child, state, entries, input, swap, back, Some(list));
        });
    shown
}

fn paint_panel(ui: &Ui, rect: Rect, bottom_sheet: bool) {
    let high = crate::theme::high_contrast();
    let fill = if high {
        ob::GLASS_SOLID_FILL
    } else {
        ob::DRAWER_PANEL_FILL
    };
    let (width, rim): (f32, Color32) = if high {
        (2.0, ob::GLASS_SOLID_RIM)
    } else {
        (1.0, ob::DRAWER_PANEL_RIM)
    };
    let r = RADIUS as u8;
    let (corners, outer) = if bottom_sheet {
        (
            CornerRadius {
                nw: r,
                ne: r,
                sw: 0,
                se: 0,
            },
            rect.with_max_y(rect.bottom() + RADIUS),
        )
    } else {
        (CornerRadius::same(r), rect)
    };
    ui.painter().rect_filled(rect, corners, fill);
    let mut shapes = Vec::new();
    glass::rim(&mut shapes, ui.ctx(), outer, RADIUS, width, &|_: Pos2| rim);
    ui.painter().extend(shapes);
}
