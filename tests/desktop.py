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


def check(mode):
    with tempfile.TemporaryDirectory() as temp:
        env = dict(os.environ, PULSO_PC_LOSS="retry", PULSO_ENCODER="auto")
        args = [sys.argv[1], "--primary", shutil.which("ffmpeg"), temp, "30", "1080", mode]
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
        assert (video["width"], video["height"]) == (1920, 1080)
        assert int(video["nb_frames"]) >= 10
        assert any(s["codec_type"] == "audio" for s in streams) == (mode == "pc")
        print("Primary display verified", mode, video["nb_frames"], "frames")


for sound in ["silent", "pc"]:
    check(sound)
