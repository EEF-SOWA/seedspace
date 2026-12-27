//! Runs the real editor code without a window or a GPU: checks the layout from egui's shape list,
//! drives it with synthetic input, and draws it to a PNG with a small software rasterizer.
//!
//! `UPDATE_SCREENSHOT=1 cargo test --lib snapshot` rewrites `docs/seedspace-ui.png`.

use super::*;
use crate::{hz_param, percent_param};
use egui::epaint::{ClippedShape, Primitive, Vertex};
use std::sync::Mutex;

const SIZE: egui::Vec2 = vec2(860.0, 520.0);

/// Records every edit and applies none: a frame only reads the parameters it was given.
#[derive(Default)]
struct Host(Mutex<Vec<(ParamPtr, f32)>>);

impl GuiContext for Host {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Standalone
    }
    fn request_resize(&self) -> bool {
        false
    }
    unsafe fn raw_begin_set_parameter(&self, _: ParamPtr) {}
    unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, value: f32) {
        self.0.lock().unwrap().push((param, value));
    }
    unsafe fn raw_end_set_parameter(&self, _: ParamPtr) {}
    fn get_state(&self) -> PluginState {
        unimplemented!()
    }
    fn set_state(&self, _: PluginState) {}
}

struct Frame {
    scale: f32,
    ctx: egui::Context,
    shapes: Vec<ClippedShape>,
    font: egui::ColorImage,
}

/// Held modifiers and the events of one frame.
type Step = (egui::Modifiers, Vec<egui::Event>);

/// Draws one frame per step, then one more so hover and focus settle.
fn run(p: &SeedspaceParams, host: &Host, scale: f32, steps: Vec<Step>) -> Frame {
    let ctx = egui::Context::default();
    setup_style(&ctx);
    // Popups and tooltips would otherwise be caught half faded in
    ctx.style_mut(|s| {
        s.animation_time = 0.0;
        s.interaction.tooltip_delay = 0.0;
    });
    let mut font = egui::ColorImage::default();
    let mut shapes = vec![];
    let settle = [Step::default(), Step::default()];
    for (n, (modifiers, events)) in steps.into_iter().chain(settle).enumerate() {
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SIZE)),
            time: Some(n as f64 * 0.1),
            modifiers,
            events,
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(scale);
        let out = ctx.run(input, |ctx| show(ctx, p, &ParamSetter::new(host)));
        assert_eq!(out.pixels_per_point, scale);
        shapes = out.shapes;
        for (_, delta) in out.textures_delta.set {
            let egui::ImageData::Font(image) = delta.image else {
                panic!("the editor only uses the font texture");
            };
            let patch = egui::ColorImage {
                size: image.size,
                pixels: image.srgba_pixels(None).collect(),
            };
            match delta.pos {
                None => font = patch,
                Some([x0, y0]) => {
                    for y in 0..patch.size[1] {
                        for x in 0..patch.size[0] {
                            font[(x0 + x, y0 + y)] = patch[(x, y)];
                        }
                    }
                }
            }
        }
    }
    Frame {
        scale,
        ctx,
        shapes,
        font,
    }
}

/// egui blends premultiplied colors in gamma space, so plain 0..1 channel math matches the GPU.
fn rasterize(frame: Frame) -> egui::ColorImage {
    let scale = frame.scale;
    let [w, h] = [(SIZE.x * scale) as usize, (SIZE.y * scale) as usize];
    let mut out = vec![[0.0_f32; 4]; w * h];
    let font = &frame.font;
    let texel = |x: f32, y: f32| {
        let x = (x.max(0.0) as usize).min(font.size[0] - 1);
        let y = (y.max(0.0) as usize).min(font.size[1] - 1);
        font[(x, y)].to_array().map(f32::from)
    };
    let sample = |u: f32, v: f32| {
        let (x, y) = (u * font.size[0] as f32 - 0.5, v * font.size[1] as f32 - 0.5);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (a, b) = (texel(x0, y0), texel(x0 + 1.0, y0));
        let (c, d) = (texel(x0, y0 + 1.0), texel(x0 + 1.0, y0 + 1.0));
        std::array::from_fn::<f32, 4, _>(|i| {
            (a[i] * (1.0 - fx) + b[i] * fx) * (1.0 - fy) + (c[i] * (1.0 - fx) + d[i] * fx) * fy
        })
    };

    for primitive in frame.ctx.tessellate(frame.shapes, scale) {
        let Primitive::Mesh(mesh) = primitive.primitive else {
            panic!("the editor uses no paint callbacks");
        };
        let clip = primitive.clip_rect;
        let bound = |v: f32, max: usize| (v * scale).round().clamp(0.0, max as f32) as usize;
        let (cx0, cx1) = (bound(clip.left(), w), bound(clip.right(), w));
        let (cy0, cy1) = (bound(clip.top(), h), bound(clip.bottom(), h));
        for t in mesh.indices.chunks(3) {
            let mut v: [Vertex; 3] = std::array::from_fn(|k| mesh.vertices[t[k] as usize]);
            let edge = |a: egui::Pos2, b: egui::Pos2, x: f32, y: f32| {
                (b.x - a.x) * (y - a.y) - (b.y - a.y) * (x - a.x)
            };
            if edge(v[0].pos, v[1].pos, v[2].pos.x, v[2].pos.y) < 0.0 {
                v.swap(1, 2);
            }
            let [a, b, c] = v.map(|v| v.pos * scale);
            let area = edge(a, b, c.x, c.y);
            if area <= 0.0 {
                continue;
            }
            // Pixels exactly on an edge two triangles share belong to one of them
            let owns = |a: egui::Pos2, b: egui::Pos2| b.y < a.y || (b.y == a.y && b.x > a.x);
            let (own_a, own_b, own_c) = (owns(b, c), owns(c, a), owns(a, b));
            let lo = |p: f32, q: f32, r: f32| p.min(q).min(r).floor().max(0.0) as usize;
            let hi = |p: f32, q: f32, r: f32| p.max(q).max(r).ceil().max(0.0) as usize;
            // Solid shapes all point at the font texture's one white texel
            let solid = v[0].uv == v[1].uv && v[1].uv == v[2].uv;
            for y in lo(a.y, b.y, c.y).max(cy0)..hi(a.y, b.y, c.y).min(cy1) {
                for x in lo(a.x, b.x, c.x).max(cx0)..hi(a.x, b.x, c.x).min(cx1) {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let e = [edge(b, c, px, py), edge(c, a, px, py), edge(a, b, px, py)];
                    let inside = |e: f32, own: bool| e > 0.0 || (e == 0.0 && own);
                    if !(inside(e[0], own_a) && inside(e[1], own_b) && inside(e[2], own_c)) {
                        continue;
                    }
                    let k = e.map(|e| e / area);
                    let mix = |f: &dyn Fn(&Vertex) -> f32| {
                        k[0] * f(&v[0]) + k[1] * f(&v[1]) + k[2] * f(&v[2])
                    };
                    let tex = if solid {
                        [255.0; 4]
                    } else {
                        sample(mix(&|v| v.uv.x), mix(&|v| v.uv.y))
                    };
                    let src: [f32; 4] = std::array::from_fn(|i| {
                        mix(&|v| f32::from(v.color.to_array()[i])) * tex[i] / (255.0 * 255.0)
                    });
                    let dst = &mut out[y * w + x];
                    for i in 0..4 {
                        dst[i] = src[i] + dst[i] * (1.0 - src[3]);
                    }
                }
            }
        }
    }
    egui::ColorImage {
        size: [w, h],
        pixels: out
            .into_iter()
            .map(|c| {
                let [r, g, b, _] = c.map(|v| (v * 255.0).round() as u8);
                Color32::from_rgb(r, g, b)
            })
            .collect(),
    }
}

/// Every string on screen with the box its glyphs fill.
fn texts(shapes: &[ClippedShape]) -> Vec<(usize, String, egui::Rect)> {
    shapes
        .iter()
        .enumerate()
        .filter_map(|(i, s)| match &s.shape {
            egui::Shape::Text(t) => Some((
                i,
                t.galley.text().to_owned(),
                t.galley.mesh_bounds.translate(t.pos.to_vec2()),
            )),
            _ => None,
        })
        .collect()
}

/// `Default` with the values a scene needs.
fn scene(seed: i32, sync: bool, freeze: bool, prism: f32) -> SeedspaceParams {
    SeedspaceParams {
        seed: IntParam::new("Seed", seed, IntRange::Linear { min: 0, max: 9999 }),
        sync: BoolParam::new("Sync", sync),
        freeze: BoolParam::new("Freeze", freeze),
        prism: percent_param("Prism", prism),
        ..Default::default()
    }
}

/// The widest string every readout can show.
fn widest(sync: bool, freeze: bool) -> SeedspaceParams {
    let range = |min, max| FloatRange::Linear { min, max };
    let mut p = scene(9999, sync, freeze, 1.0);
    p.size = FloatParam::new("Size", 2000.0, range(10.0, 2000.0))
        .with_unit(" ms")
        .with_value_to_string(formatters::v2s_f32_rounded(1));
    p.decay = FloatParam::new("Decay", 30.0, range(0.1, 30.0))
        .with_unit(" s")
        .with_value_to_string(formatters::v2s_f32_rounded(2));
    p.out = FloatParam::new(
        "Out",
        util::db_to_gain(-24.0),
        range(util::db_to_gain(-24.0), 4.0),
    )
    .with_unit(" dB")
    .with_value_to_string(formatters::v2s_f32_gain_to_db(2));
    p.tone = hz_param("Tone", 20_000.0, 500.0, 20_000.0);
    p.low_cut = hz_param("Low Cut", 999.9, 20.0, 1000.0);
    p.division = EnumParam::new("Division", Division::QuarterTriplet);
    p.key = IntParam::new("Key", 6, IntRange::Linear { min: 0, max: 11 })
        .with_value_to_string(Arc::new(|v| util::NOTES[v as usize].to_string()));
    for p in [
        (&mut p.diffuse, "Diffuse"),
        (&mut p.width, "Width"),
        (&mut p.geometry, "Geometry"),
        (&mut p.material, "Material"),
        (&mut p.motion, "Motion"),
        (&mut p.scatter, "Scatter"),
        (&mut p.shimmer, "Shimmer"),
        (&mut p.tune, "Tune"),
        (&mut p.bloom, "Bloom"),
        (&mut p.mix, "Mix"),
    ] {
        *p.0 = percent_param(p.1, 1.0);
    }
    p
}

/// The README picture: Prism on, everything else at its default.
fn showcase() -> SeedspaceParams {
    scene(2961, false, false, 0.7)
}

fn still(p: &SeedspaceParams, scale: f32) -> Frame {
    run(p, &Host::default(), scale, vec![])
}

fn save(image: &egui::ColorImage, path: &str) {
    let file = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut encoder = png::Encoder::new(file, image.size[0] as u32, image.size[1] as u32);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_compression(png::Compression::High);
    let bytes: Vec<u8> = image
        .pixels
        .iter()
        .flat_map(|p| [p.r(), p.g(), p.b()])
        .collect();
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&bytes).unwrap();
    writer.finish().unwrap();
}

fn center(id: Id, frame: &Frame) -> Pos2 {
    hits(frame)
        .iter()
        .find(|(i, _)| *i == id)
        .expect("widget on screen")
        .1
        .center()
}

/// Id and hit box of every control in the editor itself, not in popups.
fn hits(frame: &Frame) -> Vec<(Id, Rect)> {
    frame.ctx.viewport(|v| {
        v.prev_pass
            .widgets
            .get_layer(egui::LayerId::background())
            .filter(|w| w.sense.interactive())
            .map(|w| (w.id, w.interact_rect))
            .collect()
    })
}

fn at(pos: Pos2) -> Step {
    (Default::default(), vec![egui::Event::PointerMoved(pos)])
}

fn press(pos: Pos2, pressed: bool) -> Step {
    let event = egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    (Default::default(), vec![event])
}

fn click(pos: Pos2) -> Vec<Step> {
    vec![
        at(pos),
        press(pos, true),
        press(pos, false),
        Step::default(),
    ]
}

fn key(key: egui::Key, modifiers: egui::Modifiers) -> Step {
    let event = egui::Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    };
    (modifiers, vec![event])
}

fn check_layout(state: &str, frame: &Frame) {
    let texts = texts(&frame.shapes);
    assert!(texts.len() > 40, "{state}: only {} strings", texts.len());
    let screen = Rect::from_min_size(Pos2::ZERO, SIZE);
    for (n, (i, text, rect)) in texts.iter().enumerate() {
        // Glyph boxes carry up to a pixel of antialiasing padding
        let ink = rect.shrink(1.0);
        let clip = frame.shapes[*i].clip_rect.intersect(screen);
        assert!(
            clip.contains_rect(ink),
            "{state}: {text:?} is cut off, {ink:?} in {clip:?}"
        );
        for (_, other, other_rect) in &texts[n + 1..] {
            assert!(
                !ink.intersects(other_rect.shrink(1.0)),
                "{state}: {text:?} overlaps {other:?} at {ink:?}"
            );
        }
        for later in &frame.shapes[i + 1..] {
            let cover = match &later.shape {
                Shape::Rect(r) if r.fill.a() == 255 => r.rect,
                Shape::Circle(c) if c.fill.a() == 255 => {
                    Rect::from_center_size(c.center, egui::Vec2::splat(c.radius * 2.0))
                }
                _ => continue,
            };
            assert!(
                !cover.intersect(later.clip_rect).intersects(ink),
                "{state}: {text:?} is painted over at {ink:?}"
            );
        }
    }
}

#[test]
fn nothing_is_clipped_overlapping_or_covered() {
    for (sync, freeze) in [(false, false), (true, false), (false, true), (true, true)] {
        for scale in [1.0, 1.5, 2.0] {
            let state = format!("sync {sync}, freeze {freeze}, {scale}x");
            check_layout(&state, &still(&widest(sync, freeze), scale));
            check_layout(&state, &still(&scene(0, sync, freeze, 0.0), scale));
        }
    }
}

#[test]
fn map_stays_inside_its_panel_for_any_seed() {
    let map = Rect::from_min_size(pos2(16.0, 136.0), vec2(264.0, 296.0));
    for seed in (0..10_000).step_by(397) {
        let frame = still(&scene(seed, false, false, 1.0), 1.0);
        let mut marks = 0;
        for shape in &frame.shapes {
            if let Shape::Circle(c) = &shape.shape {
                if [PRISM, REVERSE].contains(&c.stroke.color) {
                    marks += 1;
                    let ring =
                        Rect::from_center_size(c.center, egui::Vec2::splat(c.radius * 2.0 + 2.0));
                    assert!(map.contains_rect(ring), "seed {seed}: {ring:?}");
                }
            }
        }
        // Eight lines and two legend dots
        assert_eq!(marks, LINES + 2, "seed {seed}");
    }
}

#[test]
fn controls_have_room_to_be_hit() {
    let frame = still(&SeedspaceParams::default(), 1.0);
    let hits = hits(&frame);
    let knobs: Vec<Id> = SeedspaceParams::default()
        .param_map()
        .into_iter()
        .filter(|(id, _, _)| !["seed", "freeze", "sync", "division"].contains(&id.as_str()))
        .map(|(id, _, _)| Id::new(id))
        .collect();
    assert_eq!(knobs.len(), 17);
    // Range handles and knob locks are smaller; both also work from the keyboard
    let owner = |id: Id| {
        knobs
            .iter()
            .copied()
            .find(|k| [k.with("lo"), k.with("hi"), k.with("lock")].contains(&id))
    };
    // Header 2, seed panel 4, time 2, and per knob: body, two handles, lock
    assert_eq!(hits.len(), 8 + knobs.len() * 4);
    for (n, (id, rect)) in hits.iter().enumerate() {
        let min = if owner(*id).is_some() { 16.0 } else { 32.0 };
        assert!(rect.width().min(rect.height()) >= min, "{id:?} {rect:?}");
        for (other, other_rect) in &hits[n + 1..] {
            let same_knob = owner(*other) == Some(*id);
            assert!(
                same_knob || !rect.shrink(0.5).intersects(other_rect.shrink(0.5)),
                "{rect:?} and {other_rect:?}"
            );
        }
    }
}

/// Every value the host was asked to set on `param`.
fn edits(param: ParamPtr, host: &Host) -> Vec<f32> {
    let log = host.0.lock().unwrap();
    assert!(log.iter().all(|(p, _)| *p == param), "edits another param");
    log.iter().map(|(_, v)| *v).collect()
}

fn assert_close(got: &[f32], want: &[f32]) {
    assert_eq!(got.len(), want.len(), "{got:?} instead of {want:?}");
    for (g, w) in got.iter().zip(want) {
        assert!((g - w).abs() < 1e-4, "{got:?} instead of {want:?}");
    }
}

#[test]
fn arrows_move_the_focused_knob() {
    let p = SeedspaceParams::default();
    let frame = still(&p, 1.0);
    for (id, ptr, step, fine) in [
        ("size", p.size.as_ptr(), 0.01, 0.001),
        ("key", p.key.as_ptr(), 1.0 / 11.0, 1.0 / 11.0),
    ] {
        let host = Host::default();
        let mut steps = click(center(Id::new(id), &frame));
        // Space must not count as the first half of a double click
        steps.push(key(egui::Key::Space, Default::default()));
        steps.push(key(egui::Key::Space, Default::default()));
        steps.push(key(egui::Key::ArrowUp, Default::default()));
        steps.push(key(egui::Key::ArrowRight, egui::Modifiers::SHIFT));
        steps.push(key(egui::Key::ArrowDown, Default::default()));
        run(&p, &host, 1.0, steps);
        // The host applies nothing, so each press starts from the same value
        let from = unsafe { ptr.unmodulated_normalized_value() };
        let want = [from + step, from + fine, (from - step).max(0.0)];
        assert_close(&edits(ptr, &host), &want);
    }
}

#[test]
fn shift_drag_is_ten_times_finer() {
    let p = SeedspaceParams::default();
    let c = center(Id::new("mix"), &still(&p, 1.0));
    for (modifiers, moved) in [(egui::Modifiers::NONE, 0.1), (egui::Modifiers::SHIFT, 0.01)] {
        let host = Host::default();
        let mut drag = at(c - vec2(0.0, 20.0));
        drag.0 = modifiers;
        run(
            &p,
            &host,
            1.0,
            vec![
                at(c),
                press(c, true),
                drag,
                press(c - vec2(0.0, 20.0), false),
            ],
        );
        assert_close(&edits(p.mix.as_ptr(), &host), &[0.3 + moved]);
    }
}

#[test]
fn arrows_move_a_dice_handle_and_space_locks() {
    let p = SeedspaceParams::default();
    let host = Host::default();
    let frame = still(&p, 1.0);
    let mut steps = click(center(Id::new("tone"), &frame));
    // Tab goes from the knob to its low handle, its high handle, then its lock
    steps.push(key(egui::Key::Tab, Default::default()));
    steps.push(Step::default());
    steps.push(key(egui::Key::ArrowUp, Default::default()));
    steps.push(key(egui::Key::Tab, Default::default()));
    steps.push(key(egui::Key::Tab, Default::default()));
    steps.push(key(egui::Key::Space, Default::default()));
    run(&p, &host, 1.0, steps);
    assert_eq!(read_dice(&p)["tone"], (0.01, 1.0, true));
    assert!(edits(p.tone.as_ptr(), &host).is_empty());
}

#[test]
fn dice_handle_drag_preserves_anchor_when_crossing() {
    let p = SeedspaceParams::default();
    write_dice(&p, "tone".to_string(), (0.2, 0.5, false));
    let frame = still(&p, 1.0);
    let knob_center = center(Id::new("tone"), &frame);
    let lo_pos = center(Id::new("tone").with("lo"), &frame);
    let host = Host::default();
    // Drag the low handle across the high handle (0.5 -> ~0.75 -> ~0.85); 0.5 must remain anchored.
    let target_a = knob_center + vec2(30.0, -5.0);
    let target_b = knob_center + vec2(26.0, 18.0);
    run(
        &p,
        &host,
        1.0,
        vec![
            at(lo_pos),
            press(lo_pos, true),
            at(target_a),
            at(target_b),
            press(target_b, false),
        ],
    );
    let (lo, hi, _) = read_dice(&p)["tone"];
    assert!((lo - 0.5).abs() < 1e-3, "expected anchor at 0.5, got ({lo}, {hi})");
    assert!(hi > 0.7, "expected high handle past 0.7, got ({lo}, {hi})");
}

#[test]
fn menus_show_every_entry() {
    let p = SeedspaceParams::default();
    let presets: Vec<&str> = PRESETS.iter().map(|(name, _)| *name).collect();
    for (pos, names) in [
        (pos2(392.0, 28.0), &presets[..]),
        (pos2(778.0, 170.0), Division::variants()),
    ] {
        let frame = run(&p, &Host::default(), 1.0, click(pos));
        let texts = texts(&frame.shapes);
        for name in names {
            let screen = Rect::from_min_size(Pos2::ZERO, SIZE);
            // Last, because the closed menu may show the same name underneath
            let (i, _, rect) = texts.iter().rfind(|(_, t, _)| t == name).expect(name);
            let clip = frame.shapes[*i].clip_rect.intersect(screen);
            assert!(
                clip.contains_rect(rect.shrink(1.0)),
                "{name}: {rect:?} in {clip:?}"
            );
        }
    }
}

#[test]
fn colors_have_enough_contrast() {
    let luminance = |c: Color32| {
        let [r, g, b, _] = egui::Rgba::from(c).to_array();
        0.2126 * r + 0.7152 * g + 0.0722 * b
    };
    let ratio = |a, b| {
        let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
        f32::max(a, b) / f32::min(a, b)
    };
    for (ink, ground, min) in [
        (TEXT, CONTROL, 4.5),
        (TEXT_DIM, PANEL, 4.5),
        (TEXT_DIM, CONTROL, 4.5),
        (RANGE, CONTROL, 4.5),
        (FREEZE, PANEL, 4.5),
        (BG, ACCENT, 4.5),
        (BG, FREEZE, 4.5),
        (BG, RANGE, 4.5),
        (ACCENT, PANEL, 3.0),
        (RANGE_IDLE, PANEL, 3.0),
    ] {
        assert!(
            ratio(ink, ground) >= min,
            "{ink:?} on {ground:?}: {}",
            ratio(ink, ground)
        );
    }
}

/// Share of the pixels close to one of the emphasis colors.
fn accent_share(image: &egui::ColorImage) -> f32 {
    let near = |p: &Color32| {
        [ACCENT, RANGE, RANGE_IDLE, FREEZE]
            .iter()
            .any(|a| (0..3).all(|i| p.to_array()[i].abs_diff(a.to_array()[i]) <= 24))
    };
    image.pixels.iter().filter(|p| near(p)).count() as f32 / image.pixels.len() as f32
}

#[test]
fn accents_stay_under_a_tenth_with_everything_on() {
    let share = accent_share(&rasterize(still(&widest(true, true), 1.0)));
    println!("accent share, everything on: {:.1}%", share * 100.0);
    assert!((0.005..0.10).contains(&share), "{share}");
}

#[test]
fn screenshot_keeps_accents_under_a_tenth_of_the_screen() {
    let update = std::env::var_os("UPDATE_SCREENSHOT").is_some();
    // 1x is enough to measure colors and four times quicker to draw
    let image = rasterize(still(&showcase(), if update { 2.0 } else { 1.0 }));
    let share = accent_share(&image);
    println!("accent share, screenshot: {:.1}%", share * 100.0);
    assert!((0.005..0.10).contains(&share), "{share}");
    if update {
        save(
            &image,
            concat!(env!("CARGO_MANIFEST_DIR"), "/docs/seedspace-ui.png"),
        );
    }
}
