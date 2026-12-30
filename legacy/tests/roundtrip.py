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
    assert [s["codec_type"] for s in data["streams"] if s["codec_type"] != "data"] == ["video", "audio"]
    return data["streams"][0]

with tempfile.TemporaryDirectory() as tmp:
    folder = Path(tmp).resolve()
    with sp.Popen([exe("pulso"), "--practice", ffmpeg, folder, "30", "1080", "silent","--monthly"],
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
    takes = sorted(folder.glob("????-??/Ensayo */*.mp4"), key=lambda path:path.name[-7:])
    assert len(takes) == 2 and takes[0].name.endswith("001.mp4") and takes[1].name.endswith("002.mp4")
    for index, take in enumerate(takes):
        chapters=json.loads(sp.check_output([probe,"-v","error","-show_chapters","-of","json",take]))["chapters"]
        if index==0:
            assert len(chapters)==2 and chapters[1]["tags"]["title"]=="Reanudación 1"
            assert 0<float(chapters[1]["start_time"])<float(chapters[1]["end_time"])
        else:
            assert not chapters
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
    source = folder / "pauses.mp4"
    sp.run([ffmpeg,"-loglevel","error","-f","lavfi","-i","color=size=320x180:rate=30:duration=5",
            "-f","lavfi","-i","sine=duration=5:sample_rate=48000","-af",
            "volume=0:enable='between(t,1,3)+between(t,4,4.3)'",source],check=True)
    intervals = sp.check_output([exe("estudio"),ffmpeg,source,"1500","analyze"],text=True).strip()
    a,b = map(int,intervals.split("-"))
    assert 1200 < a < 1300 and 2700 < b < 2800
    short = folder / "no-pause.mp4"
    sp.run([exe("estudio"),ffmpeg,source,short,"horizontal","1080","--remove",intervals],check=True)
    assert streams(short)["height"]==1080
    secs=float(sp.check_output([probe,"-v","error","-show_entries","format=duration","-of","csv=p=0",short]))
    assert 3.35 < secs < 3.65, secs
