#!/usr/bin/env bash
# Generic userspace only: does not emulate Depthcharge or Magneton devices.
set -euo pipefail
[[ $# == 1 && -d $1/reports ]] || { echo 'Usage: installer-smoke.sh image-directory' >&2; exit 2; }
output=$(realpath "$1")
status=0
timeout 90 qemu-system-aarch64 -machine virt -cpu cortex-a72 \
  -accel tcg,thread=multi -smp 2 -m 1536 -nographic -no-reboot \
  -kernel "$output/reports/linux" -initrd "$output/reports/installer-initrd.xz" \
  -append 'console=ttyAMA0 priority=low module_blacklist=snd,snd_sof_mt8186' \
  -nic none >"$output/reports/qemu-smoke.log" 2>&1 || status=$?
[[ $status == 124 ]] || { cat "$output/reports/qemu-smoke.log"; exit 1; }
grep -q 'Debian installer main menu' "$output/reports/qemu-smoke.log"
grep -q 'Choose language' "$output/reports/qemu-smoke.log"
echo 'PASS: generic ARM64 d-i menu observed, expected timeout; no disks/network, installation NOT tested.'
