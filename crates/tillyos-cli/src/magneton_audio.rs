use std::f64::consts::TAU;
use std::fs::{self, File, OpenOptions};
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
const ALSA_CARD: &str = "sof-mt8186_rt1019_rt5682s";
// The Magneton HiFi UCM profile maps the speaker and internal mic to these PCMs.
const SPEAKER_PCM: &str = "26";
const INTERNAL_MIC_PCM: &str = "27";
const SINK: &str = "@DEFAULT_AUDIO_SINK@";
const SOURCE: &str = "@DEFAULT_AUDIO_SOURCE@";
const FLAGS: &[&str] = &[
    "--properties",
    "{ node.dont-fallback = true node.dont-move = true node.dont-reconnect = true }",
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

struct Endpoint {
    id: String,
    serial: String,
    card: u32,
}

fn endpoint(runtime: &str, default: &str, pcm: &str, description: &str) -> Result<Endpoint> {
    let inspect = wpctl(runtime, &["inspect", default])?;
    let property = |name| {
        inspect.lines().find_map(|line| {
            let (key, value) = line.trim().trim_start_matches("* ").split_once(" = ")?;
            (key == name).then_some(value.trim_matches('"'))
        })
    };
    ensure(
        property("alsa.card_name") == Some(ALSA_CARD) && property("alsa.device") == Some(pcm),
        || format!("Select {description} for the loopback check"),
    )?;
    let id = inspect
        .strip_prefix("id ")
        .and_then(|line| line.split_once(','))
        .map(|(id, _)| id)
        .filter(|id| id.parse::<u32>().is_ok())
        .ok_or_else(|| Error::invalid(format!("Cannot read the node ID for {description}")))?;
    let serial = property("object.serial")
        .filter(|serial| serial.parse::<u64>().is_ok_and(|serial| serial > 0))
        .ok_or_else(|| Error::invalid(format!("Cannot read the node serial for {description}")))?;
    let card = property("alsa.card")
        .and_then(|card| card.parse().ok())
        .ok_or_else(|| Error::invalid(format!("Cannot read the ALSA card for {description}")))?;
    Ok(Endpoint {
        id: id.into(),
        serial: serial.into(),
        card,
    })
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

fn runtime_directory() -> Result<String> {
    let runtime = match std::env::var("XDG_RUNTIME_DIR") {
        Ok(runtime) if !runtime.is_empty() => runtime,
        _ => format!("/run/user/{}", Cmd::new("id").arg("-u").text()?.trim()),
    };
    Ok(runtime)
}

/// Exercise a fresh speaker open with digital silence and check the kernel PCM.
pub(crate) fn check_speaker() -> Result<String> {
    let runtime = runtime_directory()?;
    let speaker = endpoint(&runtime, SINK, SPEAKER_PCM, "Built-in Audio Speaker")?;
    let status = format!(
        "/proc/asound/card{}/pcm{SPEAKER_PCM}p/sub0/status",
        speaker.card
    );
    let status = Path::new(&status);
    let read_status = || fs::read_to_string(status).at(status);
    ensure(read_status()?.trim() == "closed", || {
        "The speaker PCM is already open. Stop playback and wait for it to close.".into()
    })?;

    let zero = Path::new("/dev/zero");
    let program = Path::new("pw-play");
    let mut playback = Command::new(program)
        .env("XDG_RUNTIME_DIR", runtime)
        .args(FLAGS)
        .args(["--target", &speaker.serial, "-"])
        .stdin(File::open(zero).at(zero)?)
        .spawn()
        .at(program)?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let result = (|| {
        while Instant::now() < deadline {
            if let Some(status) = playback.try_wait().at(program)? {
                return Err(Error::invalid(format!(
                    "Silent speaker stream exited ({status})"
                )));
            }
            if read_status()?.lines().next() == Some("state: RUNNING") {
                return Ok("The speaker PCM entered RUNNING with a fresh PipeWire stream".into());
            }
            sleep(Duration::from_millis(50));
        }
        Err(Error::invalid("The speaker PCM did not enter RUNNING"))
    })();
    let _ = playback.kill();
    playback.wait().at(program)?;
    result
}

pub(crate) fn run() -> Result<String> {
    let runtime = runtime_directory()?;
    let speaker = endpoint(&runtime, SINK, SPEAKER_PCM, "Built-in Audio Speaker")?;
    let microphone = endpoint(
        &runtime,
        SOURCE,
        INTERNAL_MIC_PCM,
        "Built-in Audio Internal Microphone",
    )?;
    let sink = speaker.id.as_str();

    let original = wpctl(&runtime, &["get-volume", sink])?;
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
        wpctl(&runtime, &["set-volume", sink, "100%"])?;
        wpctl(&runtime, &["set-mute", sink, "0"])?;
        let mut recorder = Command::new("pw-record")
            .env("XDG_RUNTIME_DIR", &runtime)
            .args(FLAGS)
            .args(["--target", &microphone.serial])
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
            .args(["--target", &speaker.serial])
            .args(["--volume", "0.4", "-"])
            .stdin(tone)
            .run();
        sleep(Duration::from_millis(400));
        let stopped = finish_recording(&mut recorder);
        playback.and(stopped)
    })();

    let mute = wpctl(&runtime, &["set-mute", sink, muted]);
    let restore_volume = wpctl(&runtime, &["set-volume", sink, volume]);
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
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| i16::from_le_bytes(*pair))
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
