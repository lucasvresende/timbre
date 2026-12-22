#!/usr/bin/python3
"""Install Timbre for this GNOME account, preserving prior per-type defaults."""
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

root = Path(__file__).resolve().parents[1]
home = Path.home()
data = Path(os.getenv("XDG_DATA_HOME", home / ".local/share"))
config = Path(os.getenv("XDG_CONFIG_HOME", home / ".config"))
apps = data / "applications"
launcher = apps / "timbre.desktop"
binary = home / ".local/bin/timbre"
icon = data / "icons/hicolor/scalable/apps/timbre.svg"
backup = config / "timbre/previous.json"
mime = config / "mimeapps.list"
types = ["audio/" + suffix for suffix in (
    "mpeg mp4 x-m4a ogg x-vorbis+ogg x-flac+ogg x-speex+ogg x-opus+ogg "
    "flac x-flac vnd.wave x-wav wav aac x-aiff x-ms-wma x-matroska "
    "x-wavpack x-ape ac3 x-musepack x-tta opus").split()]


def defaults(remove):
    original = json.loads(backup.read_text()) if backup.exists() else {}
    lines = mime.read_text().splitlines() if mime.exists() else []
    header = "[Default Applications]"
    if header not in lines:
        lines.extend(["", header])
    start = lines.index(header) + 1
    end = next((i for i in range(start, len(lines)) if lines[i].startswith("[")), len(lines))
    records = lines[start:end]
    for key in types:
        old = next((line for line in records if line.startswith(key + "=")), None)
        if remove and (not old or old.split("=")[1].split(";")[0] != launcher.name):
            continue
        if old:
            records.remove(old)
        if not remove:
            original.setdefault(key, old)
            records.append(key + "=" + launcher.name + ";")
        elif original.get(key):
            records.append(original[key])
    if not remove:
        backup.parent.mkdir(parents=True, exist_ok=True)
        backup.write_text(json.dumps(original, indent=2))
    lines[start:end] = records
    mime.write_text("\n".join(lines) + "\n")
    if remove:
        backup.unlink()


if sys.argv[1:] == ["uninstall"]:
    if not backup.exists():
        sys.exit("No Timbre installation record found.")
    defaults(True)
    for path in [launcher, binary, icon]:
        path.unlink(missing_ok=True)
elif sys.argv[1:] == ["install"]:
    for path in [binary, launcher, icon]:
        path.parent.mkdir(parents=True, exist_ok=True)
    tmp = binary.with_suffix(".new")
    shutil.copy2(root / "target/release/timbre", tmp)
    tmp.replace(binary)
    shutil.copyfile(root / "desktop/timbre.svg", icon)
    executable = f'"{binary}"' if " " in str(binary) else str(binary)
    launcher.write_text(f"""[Desktop Entry]
Type=Application
Name=Timbre
Comment=Play audio and inspect waveforms and spectra
Exec={executable} %F
Icon={icon}
Terminal=false
Categories=AudioVideo;Audio;Player;
StartupWMClass=timbre
MimeType={';'.join(types)};video/mp4;
""")
    subprocess.run(["desktop-file-validate", launcher], check=True)
    defaults(False)
else:
    sys.exit("Usage: desktop/setup.py install|uninstall")
subprocess.run(["update-desktop-database", apps], check=True)
