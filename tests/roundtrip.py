"""Exercise both workers with generated media only. Never capture the runner."""
from pathlib import Path
import subprocess as sp
import tempfile
import shutil
import time
import json
import sys

ffmpeg = shutil.which("ffmpeg")
probe = shutil.which("ffprobe")
assert ffmpeg and probe
root = Path(__file__).resolve().parents[1] / "target" / ("release" if "--release" in sys.argv else "debug")
def exe(name):
    return root / ("booki-" + name + (".exe" if sys.platform == "win32" else ""))

def streams(path):
    info = sp.check_output([probe, "-v", "error", "-show_entries", "stream=codec_type,width,height:format=duration", "-of", "json", path])
    data = json.loads(info)
    assert float(data["format"]["duration"]) > 0
    assert [s["codec_type"] for s in data["streams"]] == ["video", "audio"]
    return data["streams"][0]

with tempfile.TemporaryDirectory() as tmp:
    folder = Path(tmp).resolve()
    with sp.Popen([exe("pulso"), "--test-pattern", ffmpeg, folder, "30", "1080", "silent"],
                  text=True, stdin=sp.PIPE, stdout=sp.PIPE) as worker:
        for cmd, state in [("", "RECORDING"), ("PAUSE", "PAUSED"), ("RESUME", "RECORDING"),
                           ("CUT", "READY"), ("RESUME", "RECORDING"), ("STOP", "SAVED")]:
            if cmd:
                worker.stdin.write(cmd + "\n")
                worker.stdin.flush()
            result = worker.stdout.readline().strip()
            assert result == state, (result, state)
            if state == "RECORDING":
                time.sleep(.55)
        assert worker.wait(10) == 0
    takes = sorted(folder.glob("*/*.mp4"))
    assert len(takes) == 2 and takes[0].name.endswith("001.mp4") and takes[1].name.endswith("002.mp4")
    for take in takes:
        assert streams(take)["width"] == 1920
    sp.run([exe("estudio"),"--effects",folder],check=True)
    for mode, height, expected in [("vertical","1080",(1080,1920)), ("horizontal","1440",(2560,1440)), ("crop","1080",(1080,1920))]:
        dest = folder / (mode + ".mp4")
        cmd = [exe("estudio"), ffmpeg, takes[0], dest, mode, height, "--from-ms","100","--to-ms","460"]
        if mode == "vertical":
            cmd += ["--overlay", takes[1],"--music",folder / "swoosh.wav"]
        sp.run(cmd,check=True,timeout=60)
        video = streams(dest)
        assert (video["width"],video["height"]) == expected
        assert sp.run(cmd,timeout=10).returncode != 0
    for transition in ["fade","dissolve","slide"]:
        dest = folder / (transition + ".mp4")
        sp.run([exe("estudio"),ffmpeg,takes[0],dest,"horizontal","1080","--next",takes[1],
                "--duration-ms","200","--transition",transition],check=True,timeout=90)
        assert streams(dest)["width"] == 1920
    print("verified recording, pause, resume, cut, audio, overlay, trim, aspect ratios and collision protection")
