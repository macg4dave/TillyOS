use std::f64::consts::TAU;
use std::fs::{self, OpenOptions};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread::sleep;
use std::time::{Duration, Instant};

use tillyos::error::{Error, IoContext, Result, ensure};
use tillyos::fsutil::TempDir;
use tillyos::process::Cmd;

const RATE: usize = 48_000;
const FREQUENCY: f64 = 997.0;
const SINK: &str = "@DEFAULT_AUDIO_SINK@";
const SOURCE: &str = "@DEFAULT_AUDIO_SOURCE@";
const FLAGS: &[&str] = &[
    "--raw",
    "--format",
    "s16",
    "--rate",
    "48000",
    "--channels",
    "1",
];

fn wpctl(runtime: &str, args: &[&str]) -> Result<String> {
    Cmd::new("wpctl")
        .env("XDG_RUNTIME_DIR", runtime)
        .args(args)
        .text_within(Duration::from_secs(5))
}

fn angle(index: usize) -> f64 {
    TAU * FREQUENCY * index as f64 / RATE as f64
}

fn tone_windows(samples: &[i16]) -> usize {
    let width = RATE / 10;
    let weights: Vec<_> = (0..width).map(|index| angle(index).sin_cos()).collect();
    let levels: Vec<_> = samples
        .chunks_exact(width)
        .map(|window| {
            let (real, imaginary) = window.iter().zip(&weights).fold(
                (0., 0.),
                |(real, imaginary), (&sample, &(sin, cos))| {
                    (
                        real + f64::from(sample) * cos,
                        imaginary + f64::from(sample) * sin,
                    )
                },
            );
            2. * real.hypot(imaginary) / width as f64
        })
        .collect();
    let Some(baseline) = levels.get(..4) else {
        return 0;
    };
    let mut baseline = [baseline[0], baseline[1], baseline[2], baseline[3]];
    baseline.sort_by(f64::total_cmp);
    let threshold = 25.0_f64.max(2.5 * (baseline[1] + baseline[2]));
    levels[4..]
        .iter()
        .filter(|&&level| level > threshold)
        .count()
}

fn finish_recording(recorder: &mut Child) -> Result<()> {
    let program = Path::new("pw-record");
    if let Some(status) = recorder.try_wait().at(program)? {
        return Err(Error::invalid(format!(
            "Recorder exited during the tone test ({status})"
        )));
    }
    let signal = Cmd::new("kill")
        .args(["-s", "INT"])
        .arg(recorder.id().to_string())
        .run();
    let deadline = Instant::now() + Duration::from_secs(5);
    while signal.is_ok() && Instant::now() < deadline {
        if recorder.try_wait().at(program)?.is_some() {
            return Ok(());
        }
        sleep(Duration::from_millis(50));
    }
    let _ = recorder.kill();
    recorder.wait().at(program)?;
    signal?;
    Err(Error::invalid("Recorder did not stop after the tone test"))
}

pub(crate) fn run() -> Result<String> {
    let runtime = match std::env::var("XDG_RUNTIME_DIR") {
        Ok(runtime) if !runtime.is_empty() => runtime,
        _ => format!("/run/user/{}", Cmd::new("id").arg("-u").text()?.trim()),
    };
    for (node, description) in [
        (SINK, "Built-in Audio Speaker"),
        (SOURCE, "Built-in Audio Internal Microphone"),
    ] {
        ensure(
            wpctl(&runtime, &["inspect", node])?
                .contains(&format!("node.description = \"{description}\"")),
            || format!("Select {description} for the loopback check"),
        )?;
    }

    let original = wpctl(&runtime, &["get-volume", SINK])?;
    let fields: Vec<_> = original.split_whitespace().collect();
    let volume = fields
        .get(1)
        .filter(|value| {
            value
                .parse::<f64>()
                .is_ok_and(|volume| volume.is_finite() && volume >= 0.)
        })
        .ok_or_else(|| Error::invalid("Cannot read the original speaker volume"))?;
    let muted = if fields.contains(&"[MUTED]") {
        "1"
    } else {
        "0"
    };

    let tone: Vec<_> = (0..RATE * 2)
        .flat_map(|index| ((6200. * angle(index).sin()) as i16).to_le_bytes())
        .collect();
    let temporary = TempDir::new_in(Path::new("/dev/shm"), "tillyos-audio-")?;
    let path = temporary.path().join("capture");
    let mut capture = OpenOptions::new()
        .create_new(true)
        .read(true)
        .write(true)
        .open(&path)
        .at(&path)?;
    fs::remove_file(&path).at(&path)?;
    let recording = (|| {
        wpctl(&runtime, &["set-volume", SINK, "100%"])?;
        wpctl(&runtime, &["set-mute", SINK, "0"])?;
        let mut recorder = Command::new("pw-record")
            .env("XDG_RUNTIME_DIR", &runtime)
            .args(FLAGS)
            .arg("-")
            .stdin(Stdio::null())
            .stdout(capture.try_clone().at(&path)?)
            .spawn()
            .at(Path::new("pw-record"))?;
        sleep(Duration::from_millis(700));
        let playback = Cmd::new("timeout")
            .args(["--kill-after=2s", "8s", "pw-play"])
            .env("XDG_RUNTIME_DIR", &runtime)
            .args(FLAGS)
            .args(["--volume", "0.4", "-"])
            .stdin(tone)
            .run();
        sleep(Duration::from_millis(400));
        let stopped = finish_recording(&mut recorder);
        playback.and(stopped)
    })();

    let mute = wpctl(&runtime, &["set-mute", SINK, muted]);
    let restore_volume = wpctl(&runtime, &["set-volume", SINK, volume]);
    let failures = [recording, mute.map(drop), restore_volume.map(drop)]
        .into_iter()
        .filter_map(Result::err)
        .map(|error| error.to_string())
        .collect::<Vec<_>>();
    ensure(failures.is_empty(), || failures.join("\n"))?;

    capture.seek(SeekFrom::Start(0)).at(&path)?;
    let mut bytes = Vec::new();
    capture.read_to_end(&mut bytes).at(&path)?;
    let samples: Vec<_> = bytes
        .chunks_exact(2)
        .map(|pair| i16::from_le_bytes([pair[0], pair[1]]))
        .collect();
    let heard = tone_windows(&samples);
    ensure(heard >= 4, || {
        "The internal microphone did not pick up the speaker test tone".into()
    })?;
    Ok(format!(
        "Speaker and internal microphone loopback passed ({heard} tone windows)"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distinguishes_loopback_from_baseline() {
        let width = RATE / 10;
        let mut samples = vec![0; width * 4];
        samples.extend((0..width * 6).map(|index| (1000. * angle(index).sin()) as i16));
        assert_eq!(tone_windows(&samples), 6);
        assert_eq!(tone_windows(&samples[width * 4..]), 0);
        assert_eq!(tone_windows(&vec![0; width * 10]), 0);
    }
}
