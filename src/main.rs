mod audio;
mod ui;
use audio::*;
use gpui::{prelude::*, *};
use rand::Rng;
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::PathBuf,
    process::{Command, Stdio},
    sync::{
        Arc,
        mpsc::{Receiver, Sender, channel},
    },
    time::{Duration, Instant},
};
fn home() -> PathBuf {
    std::env::var_os("HOME").unwrap().into()
}
fn prefs() -> PathBuf {
    home().join(".config/timbre/settings.json")
}
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(default)]
struct Settings {
    volume: u8,
    config: Config,
    mode: usize,
    recent: Vec<PathBuf>,
    width: f32,
    height: f32,
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            volume: 75,
            config: Config::default(),
            mode: 0,
            recent: vec![],
            width: 900.,
            height: 510.,
        }
    }
}
enum Event {
    Open(Vec<PathBuf>),
    Media(String),
    Status(String),
}
struct Player {
    s: Settings,
    focus: FocusHandle,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    bridge: Option<Process>,
    tracks: Vec<PathBuf>,
    index: usize,
    t: Track,
    player: Option<Process>,
    base: f64,
    clock: Instant,
    speed: f64,
    shuffle: bool,
    repeat: bool,
    looped: bool,
    selection: Option<(f64, f64)>,
    drag: Option<f64>,
    hover: Option<(f64, f64)>,
    start: f64,
    len: f64,
    job: Option<Job>,
    wave: Arc<Vec<f32>>,
    frames: Vec<(f64, Vec<f32>)>,
    map: Vec<f32>,
    image: Option<Arc<Image>>,
    png: Vec<u8>,
    panel: usize,
    status: String,
    plot: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    dirty: bool,
}
impl Player {
    fn new(s: Settings, focus: FocusHandle) -> Self {
        let (tx, rx) = channel();
        let mut bridge = Command::new("/usr/bin/python3")
            .args(["-u", "-c", include_str!("media.py")])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .ok()
            .map(Process);
        if let Some(proc) = bridge.as_mut() {
            let out = proc.0.stdout.take().unwrap();
            let events = tx.clone();
            std::thread::spawn(move || {
                for line in BufReader::new(out).lines().map_while(Result::ok) {
                    if events.send(Event::Media(line)).is_err() {
                        break;
                    }
                }
            });
        }
        Self {
            s,
            focus,
            tx,
            rx,
            bridge,
            tracks: vec![],
            index: 0,
            t: Track::default(),
            player: None,
            base: 0.,
            clock: Instant::now(),
            speed: 1.,
            shuffle: false,
            repeat: false,
            looped: false,
            selection: None,
            drag: None,
            hover: None,
            start: 0.,
            len: 0.,
            job: None,
            wave: Arc::default(),
            frames: vec![],
            map: vec![],
            image: None,
            png: vec![],
            panel: 0,
            status: String::new(),
            plot: Default::default(),
            dirty: false,
        }
    }
    fn save(&self) {
        let path = prefs();
        let _ = fs::create_dir_all(path.parent().unwrap());
        if let Ok(data) = serde_json::to_vec_pretty(&self.s) {
            let _ = fs::write(path, data);
        }
    }
    fn add(&mut self, paths: Vec<PathBuf>) {
        if paths.is_empty() {
            return;
        }
        let i = self.tracks.len();
        self.tracks.extend(paths);
        self.panel = 0;
        self.open(i);
    }
    fn open(&mut self, i: usize) {
        let Some(path) = self.tracks.get(i) else {
            return;
        };
        let Some(t) = probe(path) else {
            self.status = format!("Cannot read audio in {}", name(path));
            return;
        };
        self.index = i;
        self.t = t;
        self.s.recent.retain(|p| p != &self.t.file);
        self.s.recent.insert(0, self.t.file.clone());
        self.s.recent.truncate(10);
        self.dirty = true;
        self.start = 0.;
        self.len = self.t.duration;
        self.selection = None;
        self.looped = false;
        self.status.clear();
        self.hover = None;
        self.restart(0., true);
        self.refresh();
    }
    fn pos(&self) -> f64 {
        (self.base
            + if self.player.is_some() {
                self.clock.elapsed().as_secs_f64() * self.speed
            } else {
                0.
            })
        .min(self.t.duration)
    }
    fn restart(&mut self, pos: f64, playing: bool) {
        self.player = None;
        self.base = pos.clamp(0., self.t.duration);
        if playing && self.t.duration > 0. {
            let (a, b) = self
                .selection
                .filter(|_| self.looped)
                .unwrap_or((0., self.t.duration));
            if self.base < a || self.base >= b {
                self.base = a;
            }
            match play(&self.t, self.base, b, self.speed, self.s.volume) {
                Ok(p) => self.player = Some(p),
                Err(e) => self.status = e.to_string(),
            }
            self.clock = Instant::now();
        }
        if self.s.mode == 1 && self.frames.first().is_some_and(|(a, _)| self.base < *a) {
            self.refresh();
        }
        if let Some(input) = self.bridge.as_mut().and_then(|p| p.0.stdin.as_mut()) {
            let _ = writeln!(
                input,
                "{}",
                if self.player.is_some() {
                    "Playing"
                } else {
                    "Paused"
                }
            );
        }
    }
    fn seek(&mut self, p: f64) {
        self.restart(p, self.player.is_some());
        if self.s.mode == 1 {
            self.refresh()
        }
    }
    fn next(&mut self, prev: bool) {
        let n = self.tracks.len();
        if n == 0 {
            return;
        }
        let delta = if prev {
            n - 1
        } else if self.shuffle && n > 1 {
            rand::thread_rng().gen_range(1..n)
        } else {
            1
        };
        self.open((self.index + delta) % n)
    }
    fn refresh(&mut self) {
        self.job = None;
        self.frames.clear();
        self.map.clear();
        self.image = None;
        self.png.clear();
        self.wave = Arc::default();
        if self.len <= 0. {
            return;
        }
        let (a, d) = if self.s.mode == 1 {
            (self.pos().min((self.t.duration - 0.05).max(0.)), 4.)
        } else {
            (self.start, self.len)
        };
        self.job = Some(analyze(self.t.clone(), self.s.config, self.s.mode, a, d));
    }
    fn spectrum(&self) -> &[f32] {
        let p = self.pos();
        self.frames
            .get(
                self.frames
                    .partition_point(|(x, _)| *x <= p)
                    .saturating_sub(1),
            )
            .map_or(&[], |(_, v)| v)
    }
    fn tick(&mut self) -> bool {
        let mut update = self.player.is_some();
        while let Ok(e) = self.rx.try_recv() {
            update = true;
            match e {
                Event::Open(v) => self.add(v),
                Event::Media(k) => self.action(&k),
                Event::Status(s) => self.status = s,
            }
        }
        if let Some(p) = &mut self.player
            && let Ok(Some(result)) = p.0.try_wait()
        {
            self.player = None;
            if !result.success() {
                self.status = "Playback failed · check audio output".into();
                self.restart(self.base, false)
            } else if self.looped {
                self.restart(self.selection.unwrap().0, true)
            } else if self.repeat {
                self.restart(0., true)
            } else if self.index + 1 < self.tracks.len() || self.shuffle {
                self.next(false)
            } else {
                self.restart(0., false)
            }
        }
        if let Some(job) = &self.job {
            for data in job.rx.try_iter() {
                update = true;
                match data {
                    Data::Wave(v) => self.wave = Arc::new(v),
                    Data::Spectrum(t, v) => self.frames.push((t, v)),
                    Data::Map(v, p) => {
                        self.map = v;
                        self.image = Some(Arc::new(Image::from_bytes(ImageFormat::Png, p.clone())));
                        self.png = p
                    }
                    Data::Error => self.status = "Analysis failed".into(),
                }
            }
        }
        if self.s.mode == 1
            && self.frames.len() >= 119
            && self.player.is_some()
            && self
                .frames
                .last()
                .is_some_and(|(x, _)| self.pos() > *x && *x + 0.05 < self.t.duration)
        {
            self.refresh()
        }
        if self.dirty {
            self.save();
            self.dirty = false
        }
        update
    }
    fn dialog(&mut self, export: bool) {
        let tx = self.tx.clone();
        let mut cmd = Command::new("/usr/bin/zenity");
        cmd.arg("--file-selection");
        let mut bytes = vec![];
        if export {
            if self.s.mode == 2 && !self.png.is_empty() {
                bytes = self.png.clone();
                cmd.arg("--filename=spectrogram.png");
            } else if self.s.mode == 1 && !self.spectrum().is_empty() {
                bytes.extend(b"frequency_hz,amplitude_dbfs\n");
                for (i, v) in self.spectrum().iter().enumerate() {
                    let _ = writeln!(
                        bytes,
                        "{},{}",
                        i as f64 * self.t.rate as f64 / self.s.config.n as f64,
                        v
                    );
                }
                cmd.arg("--filename=spectrum.csv");
            } else {
                self.status = "Select Spectrum or Spectrogram and wait for analysis".into();
                return;
            }
            cmd.args(["--save", "--confirm-overwrite"]);
        } else {
            cmd.args(["--multiple", "--separator=\n"]);
        }
        std::thread::spawn(move || {
            let event = match cmd.output() {
                Ok(o) if o.status.success() => {
                    let paths = String::from_utf8_lossy(&o.stdout);
                    if export {
                        Event::Status(match fs::write(paths.trim_end(), bytes) {
                            Ok(_) => "Exported".into(),
                            Err(e) => e.to_string(),
                        })
                    } else {
                        Event::Open(paths.lines().map(PathBuf::from).collect())
                    }
                }
                Ok(_) => return,
                Err(e) => Event::Status(e.to_string()),
            };
            let _ = tx.send(event);
        });
    }
    fn zoom(&mut self, factor: f64) {
        if self.len == 0. || self.s.mode == 1 {
            return;
        }
        let center = if (self.start..=self.start + self.len).contains(&self.pos()) {
            self.pos()
        } else {
            self.start + self.len / 2.
        };
        self.len = (self.len * factor).max(0.01).min(self.t.duration);
        self.start = (center - self.len / 2.).clamp(0., self.t.duration - self.len);
        self.refresh()
    }
    fn action(&mut self, k: &str) {
        self.status.clear();
        match k {
            "Open" | "Open empty" => self.dialog(false),
            "Export" => self.dialog(true),
            "PlayPause" | "Play" | "Pause" | "Stop" => {
                if self.len == 0. {
                    self.dialog(false)
                } else {
                    self.restart(
                        if k == "Stop" { 0. } else { self.pos() },
                        k == "Play" || k == "PlayPause" && self.player.is_none(),
                    )
                }
            }
            "Next" => self.next(false),
            "Previous" => self.next(true),
            "Shuffle" => self.shuffle = !self.shuffle,
            "Repeat" => self.repeat = !self.repeat,
            "Loop" => {
                if let Some((a, _)) = self.selection {
                    self.looped = !self.looped;
                    self.restart(
                        if self.looped { a } else { self.pos() },
                        self.player.is_some(),
                    )
                } else {
                    self.status = "Drag across the waveform to select a loop".into()
                }
            }
            "Queue" | "Settings" | "Recent" => {
                let panel = match k {
                    "Queue" => 1,
                    "Settings" => 2,
                    _ => 3,
                };
                self.panel = if self.panel == panel { 0 } else { panel }
            }
            "+" => self.zoom(0.5),
            "-" => self.zoom(2.),
            "Fit" => self.zoom(f64::INFINITY),
            "Waveform" | "Spectrum" | "Spectrogram" => {
                self.s.mode = match k {
                    "Waveform" => 0,
                    "Spectrum" => 1,
                    _ => 2,
                };
                self.refresh()
            }
            "Speed" | "Softer" | "Louder" => {
                match k {
                    "Speed" => {
                        let speeds = [0.25, 0.5, 0.75, 1., 1.25, 1.5, 2., 3., 4.];
                        self.speed = speeds[(speeds.iter().position(|x| *x == self.speed).unwrap()
                            + 1)
                            % speeds.len()]
                    }
                    "Softer" => self.s.volume = self.s.volume.saturating_sub(5),
                    _ => self.s.volume = (self.s.volume + 5).min(100),
                }
                self.restart(self.pos(), self.player.is_some())
            }
            "FFT" | "Channel" | "Window" | "Scale" | "Floor" | "Palette" => {
                let c = &mut self.s.config;
                match k {
                    "FFT" => c.n = if c.n >= 16384 { 512 } else { c.n * 2 },
                    "Channel" => c.channel = (c.channel + 1) % 3,
                    "Window" => c.window = (c.window + 1) % 3,
                    "Scale" => c.log = !c.log,
                    "Floor" => c.range = if c.range == 120 { 60 } else { c.range + 30 },
                    _ => c.fire = !c.fire,
                }
                self.refresh()
            }
            _ => {}
        }
        self.dirty = true
    }
}
fn name(p: &std::path::Path) -> String {
    p.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
fn main() {
    let files = std::env::args_os().skip(1).map(PathBuf::from).collect();
    let settings: Settings = fs::read(prefs())
        .ok()
        .and_then(|v| serde_json::from_slice(&v).ok())
        .unwrap_or_default();
    Application::new().run(move |cx| {
        cx.on_window_closed(|cx| {
            if cx.windows().is_empty() {
                cx.quit()
            }
        })
        .detach();
        let bounds = Bounds::centered(None, size(px(settings.width), px(settings.height)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                // GNOME Wayland leaves the title bar and resize handles to the client.
                window_decorations: (cx.compositor_name() == "Wayland")
                    .then_some(WindowDecorations::Client),
                window_min_size: Some(size(px(720.), px(400.))),
                app_id: Some("timbre".into()),
                titlebar: Some(TitlebarOptions {
                    title: Some("Timbre".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| {
                    let focus = cx.focus_handle();
                    window.focus(&focus);
                    let mut p = Player::new(settings, focus);
                    cx.on_release(|p: &mut Player, _| {
                        p.player = None;
                        p.bridge = None;
                        p.job = None;
                    })
                    .detach();
                    p.add(files);
                    cx.spawn(async move |this, cx| {
                        loop {
                            Timer::after(Duration::from_millis(33)).await;
                            if this
                                .update(cx, |p: &mut Player, cx| {
                                    if p.tick() {
                                        cx.notify()
                                    }
                                })
                                .is_err()
                            {
                                break;
                            }
                        }
                    })
                    .detach();
                    p
                })
            },
        )
        .unwrap();
        cx.activate(true)
    });
}
