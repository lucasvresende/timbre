use super::*;
const MINT: u32 = 0x67e2be;
const DIM: u32 = 0xa1aabb;
const PANEL: u32 = 0x1c222d;
const BAR_HEIGHT: f32 = 40.;

fn title_bar(maximized: bool) -> Div {
    let control = |id: &'static str, symbol: &'static str| {
        div()
            .id(id)
            .size(px(28.))
            .flex()
            .items_center()
            .justify_center()
            .rounded_full()
            .bg(rgb(0x2a3240))
            .cursor_pointer()
            .hover(move |d| d.bg(rgb(if id == "close" { 0xb43844 } else { 0x414c60 })))
            .child(symbol)
    };
    row()
        .absolute()
        .top_0()
        .left_0()
        .w_full()
        .h(px(BAR_HEIGHT))
        .bg(rgb(PANEL))
        .pl_5()
        .pr_3()
        .gap_2()
        .child(
            div()
                .flex_1()
                .h_full()
                .flex()
                .items_center()
                .text_sm()
                .child("Timbre")
                .on_mouse_down(MouseButton::Left, |e, w, _| {
                    if e.click_count == 2 {
                        w.zoom_window()
                    } else {
                        w.start_window_move()
                    }
                }),
        )
        .child(control("minimize", "−").on_click(|_, w, _| w.minimize_window()))
        .child(
            control("maximize", if maximized { "❐" } else { "□" })
                .on_click(|_, w, _| w.zoom_window()),
        )
        .child(control("close", "×").on_click(|_, w, _| w.remove_window()))
}

fn resize_edge(p: Point<Pixels>, size: Size<Pixels>) -> Option<ResizeEdge> {
    use ResizeEdge::*;
    let x = p.x < px(5.);
    let right = p.x > size.width - px(5.);
    let top = p.y < px(5.);
    let bottom = p.y > size.height - px(5.);
    match (x, right, top, bottom) {
        (true, _, true, _) => Some(TopLeft),
        (_, true, true, _) => Some(TopRight),
        (true, _, _, true) => Some(BottomLeft),
        (_, true, _, true) => Some(BottomRight),
        (true, _, _, _) => Some(Left),
        (_, true, _, _) => Some(Right),
        (_, _, true, _) => Some(Top),
        (_, _, _, true) => Some(Bottom),
        _ => None,
    }
}

fn time(sec: f64) -> String {
    let ms = (sec * 1000.).round() as u64;
    format!("{:02}:{:02}.{:03}", ms / 60000, ms / 1000 % 60, ms % 1000)
}
fn row() -> Div {
    div().flex().items_center().gap_1()
}
fn mono(s: String) -> Div {
    div()
        .font_family("DejaVu Sans Mono")
        .text_size(px(12.))
        .text_color(rgb(DIM))
        .child(s)
}
fn button(
    k: &'static str,
    label: impl Into<SharedString>,
    active: bool,
    cx: &Context<Player>,
) -> Stateful<Div> {
    div()
        .id(k)
        .cursor_pointer()
        .rounded_md()
        .px_2()
        .py_1()
        .text_size(px(13.))
        .text_color(rgb(if active { MINT } else { 0xc4ccda }))
        .when(active, |d| d.bg(rgb(0x203b38)))
        .hover(|d| d.bg(rgb(0x303846)))
        .child(label.into())
        .on_click(cx.listener(move |p, _, _, cx| {
            p.action(k);
            cx.notify()
        }))
}
impl Player {
    fn coords(&self, pt: Point<Pixels>) -> (f64, f64) {
        let b = self.plot.get();
        (
            ((pt.x - b.origin.x) / b.size.width).clamp(0., 1.) as f64,
            ((pt.y - b.origin.y) / b.size.height).clamp(0., 1.) as f64,
        )
    }
    fn inspect(&self) -> String {
        if !self.status.is_empty() {
            return self.status.clone();
        }
        let mode = self.s.mode;
        if self.len == 0. {
            return "MP3   WAV   FLAC   OGG   M4A   MP4   + more".into();
        }
        if mode == 2 && self.image.is_none() {
            return "Computing spectrogram…".into();
        }
        if let Some((x, y)) = self.hover {
            let c = self.s.config;
            let t = time(self.start + self.len * x);
            if mode == 0 {
                if let Some(v) = self.wave.get((x * 8191.) as usize) {
                    return format!("{}   {:.1} dBFS peak", t, 20. * v.max(1e-9).log10());
                }
            } else if mode == 1 {
                let i = c.bin(x, self.t.rate);
                if let Some(v) = self.spectrum().get(i) {
                    return format!(
                        "{:.1} Hz   {:.1} dBFS",
                        i as f64 * self.t.rate as f64 / c.n as f64,
                        v
                    );
                }
            } else if let Some(v) = self
                .map
                .get((y * (H - 1) as f64) as usize * W + (x * (W - 1) as f64) as usize)
            {
                return format!(
                    "{}   {:.0} Hz   {:.1} dBFS",
                    t,
                    c.hz(1. - y, self.t.rate),
                    v
                );
            }
        }
        if mode == 1 {
            format!(
                "0 – {} Hz   ·   −{} dBFS",
                self.t.rate / 2,
                self.s.config.range
            )
        } else if let Some((a, b)) = self.selection {
            format!("{} – {}", time(a), time(b))
        } else {
            "Click to seek   ·   Drag to select   ·   Scroll to pan".into()
        }
    }
    fn chart(&self, cx: &Context<Self>) -> impl IntoElement {
        let mode = self.s.mode;
        let plot = self.plot.clone();
        let wave = self.wave.clone();
        let db = self.spectrum().to_vec();
        let c = self.s.config;
        let rate = self.t.rate;
        let frac = |v: f64| ((v - self.start) / self.len) as f32;
        let play = frac(self.pos());
        let selection = self.selection.map(|(a, b)| (frac(a), frac(b)));
        let hover = self.hover;
        div()
            .id("plot")
            .relative()
            .flex_1()
            .w_full()
            .overflow_hidden()
            .bg(rgb(0x0e1118))
            .rounded_lg()
            .cursor(CursorStyle::Crosshair)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|p, e: &MouseDownEvent, _, cx| {
                    if p.s.mode != 1 && p.len > 0. {
                        p.drag = Some(p.start + p.len * p.coords(e.position).0);
                        p.selection = None;
                        p.looped = false;
                        cx.notify()
                    }
                }),
            )
            .on_mouse_move(cx.listener(|p, e: &MouseMoveEvent, _, cx| {
                let (x, y) = p.coords(e.position);
                p.hover = Some((x, y));
                if e.dragging()
                    && let Some(a) = p.drag
                {
                    let b = p.start + p.len * x;
                    if (a - b).abs() > p.len * 0.003 {
                        p.selection = Some((a.min(b), a.max(b)))
                    }
                }
                cx.notify()
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|p, _, _, cx| {
                    if let Some(a) = p.drag.take() {
                        p.seek(p.selection.map_or(a, |s| s.0));
                        cx.notify()
                    }
                }),
            )
            .on_mouse_up_out(MouseButton::Left, cx.listener(|p, _, _, _| p.drag = None))
            .on_hover(cx.listener(|p, h: &bool, _, cx| {
                if !h {
                    p.hover = None;
                    cx.notify()
                }
            }))
            .on_scroll_wheel(cx.listener(|p, e: &ScrollWheelEvent, _, cx| {
                if p.s.mode != 1 && p.len < p.t.duration {
                    let delta = e.delta.pixel_delta(px(30.));
                    p.start = (p.start - p.len * f32::from(delta.x + delta.y) as f64 / 500.)
                        .clamp(0., p.t.duration - p.len);
                    p.refresh();
                    cx.notify()
                }
            }))
            .when_some(self.image.clone(), |d, i| {
                d.child(img(i).absolute().size_full().object_fit(ObjectFit::Fill))
            })
            .child(
                canvas(
                    move |bounds, _, _| plot.set(bounds),
                    move |b, _, window, _| {
                        let w = f32::from(b.size.width);
                        let h = f32::from(b.size.height);
                        let mut rect = |x: f32, y: f32, dx: f32, dy: f32, color: u32| {
                            window.paint_quad(fill(
                                Bounds::new(b.origin + point(px(x), px(y)), size(px(dx), px(dy))),
                                rgba(color),
                            ))
                        };
                        for i in 1..10 {
                            rect(w * i as f32 / 10., 0., 1., h, 0x9eb1d015)
                        }
                        for i in 1..4 {
                            rect(0., h * i as f32 / 4., w, 1., 0x9eb1d015)
                        }
                        if mode == 0 && !wave.is_empty() {
                            let n = (w / 3.) as usize;
                            for i in 0..n {
                                let v = wave[i * wave.len() / n
                                    ..((i + 1) * wave.len() / n).max(i * wave.len() / n + 1)]
                                    .iter()
                                    .copied()
                                    .fold(0., f32::max);
                                let a = (v.min(1.).sqrt() * h * 0.46).max(1.);
                                rect(
                                    i as f32 * 3.,
                                    h / 2. - a,
                                    2.,
                                    2. * a,
                                    if (i as f32) < play * n as f32 {
                                        0x66e2bdff
                                    } else {
                                        0x8199cfff
                                    },
                                );
                            }
                        }
                        if mode == 1 && !db.is_empty() {
                            let n = (w / 3.) as usize;
                            for i in 0..n {
                                let a = c.bin(i as f64 / n as f64, rate);
                                let z = c.bin((i + 1) as f64 / n as f64, rate);
                                let v = db[a..=z].iter().copied().fold(-180., f32::max);
                                let height = h * (1. + v / c.range as f32).clamp(0., 1.);
                                rect(i as f32 * 3., h - height, 2., height, 0x65dfbaff)
                            }
                        }
                        if mode != 1 {
                            if let Some((a, z)) = selection {
                                rect(a * w, 0., (z - a) * w, h, 0x6eeaca44)
                            }
                            if (0.0..=1.).contains(&play) {
                                rect(play * w, 0., 2., h, 0xf2fafaff);
                                rect(play * w - 3., 0., 8., 6., 0xf2fafaff)
                            }
                        }
                        if let Some((x, y)) = hover {
                            rect(w * x as f32, 0., 1., h, 0xffffff66);
                            if mode == 2 {
                                rect(0., h * y as f32, w, 1., 0xffffff66)
                            }
                        }
                    },
                )
                .size_full(),
            )
            .when(mode != 0 && rate > 0, |d| {
                d.children((1..=4).map(|i| {
                    let x = i as f32 / 5.;
                    let label = mono(format!("{:.0} Hz", c.hz(x as f64, rate)))
                        .absolute()
                        .text_size(px(10.))
                        .px_1()
                        .bg(rgba(0x0e1118bb));
                    if mode == 1 {
                        label.left(relative(x)).bottom(px(4.))
                    } else {
                        label.top(relative(1. - x)).left(px(4.))
                    }
                }))
            })
            .when(self.len == 0., |d| {
                d.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .flex_col()
                        .items_center()
                        .justify_center()
                        .gap_3()
                        .child(div().text_xl().child("Drop audio here"))
                        .child(button("Open empty", "Choose files", true, cx)),
                )
            })
    }
    fn popup(&self, bar: f32, cx: &Context<Self>) -> Stateful<Div> {
        let mut d =
            div()
                .id("popup")
                .absolute()
                .top(px(56. + bar))
                .right(px(20.))
                .w(px(300.))
                .max_h(px(310.))
                .overflow_y_scroll()
                .occlude()
                .bg(rgb(PANEL))
                .border_1()
                .border_color(rgb(0x394253))
                .shadow_lg()
                .rounded_lg()
                .p_3()
                .text_sm()
                .child(div().mb_2().text_color(rgb(MINT)).child(
                    ["", "Playback queue", "Analysis settings", "Recent files"][self.panel],
                ));
        if self.panel == 2 {
            let c = self.s.config;
            for (k, v) in [
                ("FFT", c.n.to_string()),
                (
                    "Window",
                    ["Hann", "Hamming", "Rectangular"][c.window].into(),
                ),
                ("Channel", ["Mix", "Left", "Right"][c.channel].into()),
                ("Scale", if c.log { "Logarithmic" } else { "Linear" }.into()),
                ("Floor", format!("−{} dB", c.range)),
                ("Palette", if c.fire { "Ember" } else { "Lagoon" }.into()),
            ] {
                d = d.child(
                    row()
                        .justify_between()
                        .child(k)
                        .child(button(k, v, false, cx)),
                )
            }
        } else {
            let files = if self.panel == 1 {
                &self.tracks
            } else {
                &self.s.recent
            };
            if files.is_empty() {
                d = d.child("No files yet")
            }
            for (i, path) in files.iter().enumerate() {
                let path = path.clone();
                d = d.child(
                    div()
                        .id(i)
                        .p_2()
                        .truncate()
                        .cursor_pointer()
                        .when(self.panel == 1 && i == self.index, |d| {
                            d.text_color(rgb(MINT))
                        })
                        .hover(|d| d.bg(rgb(0x313c4e)))
                        .child(name(&path))
                        .on_click(cx.listener(move |p, _, _, cx| {
                            if p.panel == 1 {
                                p.open(i)
                            } else {
                                p.add(vec![path.clone()])
                            }
                            p.panel = 0;
                            cx.notify()
                        })),
                )
            }
        }
        d
    }
}
impl Render for Player {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = w.viewport_size();
        let dims = (f32::from(size.width), f32::from(size.height));
        let client =
            matches!(w.window_decorations(), Decorations::Client { .. }) && !w.is_fullscreen();
        let bar = if client { BAR_HEIGHT } else { 0. };
        let maximized = w.is_maximized();
        if !maximized && !w.is_fullscreen() && dims != (self.s.width, self.s.height) {
            (self.s.width, self.s.height) = dims;
            self.dirty = true
        }
        let mode = self.s.mode;
        let title = if self.len == 0. {
            "Timbre".into()
        } else {
            name(&self.t.file)
        };
        div()
            .track_focus(&self.focus)
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .p_5()
            .pt(px(20. + bar))
            .when(client, |d| d.child(title_bar(maximized)))
            .when(client && !maximized, |d| {
                d.on_mouse_down(MouseButton::Left, move |e, w, _| {
                    if let Some(edge) = resize_edge(e.position, size) {
                        w.start_window_resize(edge)
                    }
                })
            })
            .gap_3()
            .bg(rgb(0x141923))
            .text_color(rgb(0xf1f4fc))
            .font_family("DejaVu Sans")
            .on_key_down(cx.listener(|p, e: &KeyDownEvent, _, cx| {
                let m = e.keystroke.modifiers;
                let key = e.keystroke.key.as_str();
                let step = if m.shift { 0.01 } else { 5. };
                match key {
                    "space" => p.action("PlayPause"),
                    "left" => p.seek(p.pos() - step),
                    "right" => p.seek(p.pos() + step),
                    "1" => p.action("Waveform"),
                    "2" => p.action("Spectrum"),
                    "3" => p.action("Spectrogram"),
                    "l" => p.action("Loop"),
                    "+" | "=" => p.action("+"),
                    "-" => p.action("-"),
                    "o" if m.control => p.action("Open"),
                    "e" if m.control => p.action("Export"),
                    "," if m.control => p.action("Settings"),
                    "escape" => {
                        p.panel = 0;
                        p.status.clear()
                    }
                    _ => return,
                }
                cx.notify()
            }))
            .on_drop(cx.listener(|p, e: &ExternalPaths, _, cx| {
                p.add(e.paths().to_vec());
                cx.notify()
            }))
            .child(
                row()
                    .justify_between()
                    .child(
                        div()
                            .flex_1()
                            .overflow_hidden()
                            .child(
                                div()
                                    .text_lg()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .truncate()
                                    .child(title),
                            )
                            .child(mono(self.t.description.clone())),
                    )
                    .child(
                        row()
                            .child(button("Open", "+ Open", false, cx))
                            .child(button("Recent", "Recent", self.panel == 3, cx))
                            .child(button(
                                "Queue",
                                format!("Queue  {}", self.tracks.len()),
                                self.panel == 1,
                                cx,
                            ))
                            .child(button("Settings", "Settings", self.panel == 2, cx)),
                    ),
            )
            .child(
                row()
                    .justify_between()
                    .child(
                        row().children(
                            ["Waveform", "Spectrum", "Spectrogram"]
                                .into_iter()
                                .enumerate()
                                .map(|(i, k)| button(k, k, mode == i, cx)),
                        ),
                    )
                    .child(
                        row()
                            .when(mode != 1, |d| {
                                d.child(button("-", "−", false, cx))
                                    .child(button("Fit", "Fit", false, cx))
                                    .child(button("+", "+", false, cx))
                            })
                            .when(mode != 0, |d| {
                                d.child(button("Export", "Export", false, cx))
                            }),
                    ),
            )
            .child(self.chart(cx))
            .child(
                row()
                    .justify_between()
                    .child(mono(time(self.pos())).text_color(rgb(MINT)))
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(DIM))
                            .truncate()
                            .child(self.inspect()),
                    )
                    .child(mono(time(self.t.duration))),
            )
            .child(
                row()
                    .justify_between()
                    .pt_2()
                    .border_t_1()
                    .border_color(rgb(0x2d3541))
                    .child(
                        row()
                            .child(button("Shuffle", "Shuffle", self.shuffle, cx))
                            .child(button("Repeat", "Repeat", self.repeat, cx))
                            .child(button("Loop", "Loop", self.looped, cx)),
                    )
                    .child(
                        row()
                            .gap_3()
                            .child(button("Previous", "◀◀", false, cx))
                            .child(
                                button(
                                    "PlayPause",
                                    if self.player.is_some() { "Ⅱ" } else { "▶" },
                                    false,
                                    cx,
                                )
                                .bg(rgb(MINT))
                                .text_color(rgb(0x102323))
                                .rounded_full()
                                .size(px(44.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_lg()
                                .hover(|d| d.bg(rgb(0x96f6d5))),
                            )
                            .child(button("Next", "▶▶", false, cx)),
                    )
                    .child(
                        row()
                            .child(button("Speed", format!("{}×", self.speed), false, cx))
                            .child(button("Softer", "−", false, cx))
                            .child(mono(format!("Vol {}%", self.s.volume)))
                            .child(button("Louder", "+", false, cx)),
                    ),
            )
            .when(self.panel != 0, |d| d.child(self.popup(bar, cx)))
    }
}
