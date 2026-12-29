"""Exercise the desktop backend only on an isolated hosted Windows runner.
Never upload captured frames, audio, device details or diagnostic streams.
"""
import json
import os
import shutil
import subprocess as sp
import sys
import tempfile
import time
from pathlib import Path

if os.getenv("RUNNER_ENVIRONMENT") != "github-hosted" or sys.platform != "win32":
    raise SystemExit("Requires a disposable Windows runner")


def check(mode, fps, height):
    with tempfile.TemporaryDirectory(prefix="Vídeos y música 例 ") as temp:
        env = dict(os.environ, PULSO_PC_LOSS="retry", PULSO_ENCODER="auto", PULSO_STATUS_V1="1")
        args = [sys.argv[1], "--primary", shutil.which("ffmpeg"), temp, str(fps), str(height), mode]
        with sp.Popen(args, stdin=sp.PIPE, stdout=sp.PIPE, env=env, creationflags=sp.CREATE_NO_WINDOW) as child:
            try:
                for line in child.stdout:
                    if line.strip() == b"RECORDING":
                        time.sleep(2)
                        result = child.communicate(b"STOP\n", timeout=35)[0]
                        assert b"SAVED" in result and child.returncode == 0, "Could not finish"
                        break
                else:
                    raise RuntimeError("Could not start")
            finally:
                if child.poll() is None:
                    child.kill()
        files = list(Path(temp).rglob("*.mp4"))
        assert len(files) == 1
        streams = json.loads(sp.check_output(["ffprobe", "-v", "quiet", "-show_streams", "-of", "json", files[0]]))["streams"]
        video = next(s for s in streams if s["codec_type"] == "video")
        assert (video["width"], video["height"]) == (height * 16 // 9, height)
        assert int(video["nb_frames"]) >= 10
        assert any(s["codec_type"] == "audio" for s in streams) == (mode == "pc")
        assert video["r_frame_rate"] == f"{fps}/1"
        # Only validate the center of our solid green test window in memory.
        sample = sp.check_output(["ffmpeg", "-v", "error", "-i", files[0],
            "-vf", "crop=32:32,scale=1:1", "-frames:v", "1", "-f", "rawvideo",
            "-pix_fmt", "rgb24", "pipe:1"])
        assert len(sample) == 3 and sample[1] > 180 and sample[0] < 70 and sample[2] < 70, "Primary marker missing"
        print("Primary display verified", mode, height, fps, video["nb_frames"], "frames")


# Use a separate UI process so the marker stays responsive while the test waits.
marker = """
import tkinter as tk
w = tk.Tk()
w.configure(background='#00ff00')
w.overrideredirect(True)
w.attributes('-topmost', True)
w.geometry(f'{w.winfo_screenwidth()}x{w.winfo_screenheight()}+0+0')
w.update()
print('ready', flush=True)
w.mainloop()
"""
with sp.Popen([sys.executable, "-c", marker], stdout=sp.PIPE) as window:
    try:
        assert window.stdout.readline().strip() == b"ready"
        time.sleep(0.5)
        check("silent", 30, 1080)
        check("pc", 30, 1080)
        check("silent", 60, 1440)
    finally:
        window.kill()

with tempfile.TemporaryDirectory() as temp:
    blocked = Path(temp) / "blocked"
    blocked.touch()
    result = sp.run([sys.argv[1], "--primary", shutil.which("ffmpeg"), blocked,
                     "30", "1080", "silent"], capture_output=True, timeout=10)
    assert result.returncode and result.stdout.strip() == b"ERROR FOLDER"
    assert not result.stderr
    print("Unwritable destination reported without local paths")

with tempfile.TemporaryDirectory() as temp:
    # A non-existent device with the explicit stop policy must not silently
    # switch to a different sound source or leave unconfirmed recordings.
    env = dict(os.environ, PULSO_OUTPUT="0" * 64, PULSO_PC_LOSS="stop")
    result = sp.run([sys.argv[1], "--primary", shutil.which("ffmpeg"), temp,
                     "30", "1080", "pc"], env=env, capture_output=True, timeout=25)
    assert result.returncode and result.stdout.strip() == b"ERROR AUDIO"
    assert not result.stderr and not list(Path(temp).iterdir())
    print("Missing audio endpoint correctly reported and scratch files removed")
