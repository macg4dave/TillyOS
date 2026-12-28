# Power modes

[Home](../readme.md) · [Features](FEATURES.md) · [Hardware status](../HARDWARE.md)

## Power that adapts to you

**Automatic** is the default. Plug in for full performance. Unplug and
TillyOS balances speed and battery life, saves power while you read and
gives demanding work a temporary boost. Existing choices stay in place.

## Three fixed modes

Browse the web, catch up on messages and watch a few videos. With Extreme,
that’s an estimated **18 hours** on a single charge.

| Mode | Best for | Estimated everyday use |
| --- | --- | --- |
| **Normal** | Full everyday performance | 13 hours |
| **Balanced** | A little more time between charges | 15 hours |
| **Extreme** | Long days of reading, writing and browsing | 18 hours |

*These figures project how long a 52 Wh battery could last from 100% to 10%
based on [short power measurements on Magneton](https://github.com/macg4dave/TillyOS/issues/86#issuecomment-7747301520).
Extreme assumes low brightness.
Actual battery life varies with screen brightness, apps and battery health.*

## Choose your mode

Choose a mode in **TillyOS Settings → Power**. It takes effect immediately
and stays selected after sleep or a restart.

Automatic shows the mode in use. By default it starts in Balanced on battery,
switches to Extreme after a minute of light use and favours Balanced
during audio playback. At 10% it switches to Extreme. It never changes the
screen brightness.

Open **Automatic settings** to choose the modes for **Plugged in** and
**On Battery**, where light use, playing audio and heavy use can each have
their own.
**Restore defaults** resets these choices for the whole computer. It
keeps your selected power mode.

At **2% battery**, Magneton requests an orderly shutdown in every power mode.
Save your work and plug in before then. [Hibernation is unreliable on Magneton](https://github.com/macg4dave/TillyOS/issues/97)
and may leave the screen black when you turn it back on.

These modes replace GNOME's own power saver, which dims the screen after a
short idle. GNOME stays in **Balanced** in every mode, and its **Power Mode**
button is hidden while the power indicator is on. If you pick **Power Saver** in GNOME
Settings, TillyOS switches to Extreme and GNOME returns to Balanced.
Apps that hold back background work in GNOME's power saver, such as GNOME Software and file
indexing, don't do so in Extreme.

Extreme dims the screen only at the moment you choose it, and only if the
screen is brighter than the mode's level. The brightness keys and slider
work as usual afterwards, and nothing sets the brightness again at resume
or restart. If you turn animations back on while in Extreme, TillyOS keeps
your choice.

The power modes never touch thermal protection, security mitigations,
networking, audio or input devices, and never stop applications.

## Power indicator in the top bar

In GNOME, the top bar shows a battery filled to the current charge, with the
percentage inside. The arrow on its left points up while charging and down on battery.
Beside it is how long the battery should last, such as **4h 25m**. It replaces
GNOME's battery icon.

Click it to change the power mode. A tick marks your mode, and Automatic also
names the profile in use.

The estimate updates every ten seconds. It is the same one as on the Power
page, except for a minute after you plug in, unplug or wake the computer. The
battery's average is out of date then, so the top bar uses the power measured
since the change.

While charging, it shows the time until the battery is full or reaches your
charge limit. Click it to see which. Charging slows down as the battery fills,
so the last part can take longer than shown.

If the charger or cable can supply less than 10 W, a warning icon appears
beside the arrow and a line at the bottom of the menu shows its power. A
notification appears once each time you plug it in. The warning comes a few
seconds after plugging in, because a good charger also starts slowly.

If the charger supplies less than the computer uses, the arrow points down and
the menu says **Plugged in, but still draining**.

Choose what it shows in **TillyOS Settings → Power → Top Bar**. Changes apply at
once and are kept for each user:

- **Show power indicator** turns the whole indicator on or off. If you have
  changed which GNOME extensions are on, turn it on here.
- **Show battery icon** shows the battery, its percentage and the arrow.
- **Show battery time remaining** shows the estimate. Without the icon, the
  percentage takes its place when there is no estimate.

GNOME's own battery icon returns when the indicator is off or has nothing to
show.

## Battery health and charge limit

**TillyOS Settings → Power → Battery** shows the charge, the power the
computer is drawing and, on battery, the time left at that rate. The time
left is an estimate from the current draw, not a measurement. **Health**
shows how much charge the battery holds compared with when it was new, and
how many charge cycles it has had.

If you keep the computer plugged in most of the time, turn on **Limit
charging to 80%**. The battery then stops charging at 80%, which helps it
last longer. This is the same setting as **Preserve Battery Health** in
GNOME Settings. The limit works while TillyOS is running or asleep. While
the computer is off, it may charge to 100%. The switch appears only when the
battery's controller supports a limit
([Magneton status](https://github.com/macg4dave/TillyOS/issues/108)).

## How it works

On Magneton, Normal uses the kernel defaults. Balanced and Extreme limit
CPU speeds, with lower limits in Extreme. Both clusters stay online.
Graphics scaling, scheduler timing and disk write-back follow the kernel
defaults. Extreme also turns off GNOME animations when chosen in Settings.

- The window runs as the user. Applying a mode runs
  `tillyos-settings power set <mode>` as root through pkexec (polkit action
  `org.tillyos.settings.power`: no password for the user at the machine).
- The GNOME top-bar menu changes the mode with
  `tillyos-settings power choose <mode>`, which does the same as the window.
  It shows the output of one `tillyos-settings power watch` process. That
  process reads the battery every ten seconds on battery and every five when
  plugged in. It sleeps in between, and wakes at once when the charger or
  mode changes. GNOME stops it while the screen is locked.
- `tillyos-power.service` applies the saved mode at boot;
  `tillyos-power-resume.service` applies it again after resume;
  `tillyos-power-sync.path` watches power-profiles-daemon's state file for a
  mode picked in GNOME Settings. The daemon stays running, because without it
  GNOME dims the screen on low battery.
- Only Automatic runs `tillyos-power-auto.service`. It listens for UPower
  events and samples CPU load and audio playback every three seconds on
  battery. Each battery reading goes through the embedded controller, so it
  reads the charge every 30 seconds, and for a few samples after UPower
  reports a charger change. Six seconds of high CPU use selects the heavy use mode until demand has
  eased for 15 seconds. Low battery takes priority until charging or 13%.
- Every mode is one transaction. Before TillyOS first changes a file in a
  boot it records the kernel's value in `/run/tillyos/power-baseline`, so
  Normal is exactly the state the system booted with. If a CPU setting cannot
  be applied, the whole change is undone and the previous mode stays. Other
  settings that fail are skipped and listed on the Power page. Features the
  hardware does not have are skipped.
- The saved mode is `/var/lib/tillyos/power-profile`. Stopping
  `tillyos-power.service` (removing the package) gives the kernel its own
  settings back.

## Board settings

What Balanced and Extreme change comes from a board file in
`/usr/share/tillyos/power/`, named after a device-tree compatible string
(for Magneton, `google,steelix.conf` from `tillyos-basesystem`). Without one,
modest generic limits apply. To change a value, put just that key in
`/etc/tillyos/power.conf`; a key with an empty value removes it:

```ini
[extreme]
cpu6.max = 1000 MHz     # the CPU policy that has CPU 6 (or cpu.max for all)
cpu.offline = 7         # CPUs to switch off; empty to keep them all
gpu.max = 50%
schedutil.rate_limit_us = 5000
vm.dirty_writeback_centisecs = 1500
sched.util_clamp_max = 768
brightness = 5%
desktop.animations = off
```

Frequencies are a percentage of the maximum or a value in kHz, MHz or GHz,
lowered to the nearest speed the hardware offers. Normal cannot be
configured. Apply the change with `sudo tillyos-settings power restore`.

## Checking and measuring

```sh
tillyos-settings power status          # the mode, what applied, current limits
tillyos-settings power measure --seconds 300 --label "desktop idle"
tillyos-settings power measure --seconds 120 --work 8:400 --label "fixed CPU task"
```

`power measure` runs as any user and reads only. Over the window it reports
the average battery draw (W) and spread, energy (Wh), estimated runtime,
CPU use, average CPU and GPU speed, CPU idle-state residency, interrupts and
context switches per second, temperatures, and the brightness. `--work
THREADS:MILLIONS` starts a fixed CPU task at the start of the window and
reports how long it took. Keep the window length the same so modes are
compared on the energy for the same task, including the idle time after it.
`--json` also includes utilisation for each core in `core_busy_percent`.
Where Linux exposes the counters, the report includes three more measurements
from the start and end of the window. Missing or decreasing counters are omitted.

- `pressure_some_percent` shows the percentage of time at least one task
  stalled on CPU, memory or I/O. The resources can overlap.
- `numbered_irqs_per_second` counts numbered interrupt lines per CPU.
  It excludes summary rows such as interprocessor interrupts. Use a stable
  device set since removing an interrupt line can change the totals.
- `mmc_io_bytes` gives bytes read and written, in that order, for each
  whole MMC disk. These host requests cannot establish flash wear or
  internal write amplification.

Each sample also checks the conditions a comparison needs. `discard` lists
why a window should be repeated: the battery stopped discharging, the
brightness changed, or the power profile changed (Automatic can switch it
mid-window). If any sample cannot confirm battery discharge, the report
omits power, energy and runtime estimates.

`temperature_start_c` is the hottest sensor when the window starts.
`--start-below DEGREES` waits, for up to 20 minutes, until every sensor is
at or below that temperature before starting, so matched windows begin at
comparable temperatures. `cpu_limit_mhz` gives each CPU group's frequency
limit at the start and the lowest seen, and `gpu_limit_mhz` the same for the
GPU. A lower second value means thermal throttling or a profile limit capped
the hardware during the window.

Measurements of each mode on Magneton are recorded on
[#86](https://github.com/macg4dave/TillyOS/issues/86).
