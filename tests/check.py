"""Only the process protocol and no-SDK paths run on hosted CI."""
import os
from pathlib import Path
import subprocess

assert os.getenv("RUNNER_ENVIRONMENT") == "github-hosted"
exe = Path("target/release/booki-pulse.exe").resolve()
def invoke(*args):
    child = subprocess.run([exe, *args], capture_output=True, timeout=10)
    assert not child.stderr
    return child.returncode, child.stdout.decode("ascii").strip().splitlines()
assert invoke("--booki-protocol") == (0, ["booki-pulse 2 0.2.0-alpha.1"])
assert invoke("--primary") == (1, ["ERROR USAGE"])
status, lines = invoke("--check")
assert status == 0 and lines[0] == "AFX MISSING VFX MISSING"
assert lines[1] in ("BROADCAST_BRIDGE_FILE 0", "BROADCAST_BRIDGE_FILE 1")
assert lines[2] == "AUDIO_UNKNOWN" or lines[2].split()[::2] == ["MIC", "BROADCAST_MIC", "CABLE"]
assert invoke("--live-mic") == (1, ["ERROR USAGE"])
for fx in ("mic", "blur", "green"):
    status, lines = invoke("--probe", fx)
    assert status == 1 and lines[-1] == "ERROR MISSING"
print("Protocol and missing engines verified without using camera or mic.")
status, lines = invoke("--audio-plan")
assert status == 0 and lines[0] in ("CABLE_ROUTE ABSENT", "CABLE_ROUTE UNKNOWN")
if lines[0] == "CABLE_ROUTE ABSENT":
    assert lines[1] == "ADAPTERS 0 PLAYBACK 0 RECORDING 0"
assert lines[-1] == "AFX MISSING"
assert invoke("--audio-plan", "--install") == (1,["ERROR USAGE"])
print(lines[0])
assert invoke("--cable-settings", "not-an-endpoint") == (1, ["ERROR USAGE"])
assert invoke("--cable-settings", "extra") == (1, ["ERROR DEVICE"])

assert invoke("--test-input") == (1, ["ERROR USAGE"])
assert invoke("--local-inputs", "bad")[0] == 1
assert invoke("--dock-voice") == (1, ["ERROR USAGE"])
