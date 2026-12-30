"""Test the production WinML paths, GUI renderer and local DSP, never the sensors."""
from pathlib import Path
import os
import subprocess
import urllib.request

if os.environ.get("RUNNER_ENVIRONMENT") != "github-hosted":
    raise RuntimeError("Hosted smoke test only")
exe = Path("target/release/booki-pulse.exe").resolve()
def check(command, profile="light"):
    result = subprocess.run([exe, command], capture_output=True, timeout=180,
                            env={**os.environ, "BOOKI_PULSE_DENOISE": profile})
    print(result.stdout.decode("ascii", errors="replace"), flush=True)
    result.check_returncode()
    return result.stdout
for profile in ("light", "balanced", "strong"):
    assert check("--probe-local", profile).strip().endswith(b"OK")
urllib.request.urlretrieve(
    "https://raw.githubusercontent.com/matplotlib/matplotlib/v3.10.0/lib/matplotlib/mpl-data/sample_data/grace_hopper.jpg",
    "pulse/hopper.jpg")
subprocess.run(["cargo","test","--locked","--release","--features","quality",
                "--bin","booki-pulse","hosted_panel","--","--ignored","--nocapture"],check=True)
for name in ("pulse-live.png","pulse-idle.png"):
    (Path("pulse") / name).rename(name)
    assert Path(name).stat().st_size > 30000
assert Path("pulse-live.png").stat().st_size > Path("pulse-idle.png").stat().st_size + 50000
