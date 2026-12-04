"""Verify internal speaker-to-microphone loopback without saving a recording."""

import array
import math
import os
import signal
import statistics
import subprocess
import tempfile
import time

RATE = 48_000
FREQUENCY = 997
SINK = "@DEFAULT_AUDIO_SINK@"
SOURCE = "@DEFAULT_AUDIO_SOURCE@"


def wpctl(*args):
    return subprocess.check_output(["wpctl", *args], text=True, timeout=5)


def tone_levels(samples):
    width = RATE // 10
    angles = [2 * math.pi * FREQUENCY * i / RATE for i in range(width)]
    cosine = [math.cos(angle) for angle in angles]
    sine = [math.sin(angle) for angle in angles]
    for offset in range(0, len(samples) - width + 1, width):
        window = samples[offset : offset + width]
        real = sum(sample * weight for sample, weight in zip(window, cosine))
        imag = sum(sample * weight for sample, weight in zip(window, sine))
        yield 2 * math.hypot(real, imag) / width


def main():
    os.environ.setdefault("XDG_RUNTIME_DIR", f"/run/user/{os.getuid()}")
    if 'node.description = "Built-in Audio Speaker"' not in wpctl("inspect", SINK):
        raise SystemExit("Select the built-in speakers for the loopback check")
    if 'node.description = "Built-in Audio Internal Microphone"' not in wpctl("inspect", SOURCE):
        raise SystemExit("Select the internal microphone for the loopback check")

    original = wpctl("get-volume", SINK).split()
    tone = array.array(
        "h", (int(6200 * math.sin(2 * math.pi * FREQUENCY * i / RATE)) for i in range(RATE * 2))
    )
    flags = ["--raw", "--format", "s16", "--rate", str(RATE), "--channels", "1"]
    with tempfile.TemporaryFile(dir="/dev/shm") as capture:
        try:
            wpctl("set-volume", SINK, "100%")
            wpctl("set-mute", SINK, "0")
            recorder = subprocess.Popen(["pw-record", *flags, "-"], stdout=capture)
            try:
                time.sleep(0.7)
                subprocess.run(
                    ["pw-play", *flags, "--volume", "0.4", "-"],
                    input=tone.tobytes(),
                    timeout=8,
                    check=True,
                )
                time.sleep(0.4)
            finally:
                if recorder.poll() is None:
                    recorder.send_signal(signal.SIGINT)
                    recorder.wait(timeout=5)
        finally:
            wpctl("set-mute", SINK, "1" if "[MUTED]" in original else "0")
            wpctl("set-volume", SINK, original[1])
        capture.seek(0)
        samples = array.array("h", capture.read())

    levels = list(tone_levels(samples))
    baseline = statistics.median(levels[:4]) if len(levels) >= 4 else 0
    heard = sum(level > max(25, 5 * baseline) for level in levels[4:])
    if heard < 4:
        raise SystemExit("The internal microphone did not pick up the speaker test tone")
    print(f"Speaker and internal microphone loopback passed ({heard} tone windows)")


if __name__ == "__main__":
    main()
