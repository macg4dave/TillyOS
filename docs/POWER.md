# Power modes

[Home](../readme.md) · [Features](FEATURES.md) · [Hardware status](../HARDWARE.md)

TillyOS Settings has three power modes on its Power page:

| Mode | For | What it changes |
| --- | --- | --- |
| **Normal** | Full everyday performance | Nothing: the kernel's own settings, with its usual idle power saving |
| **Balanced** | Longer battery life with little effect on speed | Removes the top CPU speeds, which cost the most power for the least speed |
| **Extreme** | For browsing, reading and messages | Lower CPU limits on both clusters. Choosing Extreme in Settings disables GNOME animations and dims the screen once |

On Magneton both clusters remain online in all modes. Graphics frequency,
scheduler timing and disk write-back follow the kernel defaults. CPU limits
can reduce the energy used for a task while increasing its completion time.

A change applies at once and is kept after a restart and after sleep. In
GNOME's power menu, Extreme shows as **Power Saver** and Normal and Balanced
as **Balanced**. Picking Power Saver there switches to Extreme, and leaving
it goes back to the mode used before. Apps that hold back background work in
power-saver mode, such as GNOME Software and file indexing, do so in Extreme.

Extreme dims the screen only at the moment you choose it, and only if the
screen is brighter than the mode's level. The brightness keys and slider
work as usual afterwards, and nothing sets the brightness again at resume
or restart. If you turn animations back on while in Extreme, TillyOS keeps
your choice.

The power modes never touch thermal protection, security mitigations,
networking, audio or input devices, and never stop applications.

## How it works

- The window runs as the user. Applying a mode runs
  `tillyos-settings power set <mode>` as root through pkexec (polkit action
  `org.tillyos.settings.power`: no password for the user at the machine).
- `tillyos-power.service` applies the saved mode at boot;
  `tillyos-power-resume.service` applies it again after resume;
  `tillyos-power-sync.path` follows power-profiles-daemon's state file when
  the mode is changed from the desktop. They run, apply and exit. Nothing
  stays running and nothing polls.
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
For fixed-brightness comparisons, repeat any run with `brightness_changed`
set to true. If any sample cannot confirm battery discharge, the report
omits power, energy and runtime estimates.

Measurements of each mode on Magneton are recorded on
[#86](https://github.com/macg4dave/TillyOS/issues/86).
