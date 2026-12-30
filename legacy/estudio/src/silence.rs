//! Local analysis. Only numeric intervals cross the worker boundary.
use super::{Export, probe};
use booki_media::{ffmpeg, folder, publish, run};
use std::{
    fs,
    io::{self, BufRead, BufReader},
    path::Path,
    process::Stdio,
};

pub type Cut = (u64, u64);
const MAX_CUTS: usize = 48;
fn invalid() -> io::Error {
    io::ErrorKind::InvalidInput.into()
}

pub fn analyze(exe: &Path, input: &Path, threshold: u64) -> io::Result<Vec<Cut>> {
    if !matches!(threshold, 1000 | 1500 | 2500) {
        return Err(invalid());
    }
    let (duration, audio) = probe(exe, input)?;
    if !audio {
        return Err(invalid());
    }
    let mut cmd = ffmpeg(exe)?;
    let mut child = cmd
        .args(["-nostdin", "-protocol_whitelist", "file", "-i"])
        .arg(input.canonicalize()?)
        .args([
            "-map",
            "0:a:0",
            "-vn",
            "-af",
            &format!(
                "ametadata=mode=delete,silencedetect=noise=-42dB:d={},ametadata=mode=print:file=-",
                threshold as f64 / 1000.
            ),
            "-f",
            "null",
            "-",
        ])
        .stdout(Stdio::piped())
        .spawn()?;
    let mut cuts = vec![];
    let mut start = None;
    for line in BufReader::new(child.stdout.take().ok_or_else(invalid)?)
        .lines()
        .map_while(Result::ok)
    {
        let Some((name, value)) = line.split_once('=') else {
            continue;
        };
        let Ok(sec) = value.parse::<f64>() else {
            continue;
        };
        if !sec.is_finite() || sec < 0. || sec > duration {
            continue;
        }
        let ms = (sec * 1000.).round() as u64;
        match name {
            "lavfi.silence_start" => start = Some(ms),
            "lavfi.silence_end" => {
                if let Some(begin) = start.take() {
                    // Keep 250 ms either side so breaths and word endings survive.
                    if ms.saturating_sub(begin) >= threshold && cuts.len() < MAX_CUTS {
                        cuts.push((begin + 250, ms - 250))
                    }
                }
            }
            _ => {}
        }
    }
    if !child.wait()?.success() {
        return Err(invalid());
    }
    // No end event at EOF. Leave the final pause alone rather than guessing.
    Ok(cuts)
}
pub fn parse(raw: &str) -> io::Result<Vec<Cut>> {
    let mut out = vec![];
    let mut last = 0;
    for pair in raw.split(',') {
        let (a, b) = pair.split_once('-').ok_or_else(invalid)?;
        let a = a.parse::<u64>().map_err(|_| invalid())?;
        let b = b.parse::<u64>().map_err(|_| invalid())?;
        if a <= last || b <= a || out.len() >= MAX_CUTS {
            return Err(invalid());
        }
        out.push((a, b));
        last = b;
    }
    Ok(out)
}

impl Export {
    pub fn remove_pauses(self, exe: &Path, input: &Path, dest: &Path, raw: &str) -> io::Result<()> {
        let cuts = parse(raw)?;
        let (duration, audio) = probe(exe, input)?;
        if !audio
            || dest.exists()
            || cuts
                .last()
                .is_none_or(|&(_, end)| end as f64 >= duration * 1000.)
        {
            return Err(invalid());
        }
        let n = cuts.len() + 1;
        let mut graph = format!("[0:v:0]split={n}");
        for i in 0..n {
            graph += &format!("[v{i}]")
        }
        graph += &format!(";[0:a:0]asplit={n}");
        for i in 0..n {
            graph += &format!("[a{i}]")
        }
        let mut begin = 0;
        for (i, end) in cuts.iter().map(|&(a, _)| Some(a)).chain([None]).enumerate() {
            let bound = end.map_or(String::new(), |ms| format!(":end={ms}ms"));
            graph += &format!(
                ";[v{i}]trim=start={begin}ms{bound},setpts=PTS-STARTPTS[p{i}];[a{i}]atrim=start={begin}ms{bound},asetpts=PTS-STARTPTS[s{i}]"
            );
            if let Some(&(_, b)) = cuts.get(i) {
                begin = b
            }
        }
        graph.push(';');
        for i in 0..n {
            graph += &format!("[p{i}][s{i}]")
        }
        graph += &format!(
            "concat=n={n}:v=1:a=1[video][audio];{}",
            self.filter().replace("[0:v:0]", "[video]")
        );
        // Split/trim on one decoded timeline to avoid repeated seeks and generational loss.
        let mut cmd = ffmpeg(exe)?;
        cmd.args([
            "-nostdin",
            "-filter_complex_threads",
            "2",
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(input.canonicalize()?)
        .args([
            "-filter_complex",
            &graph,
            "-map",
            "[base]",
            "-map",
            "[audio]",
        ])
        .args(booki_media::encoder(exe, self.size(), "30", false))
        .args([
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-map_metadata",
            "-1",
            "-map_chapters",
            "-1",
            "-movflags",
            "+faststart",
        ]);
        let dir = folder(dest.parent().ok_or_else(invalid)?, ".estudio")?;
        let tmp = dir.join("cut.mp4");
        let result = run(cmd.arg(&tmp)).and_then(|_| publish(&tmp, dest));
        let _ = fs::remove_file(tmp);
        let _ = fs::remove_dir(dir);
        result
    }
}
#[test]
fn rejects_overlaps_and_invalid_times() {
    for v in ["", "3-2", "0-100", "50-500,400-900", "1-3;filter", "5-5"] {
        assert!(parse(v).is_err())
    }
    assert_eq!(
        parse("250-500,1500-2250").unwrap(),
        [(250, 500), (1500, 2250)]
    );
}
