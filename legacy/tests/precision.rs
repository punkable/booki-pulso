// A burned-in frame index and three separate test tones. Only synthetic input.
pub fn precision_clips(
    exe: &std::path::Path,
    root: &std::path::Path,
) -> Vec<booki_estudio::timeline::Clip> {
    use booki_estudio::timeline::Clip;
    use std::{
        io::Write,
        process::{Command, Stdio},
    };
    let video = root.join("Reloj 60.mp4");
    let mut process = Command::new(exe)
        .args([
            "-v",
            "error",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "bgra",
            "-s",
            "640x360",
            "-r",
            "60",
            "-i",
            "pipe:0",
            "-f",
            "lavfi",
            "-i",
            "sine=duration=3:frequency=440:sample_rate=48000",
            "-vf",
            "format=yuv420p",
            "-c:v",
            "libx264",
            "-preset",
            "ultrafast",
            "-c:a",
            "aac",
        ])
        .arg(&video)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut pipe = process.stdin.take().unwrap();
    let bg = landscape(640, 360);
    for frame in 0..180 {
        let mut pixels = bg.clone();
        let mut block = |x: usize, y: usize, w: usize, h: usize, color: [u8; 4]| {
            for j in y..y + h {
                for i in x..x + w {
                    let p: usize = (j * 640 + i) * 4;
                    pixels[p..p + 4].copy_from_slice(&color);
                }
            }
        };
        let white = [238, 251, 253, 255];
        let mint = [217, 234, 132, 255];
        block(37, 94, 262, 154, [38, 24, 19, 255]);
        for (i, digit) in [frame / 100, frame / 10 % 10, frame % 10]
            .into_iter()
            .enumerate()
        {
            let bits = [63, 6, 91, 79, 102, 109, 125, 7, 127, 111][digit];
            for (b, (dx, dy, w, h)) in [
                (0, 0, 54, 10),
                (44, 0, 10, 53),
                (44, 49, 10, 53),
                (0, 92, 54, 10),
                (0, 49, 10, 53),
                (0, 0, 10, 53),
                (0, 46, 54, 10),
            ]
            .into_iter()
            .enumerate()
            {
                if bits & (1 << b) != 0 {
                    block(
                        68 + i * 73 + dx,
                        117 + dy,
                        w,
                        h,
                        if i == 2 { mint } else { white },
                    );
                }
            }
        }
        block(40, 319, 560, 4, [121, 106, 81, 255]);
        block(40 + frame * 3, 307, 7, 28, mint);
        pipe.write_all(&pixels).unwrap()
    }
    drop(pipe);
    assert!(process.wait().unwrap().success());
    let mut tracks = vec![];
    for (i, name, hz, at) in [
        (0, "Pulso grave.wav", 220, 0),
        (1, "Reloj 60.mp4", 440, 0),
        (2, "Señal aguda.wav", 880, 237),
    ] {
        let path = root.join(name);
        if i != 1 {
            let secs = if i == 0 { "3" } else { "2.75" };
            let filter = if i == 0 {
                "volume='if(lt(mod(t,0.5),0.25),1,0.18)':eval=frame"
            } else {
                "volume='if(lt(mod(t,0.24),0.09),1,0)':eval=frame"
            };
            assert!(
                Command::new(exe)
                    .args([
                        "-v",
                        "error",
                        "-f",
                        "lavfi",
                        "-i",
                        &format!("sine=duration={secs}:frequency={hz}:sample_rate=48000"),
                        "-af",
                        filter
                    ])
                    .arg(&path)
                    .status()
                    .unwrap()
                    .success()
            );
        }
        let mut c = Clip::open(exe, &path, false).unwrap();
        assert!(c.audio && c.video == (i == 1));
        c.track = Some(i);
        c.at = at;
        c.peaks = c.waveform(exe).unwrap().into();
        tracks.push(c);
    }
    tracks
}
