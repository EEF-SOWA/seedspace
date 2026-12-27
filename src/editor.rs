use crate::{DiceRanges, Division, SeedspaceParams};
use nih_plug::prelude::*;
use nih_plug_egui::create_egui_editor;
use nih_plug_egui::egui::{
    self, pos2, vec2, Align2, Color32, FontFamily, FontId, Id, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Ui,
};
use seedspace_dsp::{SpaceDna, LINES};
use std::f32::consts::{PI, TAU};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

#[cfg(test)]
mod snapshot;

const BG: Color32 = Color32::from_rgb(0x0e, 0x10, 0x14);
const PANEL: Color32 = Color32::from_rgb(0x17, 0x1a, 0x21);
const CONTROL: Color32 = Color32::from_rgb(0x21, 0x25, 0x2e);
const EDGE: Color32 = Color32::from_rgb(0x34, 0x3a, 0x47);
const TEXT: Color32 = Color32::from_rgb(0xe2, 0xe6, 0xee);
const TEXT_DIM: Color32 = Color32::from_rgb(0x98, 0xa1, 0xb0);
const ACCENT: Color32 = Color32::from_rgb(0x5f, 0xd3, 0xb0);
// Amber always means Dice: the button, the range rings and the locks
const RANGE: Color32 = Color32::from_rgb(0xe0, 0xa8, 0x5a);
const RANGE_IDLE: Color32 = Color32::from_rgb(0x8f, 0x70, 0x44);
const RANGE_LOCKED: Color32 = Color32::from_rgb(0x46, 0x40, 0x38);
const PRISM: Color32 = Color32::from_rgb(0xb4, 0x8c, 0xff);
const REVERSE: Color32 = Color32::from_rgb(0xff, 0x6f, 0x91);
const FREEZE: Color32 = Color32::from_rgb(0x7f, 0xc8, 0xff);
// Space Map line colors: lightly damped (long, bright) to heavily damped (short, dark)
const LINE_BRIGHT: Color32 = Color32::from_rgb(0xf6, 0xe2, 0x86);
const LINE_MID: Color32 = Color32::from_rgb(0x9c, 0xc6, 0xc4);
const LINE_DARK: Color32 = Color32::from_rgb(0x50, 0x78, 0xc4);

// Type scale
const CAPTION: f32 = 10.5;
const LABEL: f32 = 11.5;
const BODY: f32 = 13.0;
const VALUE: f32 = 20.0;
const TITLE: f32 = 24.0;

/// One knob size: radii around the dial center, and offsets from the top of its cell.
struct Dial {
    cap: f32,
    arc: f32,
    dice: f32,
    handle: f32,
    /// Side of the square that grabs a dice handle or the lock.
    grab: f32,
    label_y: f32,
    center_y: f32,
    lock_y: f32,
    value_y: f32,
    label: f32,
    value: f32,
}

const HERO: Dial = Dial {
    cap: 26.0,
    arc: 32.0,
    dice: 41.0,
    handle: 4.0,
    grab: 24.0,
    label_y: 14.0,
    center_y: 70.0,
    lock_y: 108.0,
    value_y: 133.0,
    label: BODY,
    value: VALUE,
};
const SMALL: Dial = Dial {
    cap: 14.0,
    arc: 19.0,
    dice: 26.0,
    handle: 3.0,
    grab: 18.0,
    label_y: 32.0,
    center_y: 70.0,
    lock_y: 96.0,
    value_y: 115.0,
    label: LABEL,
    value: BODY,
};

const KNOB_START: f32 = 0.75 * PI;
const KNOB_SWEEP: f32 = 1.5 * PI;
const HINT: &str = "Drag ↕ or arrow keys · Shift = fine · Double-click = reset\nAmber handles = dice range";

pub(crate) fn create(params: Arc<SeedspaceParams>) -> Option<Box<dyn Editor>> {
    create_egui_editor(
        params.editor_state.clone(),
        (),
        |ctx, _| setup_style(ctx),
        move |ctx, setter, _| show(ctx, &params, setter),
    )
}

fn setup_style(ctx: &egui::Context) {
    let mut visuals = egui::Visuals::dark();
    visuals.panel_fill = BG;
    visuals.override_text_color = Some(TEXT);
    let radius = egui::CornerRadius::same(4);
    visuals.window_fill = PANEL;
    visuals.window_stroke = Stroke::new(1.0_f32, EDGE);
    visuals.selection.bg_fill = EDGE;
    visuals.selection.stroke = Stroke::new(1.0_f32, TEXT);
    let w = &mut visuals.widgets;
    // egui draws a focused widget as active, so its outline is also the focus ring
    for (state, fill, edge) in [
        (&mut w.inactive, CONTROL, EDGE),
        (&mut w.hovered, CONTROL, TEXT_DIM),
        (&mut w.active, CONTROL, TEXT),
        (&mut w.open, CONTROL, TEXT_DIM),
    ] {
        state.bg_fill = fill;
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1.0_f32, edge);
        state.fg_stroke = Stroke::new(1.0_f32, TEXT);
        state.corner_radius = radius;
        state.expansion = 0.0;
    }
    ctx.set_visuals(visuals);
    ctx.style_mut(|s| {
        s.spacing.button_padding = vec2(12.0, 9.0);
        s.spacing.item_spacing = vec2(8.0, 0.0);
        s.text_styles
            .insert(egui::TextStyle::Button, FontId::proportional(BODY));
        s.text_styles
            .insert(egui::TextStyle::Body, FontId::proportional(BODY));
    });
    // egui's default proportional font is a Light weight that reads poorly at small sizes
    let mut fonts = egui::FontDefinitions::default();
    for (name, bytes) in [
        (
            "noto",
            &include_bytes!("../assets/fonts/NotoSans-Regular.ttf")[..],
        ),
        (
            "noto-bold",
            &include_bytes!("../assets/fonts/NotoSans-Bold.ttf")[..],
        ),
    ] {
        fonts
            .font_data
            .insert(name.into(), Arc::new(egui::FontData::from_static(bytes)));
    }
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "noto".into());
    let fallback = fonts.families[&FontFamily::Proportional].clone();
    fonts.families.insert(
        FontFamily::Name("bold".into()),
        [vec!["noto-bold".into()], fallback].concat(),
    );
    ctx.set_fonts(fonts);
}

fn show(ctx: &egui::Context, p: &SeedspaceParams, setter: &ParamSetter) {
    egui::CentralPanel::default()
        .frame(egui::Frame::default().fill(BG).inner_margin(0))
        .show(ctx, |ui| draw(ui, p, setter));
}

fn draw(ui: &mut Ui, p: &SeedspaceParams, setter: &ParamSetter) {
    let o = ui.max_rect().min;
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(o + vec2(x, y), vec2(w, h));
    let painter = ui.painter().clone();

    // Header
    painter.line_segment(
        [o + vec2(0.0, 56.0), o + vec2(ui.max_rect().width(), 56.0)],
        Stroke::new(1.0_f32, EDGE),
    );
    painter.text(
        o + vec2(16.0, 28.0),
        Align2::LEFT_CENTER,
        "SEEDSPACE",
        bold(VALUE),
        TEXT,
    );
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(at(292.0, 10.0, 200.0, 36.0)));
    egui::ComboBox::from_id_salt("preset")
        .width(200.0)
        .height(424.0)
        .selected_text("Presets")
        .show_ui(&mut child, |ui| {
            for (i, (name, _)) in PRESETS.iter().enumerate() {
                if ui.selectable_label(false, *name).clicked() {
                    load_preset(p, setter, i);
                }
            }
        });
    let freeze = p.freeze.value();
    if button(ui, at(736.0, 10.0, 108.0, 36.0), "freeze", "FREEZE", freeze, FREEZE)
        .on_hover_text("Holds the tail and shuts the input out")
        .clicked()
    {
        flip(setter, &p.freeze);
    }

    seed_panel(ui, at(16.0, 72.0, 264.0, 432.0), p, setter);

    let card = |rect: Rect, title: &str| {
        panel(&painter, rect);
        heading(&painter, rect.min + vec2(12.0, 14.0), title);
        rect
    };
    let cell = |card: Rect, n: usize, i: usize| {
        let w = card.width() / n as f32;
        Rect::from_min_size(card.min + vec2(w * i as f32, 0.0), vec2(w, card.height()))
    };

    let hero = at(292.0, 72.0, 408.0, 152.0);
    panel(&painter, hero);
    knob(ui, cell(hero, 3, 0), &HERO, "size", &p.size, setter, p);
    knob(ui, cell(hero, 3, 1), &HERO, "decay", &p.decay, setter, p);
    knob(ui, cell(hero, 3, 2), &HERO, "mix", &p.mix, setter, p);

    let time = card(at(712.0, 72.0, 132.0, 152.0), "TIME");
    let sync = p.sync.value();
    let sync_rect = Rect::from_min_size(time.min + vec2(12.0, 32.0), vec2(108.0, 40.0));
    if button(ui, sync_rect, "sync", "SYNC", sync, ACCENT)
        .on_hover_text("Size follows the host tempo")
        .clicked()
    {
        flip(setter, &p.sync);
    }
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(Rect::from_min_size(
        sync_rect.left_bottom() + vec2(0.0, 12.0),
        vec2(108.0, 36.0),
    )));
    let current = p.division.value().to_index();
    egui::ComboBox::from_id_salt("division")
        .width(108.0)
        .height(400.0)
        .selected_text(
            egui::RichText::new(Division::variants()[current]).color(if sync { TEXT } else { TEXT_DIM }),
        )
        .show_ui(&mut child, |ui| {
            for (i, name) in Division::variants().iter().enumerate() {
                if ui.selectable_label(i == current, *name).clicked() {
                    setter.begin_set_parameter(&p.division);
                    setter.set_parameter(&p.division, Division::from_index(i));
                    setter.end_set_parameter(&p.division);
                }
            }
        });

    let space = card(at(292.0, 236.0, 270.0, 128.0), "SPACE");
    knob(ui, cell(space, 4, 0), &SMALL, "diffuse", &p.diffuse, setter, p);
    knob(ui, cell(space, 4, 1), &SMALL, "tone", &p.tone, setter, p);
    knob(ui, cell(space, 4, 2), &SMALL, "low_cut", &p.low_cut, setter, p);
    knob(ui, cell(space, 4, 3), &SMALL, "width", &p.width, setter, p);
    let random = card(at(574.0, 236.0, 270.0, 128.0), "RANDOM");
    knob(ui, cell(random, 4, 0), &SMALL, "geometry", &p.geometry, setter, p);
    knob(ui, cell(random, 4, 1), &SMALL, "material", &p.material, setter, p);
    knob(ui, cell(random, 4, 2), &SMALL, "motion", &p.motion, setter, p);
    knob(ui, cell(random, 4, 3), &SMALL, "scatter", &p.scatter, setter, p);
    let sound = card(at(292.0, 376.0, 452.0, 128.0), "SOUND");
    knob(ui, cell(sound, 5, 0), &SMALL, "prism", &p.prism, setter, p);
    knob(ui, cell(sound, 5, 1), &SMALL, "shimmer", &p.shimmer, setter, p);
    knob(ui, cell(sound, 5, 2), &SMALL, "tune", &p.tune, setter, p);
    knob(ui, cell(sound, 5, 3), &SMALL, "key", &p.key, setter, p);
    knob(ui, cell(sound, 5, 4), &SMALL, "bloom", &p.bloom, setter, p);
    let output = card(at(756.0, 376.0, 88.0, 128.0), "OUTPUT");
    knob(ui, cell(output, 1, 0), &SMALL, "out", &p.out, setter, p);
}

/// The hero: the seed, the space it draws, and Dice.
fn seed_panel(ui: &mut Ui, rect: Rect, p: &SeedspaceParams, setter: &ParamSetter) {
    let painter = ui.painter().clone();
    let at = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(rect.min + vec2(x, y), vec2(w, h));
    panel(&painter, rect);
    heading(&painter, rect.min + vec2(12.0, 14.0), "SEED");

    let seed = p.seed.unmodulated_plain_value();
    for (x, step) in [(64.0, -1), (168.0, 1)] {
        let hit = at(x, 24.0, 32.0, 32.0);
        if button(ui, hit, &format!("seed{step}"), "", false, ACCENT)
            .on_hover_text(if step < 0 { "Previous seed" } else { "Next seed" })
            .clicked()
        {
            setter.begin_set_parameter(&p.seed);
            setter.set_parameter(&p.seed, step_seed(seed, step));
            setter.end_set_parameter(&p.seed);
        }
        let c = hit.center();
        let d = step as f32 * 4.0;
        painter.add(Shape::convex_polygon(
            vec![c + vec2(d, 0.0), c + vec2(-d, -5.0), c + vec2(-d, 5.0)],
            TEXT,
            Stroke::NONE,
        ));
    }
    painter.text(
        at(96.0, 24.0, 72.0, 32.0).center(),
        Align2::CENTER_CENTER,
        format!("{seed:04}"),
        FontId::monospace(TITLE),
        TEXT,
    );
    lock_toggle(ui, at(220.0, 24.0, 32.0, 32.0), "seed", p);

    space_map(ui, at(0.0, 64.0, 264.0, 296.0), p);

    let hit = at(12.0, 372.0, 240.0, 48.0);
    let roll = button(ui, hit, "dice", "", false, RANGE)
        .on_hover_text("Rolls the seed and every unlocked knob inside its amber range");
    if roll.clicked() {
        dice(p, setter);
    }
    let ink = if roll.is_pointer_button_down_on() { BG } else { RANGE };
    let die = Rect::from_center_size(hit.center() - vec2(28.0, 0.0), vec2(20.0, 20.0));
    painter.rect_stroke(die, 4.0_f32, Stroke::new(2.0_f32, ink), StrokeKind::Inside);
    for (x, y) in [(-4.0, -4.0), (4.0, -4.0), (0.0, 0.0), (-4.0, 4.0), (4.0, 4.0)] {
        painter.circle_filled(die.center() + vec2(x, y), 1.5, ink);
    }
    painter.text(
        die.right_center() + vec2(12.0, 0.0),
        Align2::LEFT_CENTER,
        "DICE",
        bold(BODY),
        ink,
    );
}

fn panel(painter: &egui::Painter, rect: Rect) {
    painter.rect(
        rect,
        8.0_f32,
        PANEL,
        Stroke::new(1.0_f32, EDGE),
        StrokeKind::Inside,
    );
}

fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name("bold".into()))
}

/// Letter-spaced section title, left-center anchored.
fn heading(painter: &egui::Painter, pos: Pos2, text: &str) {
    let format = egui::TextFormat {
        font_id: bold(CAPTION),
        color: TEXT_DIM,
        extra_letter_spacing: 1.2,
        ..Default::default()
    };
    let galley = painter.layout_job(egui::text::LayoutJob::single_section(
        text.to_string(),
        format,
    ));
    painter.galley(pos - vec2(0.0, galley.size().y * 0.5), galley, TEXT_DIM);
}

fn step_seed(seed: i32, step: i32) -> i32 {
    (seed + step).rem_euclid(10_000)
}

/// Each spoke is one delay line: length is its time, angle its pan, color its damping.
fn space_map(ui: &mut Ui, rect: Rect, p: &SeedspaceParams) {
    ui.interact(rect, Id::new("map"), Sense::hover()).on_hover_text(
        "Eight echo paths drawn by the seed\nLength = delay time · Angle = left to right · Yellow lasts longer, blue dies sooner",
    );
    let painter = ui.painter();
    let dna = SpaceDna::from_seed(p.seed.unmodulated_plain_value() as u32);
    let ms = dna.line_ms(
        p.size.unmodulated_plain_value(),
        p.geometry.unmodulated_plain_value(),
        p.diffuse.unmodulated_plain_value(),
    );
    // Normalized to the longest line: against the 2 s maximum a 120 ms space would be a dot
    let longest = ms.iter().copied().fold(f32::EPSILON, f32::max);
    let radius = 112.0;
    let center = pos2(rect.center().x, rect.min.y + 8.0 + radius);
    let material = p.material.unmodulated_plain_value();
    let prism = p.prism.unmodulated_plain_value();
    let frozen = p.freeze.value();

    for share in [0.25, 0.5, 0.75] {
        painter.circle_stroke(
            center,
            radius * share,
            Stroke::new(1.0_f32, EDGE.gamma_multiply(0.6)),
        );
    }
    painter.circle_stroke(
        center,
        radius,
        if frozen {
            Stroke::new(2.0_f32, FREEZE)
        } else {
            Stroke::new(1.0_f32, EDGE)
        },
    );
    let mut tips: Vec<(f32, Pos2, Color32, Option<Color32>)> = (0..LINES)
        .map(|i| {
            // Pan -1..1 sweeps from lower left over the top to lower right
            let angle = -0.5 * PI + dna.pan[i] * 0.85 * PI;
            let darkness = (material * dna.damp[i]).clamp(-1.0, 1.0);
            let end = if darkness < 0.0 { LINE_BRIGHT } else { LINE_DARK };
            let mark = (dna.prism_entry[i] < prism).then_some(if dna.prism_ratio[i] < 0.0 {
                REVERSE
            } else {
                PRISM
            });
            (
                angle,
                center + vec2(angle.cos(), angle.sin()) * radius * ms[i] / longest,
                LINE_MID.lerp_to_gamma(end, darkness.abs()),
                mark,
            )
        })
        .collect();
    tips.sort_by(|a, b| a.0.total_cmp(&b.0));

    // The outline is concave but star-shaped, so a fan around the center fills it
    let mut fill = egui::Mesh::default();
    fill.colored_vertex(center, LINE_MID.gamma_multiply(0.05));
    for &(_, tip, color, _) in &tips {
        fill.colored_vertex(tip, color.gamma_multiply(0.22));
    }
    for i in 0..LINES as u32 {
        fill.add_triangle(0, i + 1, (i + 1) % LINES as u32 + 1);
    }
    painter.add(fill);
    painter.add(Shape::closed_line(
        tips.iter().map(|t| t.1).collect(),
        Stroke::new(1.0_f32, TEXT_DIM.gamma_multiply(0.7)),
    ));
    for &(_, tip, color, mark) in &tips {
        painter.line_segment([center, tip], Stroke::new(3.0_f32, color));
        painter.circle_filled(tip, 4.0, color);
        if let Some(mark) = mark {
            painter.circle_stroke(tip, 8.0, Stroke::new(2.0_f32, mark));
        }
    }
    painter.circle_filled(center, 4.0, TEXT);

    let font = FontId::proportional(CAPTION);
    if frozen {
        painter.text(
            center + vec2(0.0, radius + 16.0),
            Align2::CENTER_CENTER,
            "FROZEN",
            bold(CAPTION),
            FREEZE,
        );
    }
    let legend_y = rect.max.y - 16.0;
    for (x, color, name) in [(20.0, PRISM, "Prism"), (80.0, REVERSE, "Reverse")] {
        let dot = pos2(rect.min.x + x, legend_y);
        painter.circle_stroke(dot, 5.0, Stroke::new(2.0_f32, color));
        painter.text(
            dot + vec2(12.0, 0.0),
            Align2::LEFT_CENTER,
            name,
            font.clone(),
            TEXT_DIM,
        );
    }
    let length = if p.sync.value() {
        "SYNC".to_owned()
    } else {
        format!("Longest {longest:.0} ms")
    };
    painter.text(
        pos2(rect.max.x - 12.0, legend_y),
        Align2::RIGHT_CENTER,
        length,
        font,
        TEXT_DIM,
    );
}

fn knob<P: Param>(
    ui: &mut Ui,
    cell: Rect,
    dial: &Dial,
    id: &str,
    param: &P,
    setter: &ParamSetter,
    p: &SeedspaceParams,
) {
    let down = |y: f32| cell.min + vec2(cell.width() * 0.5, y);
    let center = down(dial.center_y);
    let response = ui.interact(
        Rect::from_center_size(center, egui::Vec2::splat(dial.arc * 2.0 + 8.0)),
        Id::new(id),
        Sense::click_and_drag(),
    );
    let fine = if ui.input(|i| i.modifiers.shift) {
        0.1
    } else {
        1.0
    };

    // Tracked unsnapped: reading the param back would undo small moves on stepped params
    let drag_id = response.id.with("drag");
    if response.drag_started() {
        response.request_focus();
        setter.begin_set_parameter(param);
        ui.memory_mut(|m| m.data.insert_temp(drag_id, param.unmodulated_normalized_value()));
    }
    if response.dragged() {
        let current: f32 = ui
            .memory(|m| m.data.get_temp(drag_id))
            .unwrap_or_else(|| param.unmodulated_normalized_value());
        let normalized = (current - response.drag_delta().y * 0.005 * fine).clamp(0.0, 1.0);
        ui.memory_mut(|m| m.data.insert_temp(drag_id, normalized));
        setter.set_parameter_normalized(param, normalized);
    }
    if response.drag_stopped() {
        setter.end_set_parameter(param);
    }
    // baseview hosts don't always report double clicks, so also time consecutive clicks
    let mut double_clicked = response.double_clicked();
    // Not `clicked()`, which a Space or Enter on the focused knob also sets
    if response.clicked_by(egui::PointerButton::Primary) {
        response.request_focus();
        let now = ui.input(|i| i.time);
        let last: Option<f64> = ui.memory_mut(|m| {
            let last = m.data.get_temp(response.id);
            m.data.insert_temp(response.id, now);
            last
        });
        double_clicked |= last.is_some_and(|t| now - t < 0.4);
    }
    let scroll = ui.input(|i| i.raw_scroll_delta.y);
    if response.hovered() && scroll != 0.0 {
        // Stepped params move one step per wheel event; smaller moves would snap back
        let delta = param
            .step_count()
            .map_or(scroll * 0.002 * fine, |n| scroll.signum() / n as f32);
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(
            param,
            (param.unmodulated_normalized_value() + delta).clamp(0.0, 1.0),
        );
        setter.end_set_parameter(param);
    }
    let steps = arrow_steps(ui, &response);
    if steps != 0.0 {
        let step = param
            .step_count()
            .map_or(0.01 * fine, |n| 1.0 / n as f32);
        setter.begin_set_parameter(param);
        setter.set_parameter_normalized(
            param,
            (param.unmodulated_normalized_value() + steps * step).clamp(0.0, 1.0),
        );
        setter.end_set_parameter(param);
    }
    if double_clicked {
        setter.begin_set_parameter(param);
        setter.set_parameter(param, param.default_plain_value());
        setter.end_set_parameter(param);
    }

    // Dice range handles, registered after the body so they win the hit test
    let decay_10s = p.decay.preview_normalized(10.0);
    let (mut lo, mut hi, locked) = entry(&read_dice(p), id, decay_10s);
    let on_arc = |t: f32, r: f32| {
        let a = KNOB_START + KNOB_SWEEP * t;
        center + vec2(a.cos(), a.sin()) * r
    };
    let mut changed = false;
    let mut focused_handle = None;
    for (is_lo, end) in [(true, "lo"), (false, "hi")] {
        let cur = if is_lo { lo } else { hi };
        let handle_id = Id::new(id).with(end);
        let handle = ui
            .interact(
                Rect::from_center_size(on_arc(cur, dial.dice), egui::Vec2::splat(dial.grab))
                    .intersect(cell),
                handle_id,
                Sense::drag(),
            )
            .on_hover_text("Dice range limit · Drag or arrow keys");
        let anchor_id = handle_id.with("anchor");
        if handle.drag_started() {
            handle.request_focus();
            let other = if is_lo { hi } else { lo };
            ui.memory_mut(|m| m.data.insert_temp(anchor_id, other));
        }
        if let Some(pos) = handle.interact_pointer_pos().filter(|_| handle.dragged()) {
            let anchor: f32 = ui
                .memory(|m| m.data.get_temp(anchor_id))
                .unwrap_or(if is_lo { hi } else { lo });
            let moved = angle_to_norm(pos - center);
            lo = moved.min(anchor);
            hi = moved.max(anchor);
            changed = true;
        }
        let steps = arrow_steps(ui, &handle);
        if steps != 0.0 {
            if is_lo {
                lo = (lo + steps * 0.01 * fine).clamp(0.0, hi);
            } else {
                hi = (hi + steps * 0.01 * fine).clamp(lo, 1.0);
            }
            changed = true;
        }
        if handle.has_focus() {
            focused_handle = Some(if is_lo { lo } else { hi });
        }
    }
    if changed {
        write_dice(p, id.to_string(), (lo, hi, locked));
    }

    let painter = ui.painter();
    let arc = |from: f32, to: f32, r: f32| -> Vec<Pos2> {
        let n = ((to - from) * 40.0).ceil().max(1.0) as usize;
        (0..=n)
            .map(|k| on_arc(from + (to - from) * k as f32 / n as f32, r))
            .collect()
    };
    painter.text(
        down(dial.label_y),
        Align2::CENTER_CENTER,
        param.name(),
        bold(dial.label),
        if dial.label > LABEL { TEXT } else { TEXT_DIM },
    );
    let range_color = if locked {
        RANGE_LOCKED
    } else if ui.rect_contains_pointer(cell) || focused_handle.is_some() {
        RANGE
    } else {
        RANGE_IDLE
    };
    painter.add(Shape::line(
        arc(lo, hi, dial.dice),
        Stroke::new(1.5_f32, range_color),
    ));
    for t in [lo, hi] {
        painter.circle_filled(on_arc(t, dial.dice), dial.handle, range_color);
    }
    if let Some(t) = focused_handle {
        painter.circle_stroke(
            on_arc(t, dial.dice),
            dial.handle + 2.0,
            Stroke::new(1.5_f32, TEXT),
        );
    }

    let norm = param.unmodulated_normalized_value();
    // Under Sync the tempo sets the length, so Size steps back and names the division instead
    let synced = id == "size" && p.sync.value();
    let live = if synced { TEXT_DIM } else { ACCENT };
    let width = dial.arc * 0.125;
    painter.add(Shape::line(
        arc(0.0, 1.0, dial.arc),
        Stroke::new(width, EDGE),
    ));
    painter.add(Shape::line(
        arc(0.0, norm, dial.arc),
        Stroke::new(width, live),
    ));
    painter.circle_filled(center, dial.cap, CONTROL);
    let edge = if response.dragged() {
        Stroke::new(1.5_f32, live)
    } else if response.has_focus() {
        Stroke::new(1.5_f32, TEXT)
    } else if response.hovered() {
        Stroke::new(1.0_f32, TEXT_DIM)
    } else {
        Stroke::new(1.0_f32, EDGE)
    };
    painter.circle_stroke(center, dial.cap, edge);
    painter.line_segment(
        [on_arc(norm, dial.cap * 0.3), on_arc(norm, dial.cap * 0.8)],
        Stroke::new(2.0_f32, if synced { TEXT_DIM } else { TEXT }),
    );
    let value = param.normalized_value_to_string(norm, true);
    let shown = if synced && !response.dragged() {
        Division::variants()[p.division.value().to_index()]
    } else {
        &value
    };
    painter.text(
        down(dial.value_y),
        Align2::CENTER_CENTER,
        shown,
        FontId::proportional(dial.value),
        if synced { TEXT_DIM } else { TEXT },
    );
    // It would cover the readout during a drag
    if !response.dragged() {
        let note = if synced { " (Sync sets the length)" } else { "" };
        response.on_hover_text(format!("{} {value}{note}\n{HINT}", param.name()));
    }

    // In the arc's bottom gap: the only spot no dice handle can ever reach
    let hit = Rect::from_center_size(down(dial.lock_y), egui::Vec2::splat(dial.grab));
    lock_toggle(ui, hit, id, p);
}

/// Arrow presses on a focused widget: up and right count up, down and left count down.
fn arrow_steps(ui: &Ui, response: &egui::Response) -> f32 {
    if !response.has_focus() {
        return 0.0;
    }
    // Otherwise egui spends the arrows on moving the focus
    let filter = egui::EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..Default::default()
    };
    ui.memory_mut(|m| m.set_focus_lock_filter(response.id, filter));
    ui.input_mut(|i| {
        let mut count = |key| i.count_and_consume_key(egui::Modifiers::NONE, key) as f32;
        count(egui::Key::ArrowUp) + count(egui::Key::ArrowRight)
            - count(egui::Key::ArrowDown)
            - count(egui::Key::ArrowLeft)
    })
}

/// Painted padlock centered in `hit`; closed and amber when Dice skips `id`.
fn lock_toggle(ui: &mut Ui, hit: Rect, id: &str, p: &SeedspaceParams) {
    let decay_10s = p.decay.preview_normalized(10.0);
    let (lo, hi, locked) = entry(&read_dice(p), id, decay_10s);
    let response = ui
        .interact(
            hit,
            Id::new(id).with("lock"),
            Sense::click(),
        )
        .on_hover_text(if locked {
            "Locked: Dice skips this"
        } else {
            "Lock to keep this when rolling Dice"
        });
    if response.clicked() {
        write_dice(p, id.to_string(), (lo, hi, !locked));
    }
    let color = if locked {
        RANGE
    } else if response.hovered() {
        TEXT
    } else {
        TEXT_DIM
    };
    let center = hit.center();
    let painter = ui.painter();
    if response.has_focus() {
        painter.rect_stroke(hit, 4.0_f32, Stroke::new(1.5_f32, TEXT), StrokeKind::Inside);
    }
    let body = Rect::from_center_size(center + vec2(0.0, 2.5), vec2(10.0, 7.0));
    painter.rect_filled(body, 1.5_f32, color);
    // Open shackle floats above the body
    let base = body.min.y - if locked { 0.0 } else { 2.5 };
    let c = pos2(center.x, base - 2.5);
    let shackle: Vec<Pos2> = std::iter::once(pos2(c.x - 3.0, base))
        .chain((0..=8).map(|k| {
            let a = PI + k as f32 * PI / 8.0;
            c + vec2(a.cos(), a.sin()) * 3.0
        }))
        .chain(std::iter::once(pos2(c.x + 3.0, base)))
        .collect();
    painter.add(Shape::line(shackle, Stroke::new(1.5_f32, color)));
}

/// Painted button, filled with `color` while it is on or held down.
fn button(ui: &mut Ui, rect: Rect, id: &str, label: &str, on: bool, color: Color32) -> egui::Response {
    let response = ui.interact(rect, Id::new(id), Sense::click());
    let painter = ui.painter();
    let filled = on || response.is_pointer_button_down_on();
    let edge = if response.has_focus() {
        Stroke::new(2.0_f32, TEXT)
    } else if response.hovered() {
        Stroke::new(1.0_f32, if on { TEXT } else { TEXT_DIM })
    } else {
        Stroke::new(1.0_f32, if on { color } else { EDGE })
    };
    painter.rect(
        rect,
        4.0_f32,
        if filled { color } else { CONTROL },
        edge,
        StrokeKind::Inside,
    );
    if !label.is_empty() {
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            label,
            bold(BODY),
            if filled { BG } else { TEXT },
        );
    }
    response
}

fn flip(setter: &ParamSetter, param: &BoolParam) {
    setter.begin_set_parameter(param);
    setter.set_parameter(param, !param.value());
    setter.end_set_parameter(param);
}

/// Inverse of the knob's arc; the gap at the bottom snaps to the nearer end.
fn angle_to_norm(v: egui::Vec2) -> f32 {
    let t = (v.y.atan2(v.x) - KNOB_START).rem_euclid(TAU) / KNOB_SWEEP;
    if t <= 1.0 {
        t
    } else if t < 0.5 + TAU / KNOB_SWEEP * 0.5 {
        1.0
    } else {
        0.0
    }
}

fn default_entry(id: &str, decay_10s: f32) -> (f32, f32, bool) {
    match id {
        // Volume jumps and broken tempo are never what Dice is for
        "mix" | "out" | "freeze" | "sync" | "division" | "key" => (0.0, 1.0, true),
        "decay" => (0.0, decay_10s, false),
        // Capped so a roll doesn't pile every effect on at full strength
        "prism" | "shimmer" | "scatter" | "tune" | "bloom" => (0.0, 0.5, false),
        _ => (0.0, 1.0, false),
    }
}

/// A poisoned lock means some other edit panicked; the stored ranges are lost but the editor
/// keeps working instead of panicking on every frame from then on.
fn read_dice(p: &SeedspaceParams) -> DiceRanges {
    p.dice.read().map(|d| d.clone()).unwrap_or_default()
}

fn write_dice(p: &SeedspaceParams, id: String, range: (f32, f32, bool)) {
    if let Ok(mut d) = p.dice.write() {
        d.insert(id, range);
    }
}

fn entry(dice: &DiceRanges, id: &str, decay_10s: f32) -> (f32, f32, bool) {
    dice.get(id)
        .copied()
        .unwrap_or_else(|| default_entry(id, decay_10s))
}

fn xorshift(state: &mut u32) -> f32 {
    *state ^= *state << 13;
    *state ^= *state >> 17;
    *state ^= *state << 5;
    (*state >> 8) as f32 / (1u32 << 24) as f32
}

/// New normalized values for every unlocked id, uniform within its range. `state` must be nonzero.
fn roll(ids: &[String], dice: &DiceRanges, decay_10s: f32, mut state: u32) -> Vec<(String, f32)> {
    ids.iter()
        .filter_map(|id| {
            let (lo, hi, locked) = entry(dice, id, decay_10s);
            (!locked).then(|| (id.clone(), lo + (hi - lo) * xorshift(&mut state)))
        })
        .collect()
}

fn dice(p: &SeedspaceParams, setter: &ParamSetter) {
    let map = p.param_map();
    let ids: Vec<String> = map.iter().map(|(id, _, _)| id.clone()).collect();
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |d| d.subsec_nanos());
    // Spread the time bits and avoid the all-zero state xorshift never leaves
    let state = nanos.wrapping_mul(0x9e37_79b9) | 1;
    let rolled = roll(
        &ids,
        &read_dice(p),
        p.decay.preview_normalized(10.0),
        state,
    );
    for (id, value) in rolled {
        let Some((_, ptr, _)) = map.iter().find(|(i, _, _)| *i == id) else {
            continue;
        };
        // SAFETY: ptr comes from p.param_map() and the params Arc outlives this call
        unsafe {
            setter.raw_context.raw_begin_set_parameter(*ptr);
            setter.raw_context.raw_set_parameter_normalized(*ptr, value);
            setter.raw_context.raw_end_set_parameter(*ptr);
        }
    }
}

/// Plain values by param id; anything unlisted loads its default. Seeds are part of the sound.
const PRESETS: &[(&str, &[(&str, f32)])] = &[
    ("Init", &[]),
    ("Small Room", &[("size", 40.0), ("decay", 0.8), ("diffuse", 1.0), ("tone", 6000.0), ("geometry", 0.8), ("material", 0.2), ("motion", 0.1), ("mix", 0.25)]),
    ("Big Hall", &[("size", 300.0), ("decay", 6.0), ("diffuse", 0.95), ("tone", 7000.0), ("low_cut", 120.0), ("geometry", 0.7), ("material", 0.4), ("motion", 0.25), ("mix", 0.35)]),
    ("Polyrhythm Echo", &[("size", 500.0), ("decay", 4.0), ("diffuse", 0.0), ("tone", 5000.0), ("geometry", 0.0), ("material", 0.2), ("motion", 0.05), ("sync", 1.0), ("division", 1.0), ("mix", 0.35)]),
    ("Tape Smear", &[("size", 250.0), ("decay", 3.0), ("diffuse", 0.4), ("tone", 3500.0), ("motion", 0.6), ("scatter", 0.2), ("mix", 0.35)]),
    ("Shimmer Cathedral", &[("size", 400.0), ("decay", 12.0), ("diffuse", 1.0), ("tone", 9000.0), ("low_cut", 200.0), ("shimmer", 0.6), ("motion", 0.2), ("mix", 0.4)]),
    ("Prism Cloud", &[("seed", 2961.0), ("size", 250.0), ("decay", 8.0), ("diffuse", 0.9), ("prism", 0.7), ("motion", 0.3), ("mix", 0.4)]),
    ("Reverse Ghost", &[("seed", 9747.0), ("size", 300.0), ("decay", 5.0), ("diffuse", 0.8), ("prism", 0.6), ("mix", 0.4)]),
    ("Broken Mirror", &[("size", 600.0), ("decay", 4.0), ("diffuse", 0.5), ("geometry", 1.0), ("scatter", 0.8), ("mix", 0.35)]),
    ("Chord Room", &[("size", 150.0), ("decay", 4.0), ("tune", 0.7), ("key", 9.0), ("mix", 0.35)]),
    ("Breathing Room", &[("size", 300.0), ("decay", 5.0), ("bloom", 0.8), ("motion", 0.2), ("mix", 0.4)]),
];

/// Sets every param except Out, so a preset never changes the user's level.
fn load_preset(p: &SeedspaceParams, setter: &ParamSetter, index: usize) {
    let values = PRESETS[index].1;
    for (id, ptr, _) in p.param_map() {
        if id == "out" {
            continue;
        }
        // SAFETY: ptr comes from p.param_map() and the params Arc outlives this call
        unsafe {
            let normalized = match values.iter().find(|(i, _)| *i == id) {
                Some(&(_, plain)) => ptr.preview_normalized(plain),
                None => ptr.default_normalized_value(),
            };
            setter.raw_context.raw_begin_set_parameter(ptr);
            setter.raw_context.raw_set_parameter_normalized(ptr, normalized);
            setter.raw_context.raw_end_set_parameter(ptr);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[test]
    fn presets_name_real_params_within_range() {
        let params = SeedspaceParams::default();
        let map = params.param_map();
        for (name, values) in PRESETS {
            for &(id, plain) in *values {
                let (_, ptr, _) = map.iter().find(|(i, _, _)| i == id).unwrap_or_else(|| panic!("{name}: no param {id}"));
                // SAFETY: params outlives the pointer
                let back = unsafe { ptr.preview_plain(ptr.preview_normalized(plain)) };
                assert!((back - plain).abs() <= plain.abs() * 1e-3 + 1e-3, "{name}: {id} {plain} clamps to {back}");
            }
        }
    }

    fn ids() -> Vec<String> {
        SeedspaceParams::default()
            .param_map()
            .into_iter()
            .map(|(id, _, _)| id)
            .collect()
    }

    #[test]
    fn empty_map_rolls_defaults() {
        let decay_10s = SeedspaceParams::default().decay.preview_normalized(10.0);
        let ids = ids();
        assert_eq!(ids.len(), 21);
        for state in [1, 0xdead_beef, 12345] {
            let rolled = roll(&ids, &BTreeMap::new(), decay_10s, state);
            assert_eq!(rolled.len(), 15);
            for (id, v) in &rolled {
                assert!(!["mix", "out", "freeze", "sync", "division", "key"].contains(&id.as_str()));
                let hi = match id.as_str() {
                    "decay" => decay_10s,
                    "prism" | "shimmer" | "scatter" | "tune" | "bloom" => 0.5,
                    _ => 1.0,
                };
                assert!((0.0..=hi).contains(v), "{id} = {v}");
            }
        }
    }

    #[test]
    fn roll_respects_stored_ranges_and_locks() {
        let dice = BTreeMap::from([
            ("size".to_string(), (0.2, 0.4, false)),
            ("seed".to_string(), (0.0, 1.0, true)),
            ("mix".to_string(), (0.6, 0.7, false)),
        ]);
        let mut state: u32 = 7;
        for _ in 0..100 {
            state = state.wrapping_mul(747_796_405).wrapping_add(1) | 1;
            let rolled: BTreeMap<_, _> = roll(&ids(), &dice, 0.75, state).into_iter().collect();
            assert!(!rolled.contains_key("seed"));
            assert!((0.2..=0.4).contains(&rolled["size"]));
            assert!((0.6..=0.7).contains(&rolled["mix"]));
        }
    }

    #[test]
    fn decay_default_is_ten_seconds() {
        let decay = SeedspaceParams::default().decay;
        let hi = default_entry("decay", decay.preview_normalized(10.0)).1;
        assert!((decay.preview_plain(hi) - 10.0).abs() < 1e-3);
    }

    #[test]
    fn seed_steps_wrap() {
        assert_eq!(step_seed(0, -1), 9999);
        assert_eq!(step_seed(9999, 1), 0);
        assert_eq!(step_seed(1234, 1), 1235);
    }

    #[test]
    fn angle_maps_back_to_knob_position() {
        for t in [0.0, 0.25, 0.5, 1.0] {
            let a = KNOB_START + KNOB_SWEEP * t;
            assert!((angle_to_norm(vec2(a.cos(), a.sin())) - t).abs() < 1e-4);
        }
        // Straight down is in the gap: just right of it snaps to 1, just left to 0
        assert_eq!(angle_to_norm(vec2(0.1, 1.0)), 1.0);
        assert_eq!(angle_to_norm(vec2(-0.1, 1.0)), 0.0);
    }
}
