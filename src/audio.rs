use rustfft::{FftPlanner, num_complex::Complex32};
use std::{
    fs,
    hash::{DefaultHasher, Hash, Hasher},
    io::{BufReader, Read},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::Sender,
    },
};

#[derive(Clone, Default)]
pub struct Track {
    pub file: PathBuf,
    pub rate: usize,
    pub duration: f64,
    pub description: String,
}
pub fn probe(path: &Path) -> Option<Track> {
    let file = path.canonicalize().ok()?;
    if !file.is_file() {
        return None;
    }
    let out = Command::new("/usr/bin/ffprobe")
        .args([
            "-v",
            "error",
            "-protocol_whitelist",
            "file",
            "-select_streams",
            "a:0",
            "-show_streams",
            "-show_format",
            "-of",
            "json",
        ])
        .arg(&file)
        .output()
        .ok()?;
    let json: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
    let s = &json["streams"][0];
    let rate: usize = s["sample_rate"].as_str()?.parse().ok()?;
    let duration: f64 = s["duration"]
        .as_str()
        .or_else(|| json["format"]["duration"].as_str())?
        .parse()
        .ok()?;
    if !(1..=768000).contains(&rate) || !duration.is_finite() || duration <= 0. {
        return None;
    }
    let bits = s["bits_per_raw_sample"].as_str().unwrap_or("");
    let bits = if bits.is_empty() {
        String::new()
    } else {
        format!("   ·   {bits} bit")
    };
    let description = format!(
        "{}   ·   {} kHz{}   ·   {}",
        s["codec_name"].as_str()?.to_uppercase(),
        rate as f64 / 1000.,
        bits,
        s["channel_layout"]
            .as_str()
            .unwrap_or(if s["channels"] == 1 { "mono" } else { "stereo" })
    );
    Some(Track {
        file,
        rate,
        duration,
        description,
    })
}
pub struct Process(pub Child);
impl Drop for Process {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn input(track: &Track, start: f64, len: f64) -> Command {
    let mut c = Command::new("/usr/bin/ffmpeg");
    c.args([
        "-nostdin",
        "-protocol_whitelist",
        "file",
        "-v",
        "error",
        "-ss",
        &start.to_string(),
        "-i",
    ])
    .arg(&track.file)
    .args(["-map", "0:a:0", "-t", &len.to_string()]);
    c
}
pub fn play(t: &Track, pos: f64, end: f64, speed: f64, volume: u8) -> std::io::Result<Process> {
    let filter = format!(
        "atempo={0},atempo={0},volume={1}",
        speed.sqrt(),
        volume as f64 / 100.
    );
    // Output duration follows the tempo filter.
    input(t, pos, (end - pos) / speed)
        .args([
            "-af",
            &filter,
            "-ac",
            "2",
            "-f",
            "pulse",
            "-name",
            "Timbre",
            "-buffer_duration",
            "60",
            "default",
        ])
        .spawn()
        .map(Process)
}
#[derive(Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Config {
    pub n: usize,
    pub channel: usize,
    pub window: usize,
    pub log: bool,
    pub range: usize,
    pub fire: bool,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            n: 4096,
            channel: 0,
            window: 0,
            log: true,
            range: 90,
            fire: false,
        }
    }
}
impl Config {
    pub fn hz(self, x: f64, rate: usize) -> f64 {
        let max = rate as f64 / 2.;
        if self.log {
            20. * ((max / 20. + 1.).powf(x) - 1.)
        } else {
            x * max
        }
    }
    pub fn bin(self, x: f64, rate: usize) -> usize {
        (self.hz(x, rate) * self.n as f64 / rate as f64).round() as usize
    }
}
struct Transform {
    fft: Arc<dyn rustfft::Fft<f32>>,
    weights: Vec<f32>,
    scale: f32,
}
impl Transform {
    fn new(c: Config) -> Self {
        let weights: Vec<_> = (0..c.n)
            .map(|i| {
                let a = std::f32::consts::TAU * i as f32 / c.n as f32;
                match c.window {
                    0 => 0.5 - 0.5 * a.cos(),
                    1 => 0.54 - 0.46 * a.cos(),
                    _ => 1.,
                }
            })
            .collect();
        Self {
            fft: FftPlanner::new().plan_fft_forward(c.n),
            scale: 2. / weights.iter().sum::<f32>(),
            weights,
        }
    }
    fn spectrum(&self, data: &[f32]) -> Vec<f32> {
        let mut buf: Vec<_> = self
            .weights
            .iter()
            .enumerate()
            .map(|(i, w)| Complex32::new(w * data.get(i).copied().unwrap_or_default(), 0.))
            .collect();
        self.fft.process(&mut buf);
        buf[..=buf.len() / 2]
            .iter()
            .enumerate()
            .map(|(i, v)| {
                20. * (v.norm()
                    * self.scale
                    * if i == 0 || i == buf.len() / 2 {
                        0.5
                    } else {
                        1.
                    })
                .max(1e-9)
                .log10()
            })
            .collect()
    }
}
pub const W: usize = 960;
pub const H: usize = 320;
pub enum Data {
    Wave(Vec<f32>),
    Spectrum(f64, Vec<f32>),
    Map(Vec<f32>, Vec<u8>),
    Error,
}
pub struct Job {
    pub rx: std::sync::mpsc::Receiver<Data>,
    cancel: Arc<AtomicBool>,
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
pub fn analyze(t: Track, c: Config, mode: usize, start: f64, len: f64) -> Job {
    let (tx, rx) = std::sync::mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let flag = cancel.clone();
    std::thread::spawn(move || {
        if scan(t, c, mode, start, len, &flag, &tx).is_none() {
            let _ = tx.send(Data::Error);
        }
    });
    Job { rx, cancel }
}
fn cache(t: &Track, c: Config) -> PathBuf {
    let mut hash = DefaultHasher::new();
    (
        t.file.clone(),
        t.file.metadata().and_then(|m| m.modified()).ok(),
        c.channel,
    )
        .hash(&mut hash);
    crate::home()
        .join(".cache/timbre")
        .join(format!("{:x}.peaks", hash.finish()))
}
fn scan(
    t: Track,
    c: Config,
    mode: usize,
    start: f64,
    len: f64,
    flag: &AtomicBool,
    tx: &Sender<Data>,
) -> Option<()> {
    let path = cache(&t, c);
    let full = mode == 0 && start == 0. && len == t.duration;
    if full
        && let Ok(bytes) = fs::read(&path)
        && bytes.len() == 32768
    {
        return tx
            .send(Data::Wave(
                bytes
                    .chunks_exact(4)
                    .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
                    .collect(),
            ))
            .ok();
    }
    let mut cmd = input(&t, start, len);
    if c.channel > 0 && !t.description.ends_with("mono") {
        cmd.args([
            "-af",
            if c.channel == 1 {
                "pan=mono|c0=c0"
            } else {
                "pan=mono|c0=c1"
            },
        ]);
    }
    let mut proc = Process(
        cmd.args(["-ac", "1", "-f", "f32le", "-"])
            .stdout(Stdio::piped())
            .spawn()
            .ok()?,
    );
    let mut reader = BufReader::new(proc.0.stdout.take()?);
    let mut bytes = [0u8; 16384];
    let mut peak = vec![0f32; 8192];
    let mut count = 0usize;
    let total = (len * t.rate as f64).ceil().max(1.) as usize;
    let fft = Transform::new(c);
    let mut samples = Vec::new();
    let mut base = 0;
    let mut map = vec![-180.; W * H];
    let mut column = 0;
    let mut last = std::time::Instant::now();
    loop {
        if flag.load(Ordering::Relaxed) {
            return Some(());
        }
        let mut size = 0;
        while size < bytes.len() {
            let n = reader.read(&mut bytes[size..]).ok()?;
            if n == 0 {
                break;
            }
            size += n;
        }
        let eof = size < bytes.len();
        for b in bytes[..size].chunks_exact(4) {
            let v = f32::from_le_bytes(b.try_into().ok()?);
            if mode == 0 {
                let i = (count * 8192 / total).min(8191);
                peak[i] = peak[i].max(v.abs())
            } else {
                samples.push(v)
            }
            count += 1;
        }
        if mode == 0 {
            if eof || last.elapsed().as_millis() > 180 {
                tx.send(Data::Wave(peak.clone())).ok()?;
                last = std::time::Instant::now();
            }
        } else {
            loop {
                let center = if mode == 1 {
                    column * t.rate / 30
                } else {
                    column * total / W
                };
                if center >= total || center >= count || (!eof && center + c.n / 2 > count) {
                    break;
                }
                let offset = center.saturating_sub(c.n / 2);
                let db = fft.spectrum(&samples[offset - base..]);
                if mode == 1 {
                    tx.send(Data::Spectrum(start + center as f64 / t.rate as f64, db))
                        .ok()?;
                } else {
                    for y in 0..H {
                        let a = c.bin(y as f64 / H as f64, t.rate);
                        let b = c.bin((y + 1) as f64 / H as f64, t.rate);
                        map[(H - y - 1) * W + column] =
                            db[a..=b].iter().copied().fold(-180., f32::max);
                    }
                }
                column += 1;
            }
            let discard = samples.len().saturating_sub(c.n);
            samples.drain(..discard);
            base += discard;
        }
        if eof {
            break;
        }
    }
    if count == 0 || !proc.0.wait().ok()?.success() {
        return None;
    }
    if full {
        let _ = fs::create_dir_all(path.parent()?);
        let _ = fs::write(
            path,
            peak.iter()
                .flat_map(|v| v.to_le_bytes())
                .collect::<Vec<_>>(),
        );
    }
    if mode == 2 {
        let pixels: Vec<u8> = map
            .iter()
            .flat_map(|db| color((1. + db / c.range as f32).clamp(0., 1.), c.fire))
            .collect();
        let mut png = vec![];
        {
            let mut enc = png::Encoder::new(&mut png, W as u32, H as u32);
            enc.set_color(png::ColorType::Rgb);
            enc.write_header().ok()?.write_image_data(&pixels).ok()?;
        }
        tx.send(Data::Map(map, png)).ok()?;
    }
    Some(())
}
fn color(v: f32, fire: bool) -> [u8; 3] {
    let stops = if fire {
        [
            [14., 17., 24.],
            [73., 28., 101.],
            [196., 49., 87.],
            [255., 143., 47.],
            [255., 252., 181.],
        ]
    } else {
        [
            [14., 17., 24.],
            [34., 42., 96.],
            [44., 104., 178.],
            [47., 212., 191.],
            [239., 255., 180.],
        ]
    };
    let i = ((v * 4.) as usize).min(3);
    std::array::from_fn(|j| {
        (stops[i][j] + (stops[i + 1][j] - stops[i][j]) * (v * 4. - i as f32)) as u8
    })
}
#[test]
fn sine() {
    let c = Config::default();
    let db = Transform::new(c).spectrum(
        &(0..c.n)
            .map(|i| (std::f32::consts::TAU * 32. * i as f32 / c.n as f32).sin())
            .collect::<Vec<_>>(),
    );
    assert!(db[32].abs() < 0.01);
    assert!(db[42] < -90.);
}

#[test]
fn decode_formats() {
    let dir = std::env::temp_dir().join(format!("timbre-test-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    for ext in ["mp3", "wav", "flac", "ogg", "m4a", "mp4", "opus", "aiff"] {
        let path = dir.join(format!("tone.{ext}"));
        assert!(
            Command::new("/usr/bin/ffmpeg")
                .args([
                    "-v",
                    "error",
                    "-y",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=frequency=1000:sample_rate=48000:duration=0.35"
                ])
                .arg(&path)
                .status()
                .unwrap()
                .success()
        );
        let track = probe(&path).unwrap();
        assert_eq!(track.rate, 48000);
        for mode in 0..3 {
            let job = analyze(track.clone(), Config::default(), mode, 0., 0.3);
            match job
                .rx
                .recv_timeout(std::time::Duration::from_secs(8))
                .unwrap()
            {
                Data::Wave(v) => assert!(v.iter().any(|v| *v > 0.08)),
                Data::Spectrum(_, v) => assert!(v[85] > -30.),
                Data::Map(db, png) => {
                    assert!(db.iter().any(|&v| v > -30.));
                    assert!(png.starts_with(b"\x89PNG"));
                }
                _ => panic!("failed {ext}, mode {mode}"),
            }
        }
        fs::remove_file(path).unwrap();
    }
    fs::remove_dir(dir).unwrap();
}
