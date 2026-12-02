#!/bin/sh
# Load the MT8186 CPUFreq driver at every boot of the installed system (see
# the policy file for why udev cannot load it).
set -eu
conf=/etc/modules-load.d/tillyos-magneton-cpufreq.conf
mkdir -p /target/etc/modules-load.d
cp /usr/share/tillyos/modules-load.d/magneton-cpufreq.conf "/target$conf"
