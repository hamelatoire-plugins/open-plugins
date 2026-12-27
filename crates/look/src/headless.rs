//! Runs an editor without a window or a host, for tests and screenshots.

use egui::epaint::{ImageData, Mesh, Primitive};
use egui::output::OutputEvent;
use egui::{Color32, Event, Key, Modifiers, Pos2, RawInput, Rect, Shape, TextureId, Ui, Vec2};
use nice_plug::context::gui::{GuiContext, GuiContextInner};
use nice_plug::context::PluginApi;
use nice_plug::prelude::{ParamPtr, PluginState};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Pixels per point in a picture, as on a high-density screen.
const SCALE: f32 = 2.0;

/// What a control asked the host for, in order.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Gesture {
    Begin,
    Set(f32),
    End,
}

/// A host that sets the parameter it's asked to, and keeps the gestures.
#[derive(Default)]
struct Host {
    gestures: Mutex<Vec<Gesture>>,
}

impl Host {
    fn keep(&self, gesture: Gesture) {
        self.gestures.lock().unwrap().push(gesture);
    }
}

impl GuiContextInner for Host {
    fn plugin_api(&self) -> PluginApi {
        PluginApi::Clap
    }

    unsafe fn raw_begin_set_parameter(&self, _param: ParamPtr) {
        self.keep(Gesture::Begin);
    }

    unsafe fn raw_set_parameter_normalized(&self, param: ParamPtr, normalized: f32) {
        // SAFETY: the caller's parameter outlives the call, and nothing else uses it meanwhile.
        unsafe { param._internal_set_normalized_value(normalized) };
        self.keep(Gesture::Set(normalized));
    }

    unsafe fn raw_end_set_parameter(&self, _param: ParamPtr) {
        self.keep(Gesture::End);
    }

    fn get_state(&self) -> PluginState {
        unimplemented!("the headless host saves no state")
    }

    fn set_state(&self, _state: PluginState) {}

    fn request_restart(&self) {}
}

/// An egui context of a fixed size, the host its controls talk to, and what it last drew.
pub struct Headless {
    ctx: egui::Context,
    host: Arc<Host>,
    size: Vec2,
    time: f64,
    textures: HashMap<TextureId, (usize, Vec<Color32>)>,
    drawn: Vec<egui::ClippedPrimitive>,
    /// Each text of the last frame, and where its ink is.
    texts: Vec<(String, Rect)>,
    focused: Option<String>,
}

impl Headless {
    /// A window `width` by `height` points.
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            ctx: egui::Context::default(),
            host: Arc::default(),
            size: Vec2::new(width, height),
            time: 0.0,
            textures: HashMap::new(),
            drawn: Vec::new(),
            texts: Vec::new(),
            focused: None,
        }
    }

    pub fn ctx(&self) -> &egui::Context {
        &self.ctx
    }

    pub fn gui(&self) -> GuiContext {
        GuiContext::new(self.host.clone())
    }

    /// What the controls asked the host for since this was last called.
    pub fn take_gestures(&self) -> Vec<Gesture> {
        std::mem::take(&mut self.host.gestures.lock().unwrap())
    }

    /// The name egui gave for the control that last took the keyboard focus.
    pub fn focused(&self) -> Option<&str> {
        self.focused.as_deref()
    }

    /// Runs one frame, a sixtieth of a second after the last. Panics if two controls share an ID,
    /// since dragging one would move the other.
    pub fn frame(&mut self, events: Vec<Event>, ui: impl FnMut(&mut Ui)) {
        self.time += 1.0 / 60.0;
        let mut input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)),
            time: Some(self.time),
            events,
            focused: true,
            ..Default::default()
        };
        input.viewports.entry(input.viewport_id).or_default().native_pixels_per_point = Some(SCALE);
        let mut output = self.ctx.run_ui(input, ui);
        for (id, deltas) in &output.textures_delta.set {
            for delta in deltas {
                self.upload(*id, delta);
            }
        }
        output.textures_delta.clear();
        for event in &output.platform_output.events {
            if let OutputEvent::FocusGained(info) = event {
                self.focused.clone_from(&info.label);
            }
        }
        for shape in &output.shapes {
            assert_no_id_clash(&shape.shape);
        }
        self.texts.clear();
        for shape in &output.shapes {
            collect_texts(&shape.shape, shape.clip_rect, &mut self.texts);
        }
        self.drawn = self.ctx.tessellate(output.shapes, output.pixels_per_point);
    }

    /// Presses and releases a key, then runs a frame for what it changed.
    pub fn press(&mut self, key: Key, modifiers: Modifiers, mut ui: impl FnMut(&mut Ui)) {
        let event = |pressed| Event::Key { key, physical_key: None, pressed, repeat: false, modifiers };
        self.frame(vec![Event::ModifiersChanged(modifiers), event(true)], &mut ui);
        self.frame(vec![event(false), Event::ModifiersChanged(Modifiers::NONE)], &mut ui);
    }

    /// The names of the controls Tab reaches, in order, until it comes round again. A control that
    /// gives egui no name is an empty one.
    pub fn tab_through(&mut self, mut ui: impl FnMut(&mut Ui)) -> Vec<String> {
        let (mut ids, mut names) = (Vec::new(), Vec::new());
        // Far more controls than a window has, in case the focus never comes round.
        for _ in 0..500 {
            self.focused = None;
            self.press(Key::Tab, Modifiers::NONE, &mut ui);
            let id = self.ctx.memory(|m| m.focused());
            if ids.contains(&id) {
                break;
            }
            ids.push(id);
            names.push(self.focused.clone().unwrap_or_default());
        }
        names
    }

    fn upload(&mut self, id: TextureId, delta: &egui::epaint::ImageDelta) {
        let ImageData::Color(image) = &delta.image;
        let [width, height] = image.size;
        match delta.pos {
            None => {
                self.textures.insert(id, (width, image.pixels.clone()));
            }
            Some([x, y]) => {
                let (stride, pixels) = self.textures.get_mut(&id).expect("egui updates only textures it has made");
                for row in 0..height {
                    let to = (y + row) * *stride + x;
                    pixels[to..to + width].copy_from_slice(&image.pixels[row * width..(row + 1) * width]);
                }
            }
        }
    }

    /// The texts of the last frame that are drawn over each other or run off the window, in words.
    pub fn crowded(&self) -> Vec<String> {
        let window = Rect::from_min_size(Pos2::ZERO, self.size);
        let mut found = Vec::new();
        for (i, (text, ink)) in self.texts.iter().enumerate() {
            if !window.contains_rect(*ink) {
                found.push(format!("{text:?} runs off the window"));
            }
            for (other, other_ink) in &self.texts[i + 1..] {
                // Neighbours may touch: letters are allowed a point of overlap.
                let shared = ink.intersect(*other_ink);
                if shared.width() > 1.0 && shared.height() > 1.0 {
                    found.push(format!("{text:?} and {other:?} overlap"));
                }
            }
        }
        found
    }

    /// Writes the last frame to `<name>.png` in the folder `LOOK_PICTURES` names, or does nothing
    /// without that variable, so a plugin's test of its window can also take its screenshot. Panics
    /// if the frame is [`Self::crowded`], with or without the variable.
    pub fn picture(&self, name: &str) {
        assert!(self.crowded().is_empty(), "{name}: {}", self.crowded().join(", "));
        if let Some(folder) = std::env::var_os("LOOK_PICTURES") {
            let path = std::path::Path::new(&folder).join(format!("{name}.png"));
            std::fs::write(&path, self.png()).unwrap_or_else(|e| panic!("couldn't write {}: {e}", path.display()));
        }
    }

    /// The last frame as a PNG, at two pixels a point.
    pub fn png(&self) -> Vec<u8> {
        let (width, height) = ((self.size.x * SCALE) as usize, (self.size.y * SCALE) as usize);
        let mut pixels = vec![[0.0_f32; 3]; width * height];
        for primitive in &self.drawn {
            if let Primitive::Mesh(mesh) = &primitive.primitive {
                if let Some((stride, texture)) = self.textures.get(&mesh.texture_id) {
                    draw(&mut pixels, width, height, primitive.clip_rect, mesh, *stride, texture);
                }
            }
        }
        let bytes: Vec<u8> = pixels.iter().flatten().map(|v| v.round().clamp(0.0, 255.0) as u8).collect();
        let mut out = Vec::new();
        let mut encoder = png::Encoder::new(&mut out, width as u32, height as u32);
        encoder.set_color(png::ColorType::Rgb);
        encoder.set_depth(png::BitDepth::Eight);
        encoder.write_header().and_then(|mut w| w.write_image_data(&bytes)).expect("writing to memory doesn't fail");
        out
    }
}

/// egui paints a warning, "First use of widget ID", over controls that share one.
fn assert_no_id_clash(shape: &Shape) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(assert_no_id_clash),
        Shape::Text(text) => assert!(!text.galley.text().contains(" use of "), "two controls share an ID: {}", text.galley.text()),
        _ => {}
    }
}

/// Adds the texts in a shape that show inside `clip`.
fn collect_texts(shape: &Shape, clip: Rect, texts: &mut Vec<(String, Rect)>) {
    match shape {
        Shape::Vec(shapes) => shapes.iter().for_each(|shape| collect_texts(shape, clip, texts)),
        Shape::Text(text) => {
            let ink = text.galley.mesh_bounds.translate(text.pos.to_vec2());
            if ink.is_positive() && clip.intersect(ink).is_positive() {
                texts.push((text.galley.text().to_owned(), ink));
            }
        }
        _ => {}
    }
}

/// Paints a mesh as egui's own renderers do: the texture times the vertex colour, both with
/// premultiplied alpha, blended in gamma space.
fn draw(pixels: &mut [[f32; 3]], width: usize, height: usize, clip: Rect, mesh: &Mesh, stride: usize, texture: &[Color32]) {
    let rows = texture.len() / stride;
    let texel = |x: isize, y: isize| {
        let (x, y) = (x.clamp(0, stride as isize - 1) as usize, y.clamp(0, rows as isize - 1) as usize);
        texture[y * stride + x].to_array().map(|v| v as f32)
    };
    let edge = |a: Pos2, b: Pos2, p: Pos2| (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    for triangle in mesh.indices.as_chunks::<3>().0 {
        let mut v = triangle.map(|i| mesh.vertices[i as usize]);
        let mut p = v.map(|v| Pos2::new(v.pos.x * SCALE, v.pos.y * SCALE));
        let mut area = edge(p[0], p[1], p[2]);
        if area == 0.0 {
            continue;
        }
        if area < 0.0 {
            v.swap(1, 2);
            p.swap(1, 2);
            area = -area;
        }
        // Two triangles that share an edge don't both paint a pixel on it.
        let owns = |a: Pos2, b: Pos2| b.y < a.y || (b.y == a.y && b.x > a.x);
        let bounds = Rect::from_points(&p).intersect(Rect::from_min_max(
            Pos2::new((clip.min.x * SCALE).round(), (clip.min.y * SCALE).round()),
            Pos2::new((clip.max.x * SCALE).round(), (clip.max.y * SCALE).round()),
        ));
        let (left, right) = (bounds.left().floor().max(0.0) as usize, (bounds.right().ceil().max(0.0) as usize).min(width));
        let (top, bottom) = (bounds.top().floor().max(0.0) as usize, (bounds.bottom().ceil().max(0.0) as usize).min(height));
        // Most of a window is flat fills, which need no sampling.
        let flat = v[1..].iter().all(|other| (other.uv, other.color) == (v[0].uv, v[0].color)).then(|| {
            let texel = texel((v[0].uv.x * stride as f32) as isize, (v[0].uv.y * rows as f32) as isize);
            let color = v[0].color.to_array();
            [0, 1, 2, 3].map(|c| texel[c] * color[c] as f32 / 255.0)
        });
        for y in top..bottom {
            for x in left..right {
                let at = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                let sides = [(1, 2), (2, 0), (0, 1)].map(|(a, b)| (edge(p[a], p[b], at), owns(p[a], p[b])));
                if !bounds.contains(at) || sides.iter().any(|&(w, owned)| w < 0.0 || (w == 0.0 && !owned)) {
                    continue;
                }
                let pixel = &mut pixels[y * width + x];
                if let Some(color) = flat {
                    for c in 0..3 {
                        pixel[c] = color[c] + pixel[c] * (1.0 - color[3] / 255.0);
                    }
                    continue;
                }
                let weights = sides.map(|(w, _)| w / area);
                let blend = |f: fn(&egui::epaint::Vertex) -> f32| (0..3).map(|i| weights[i] * f(&v[i])).sum::<f32>();
                let (u, w) = (blend(|v| v.uv.x) * stride as f32 - 0.5, blend(|v| v.uv.y) * rows as f32 - 0.5);
                let (fx, fy) = (u - u.floor(), w - w.floor());
                let (x0, y0) = (u.floor() as isize, w.floor() as isize);
                let corners = [texel(x0, y0), texel(x0 + 1, y0), texel(x0, y0 + 1), texel(x0 + 1, y0 + 1)];
                let color = [blend(|v| v.color.r() as f32), blend(|v| v.color.g() as f32), blend(|v| v.color.b() as f32)];
                let alpha = blend(|v| v.color.a() as f32);
                let sample = |c: usize| {
                    let upper = corners[0][c] * (1.0 - fx) + corners[1][c] * fx;
                    let lower = corners[2][c] * (1.0 - fx) + corners[3][c] * fx;
                    (upper * (1.0 - fy) + lower * fy) / 255.0
                };
                let keep = 1.0 - sample(3) * alpha / 255.0;
                for c in 0..3 {
                    pixel[c] = sample(c) * color[c] + pixel[c] * keep;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_over_each_other_or_off_the_window_are_crowded() {
        let crowded = |places: [f32; 2]| {
            let mut window = Headless::new(200.0, 40.0);
            window.frame(vec![], |ui| {
                for (x, text) in places.into_iter().zip(["left", "right"]) {
                    ui.painter().text(Pos2::new(x, 10.0), egui::Align2::LEFT_TOP, text, egui::FontId::proportional(14.0), Color32::WHITE);
                }
            });
            window.crowded()
        };
        assert_eq!(crowded([10.0, 60.0]), Vec::<String>::new());
        assert_eq!(crowded([10.0, 20.0]), ["\"left\" and \"right\" overlap"]);
        assert_eq!(crowded([10.0, 190.0]), ["\"right\" runs off the window"]);
    }

    #[test]
    #[should_panic(expected = "two controls share an ID")]
    fn two_controls_with_one_id_are_caught() {
        Headless::new(100.0, 100.0).frame(vec![], |ui| {
            for x in [0.0, 50.0] {
                let rect = Rect::from_min_size(Pos2::new(x, 40.0), Vec2::splat(20.0));
                ui.interact(rect, egui::Id::unique("knob"), egui::Sense::click());
            }
        });
    }
}
