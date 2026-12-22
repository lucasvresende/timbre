# Timbre

A compact Linux audio player built with Rust and GPUI. Open a local file to start listening, drag across the waveform to select a passage, then press **L** to hear it again.

![Timbre waveform](docs/waveform.png)

## Install on Ubuntu

Use a current stable Rust toolchain (edition 2024), a Vulkan-capable desktop, and PulseAudio or PipeWire with PulseAudio compatibility. The build was developed on Ubuntu 26.04. Install dependencies as needed.

```sh
sudo apt install build-essential pkg-config libfontconfig1-dev libxkbcommon-dev libxkbcommon-x11-dev libwayland-dev libxcb1-dev libssl-dev libvulkan1 ffmpeg zenity python3-dbus python3-gi desktop-file-utils
./install.sh
```

The installer builds a release binary in `target/release`, copies it to `~/.local/bin/timbre`, adds an application launcher, and sets user defaults for supported audio MIME types. Use **Open With → Timbre** for MP4 video. Video defaults stay unchanged.

Run `./uninstall.sh` to remove the app and restore prior associations where Timbre is still the default. Preferences and recent files remain in `~/.config/timbre/settings.json`. Waveform peaks live in `~/.cache/timbre`. Both can be deleted after closing the app.

## Listen and inspect

Open MP3, WAV, FLAC, Ogg, M4A, MP4, Opus, AIFF or another local file supported by system FFmpeg. Timbre uses the first audio stream. Run `~/.local/bin/timbre song.flac song2.wav` or drop files into the window to queue them. Click the speed multiplier to cycle from 0.25× through 4×. GNOME media controls use a small Python D-Bus bridge.

| Key | Action |
| --- | --- |
| Space | Play or pause |
| Left / Right | Seek 5 seconds |
| Shift + Left / Right | Seek 10 ms |
| 1 / 2 / 3 | Waveform / Spectrum / Spectrogram |
| L | Toggle looping for a dragged selection |
| + / − | Zoom around the playhead |
| Ctrl + O | Open files |
| Ctrl + E | Export the current spectrum as CSV or spectrogram as PNG |
| Ctrl + , | Analysis settings |
| Esc | Close a panel |

Scroll to pan a zoomed timeline. **Fit** restores the entire file. Hover for time, frequency and level readings. The waveform shows unsigned peaks with square-root scaling. In Spectrum, frequency increases to the right. In Spectrogram it increases upwards, with time running left to right.

![Timbre spectrogram](docs/spectrogram.png)

**Settings** cycles through FFT sizes from 512 to 16384, Hann/Hamming/rectangular windows, mix/left/right channels, linear/log frequency scales, 60–120 dB ranges and two palettes. The spectrum samples the original signal at 30 frames per second. The spectrogram samples 960 FFT windows over the visible interval and shows the strongest bin in each frequency band. Zoom in to inspect brief events. PNG export contains the colored plot without UI overlays.

Playback streams through system FFmpeg. Seeking and looping restart the decoder and can have a short gap. Timing is approximate and depends on the codec and output latency. Analysis is separate from playback volume and speed. Whole-file waveform scans cache 8192 peaks per file revision and channel. Long spectrogram scans can take time.

## Development

Run `cargo test --release --locked` to check FFT calibration and generated audio fixtures. The local compatibility crate forwards GPUI's transitive xattr 0.2 dependency to xattr 1.x for recent Linux libc releases.

MIT licensed.
