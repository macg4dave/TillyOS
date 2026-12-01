#!/usr/bin/env bash
# Emulated kernel-update integration on a COPY of an installer-install.sh target.
# Boots the installed Debian kernel (QEMU virt, not Depthcharge) with slot 1 as
# the "current" kern_guid, runs Debian's standard initramfs update path and then
# checks offline that depthcharge-tools wrote slot 2 as a one-shot try while the
# booted slot remains the successful fallback. Firmware fallback is NOT emulated.
set -euo pipefail
[[ $# == 1 && -f $1/target.img && ! -e $1/update ]] || {
  echo 'Usage: installer-update.sh completed-install-test-directory (run once)' >&2; exit 2;
}
test_root=$(realpath "$1")
mkdir -m 700 "$test_root/update"
cd "$test_root/update"
cp --reflink=auto --sparse=always ../target.img target.img
start=$(cgpt show -i 3 -b target.img)
root_image="target.img?offset=$((start * 512))"
slot_guid() { cgpt show -i "$1" -u target.img | tr 'A-F' 'a-f'; }
flags() { printf 'S=%s P=%s T=%s' "$(cgpt show -i "$1" -S target.img)" \
  "$(cgpt show -i "$1" -P target.img)" "$(cgpt show -i "$1" -T target.img)"; }
slot_sha() {
  dd if=target.img bs=512 skip="$(cgpt show -i "$1" -b target.img)" \
    count="$(cgpt show -i "$1" -s target.img)" status=none | sha256sum | cut -d' ' -f1
}
release=$(debugfs -R 'ls -p /boot' "$root_image" 2>/dev/null |
  awk -F/ '$6 ~ /^vmlinuz-/ {sub(/^vmlinuz-/, "", $6); print $6}')
[[ $(printf '%s\n' "$release" | wc -l) == 1 && -n $release ]] || {
  echo "FAIL: expected one installed kernel, found: $release" >&2; exit 1;
}
debugfs -R "dump /boot/vmlinuz-$release vmlinuz" "$root_image" 2>/dev/null
debugfs -R "dump /boot/initrd.img-$release initrd.img" "$root_image" 2>/dev/null
[[ -s vmlinuz && -s initrd.img ]] || { echo 'FAIL: cannot read target kernel/initrd' >&2; exit 1; }
root_uuid=$(debugfs -R 'stats' "$root_image" 2>/dev/null | sed -n 's/^Filesystem UUID: *//p')
[[ -n $root_uuid ]] || { echo 'FAIL: cannot read target root UUID' >&2; exit 1; }
current=$(slot_guid 1)
before_slot1=$(slot_sha 1)
before_slot2=$(slot_sha 2)
{ echo "release=$release root=$root_uuid current=$current"
  echo "before slot1 $(flags 1) sha=$before_slot1"; echo "before slot2 $(flags 2) sha=$before_slot2"; } >result.txt
# Standard Debian path: update-initramfs runs /etc/initramfs/post-update.d hooks.
run="/bin/sh -c 'set -x; depthchargectl list; update-initramfs -u -k $release; echo TILLYOS_UPDATE_STATUS=\$?; depthchargectl list'"
status=0
timeout --kill-after=10 2400 qemu-system-aarch64 \
  -machine virt -cpu cortex-a72 -accel tcg,thread=multi -smp 4 -m 2048 \
  -display none -monitor none -no-reboot -serial stdio \
  -kernel vmlinuz -initrd initrd.img \
  -append "console=ttyAMA0 root=UUID=$root_uuid ro cros_secure kern_guid=$current module_blacklist=snd,snd_sof_mt8186 systemd.run=\"$run\" systemd.run_success_action=poweroff systemd.run_failure_action=poweroff" \
  -drive if=virtio,format=raw,file=target.img -nic none >console.log 2>&1 || status=$?
after_slot1=$(slot_sha 1)
after_slot2=$(slot_sha 2)
{ echo "qemu_exit=$status"
  echo "after slot1 $(flags 1) sha=$after_slot1"; echo "after slot2 $(flags 2) sha=$after_slot2"; } >>result.txt
cat result.txt
fail() { echo "FAIL: $*; inspect $test_root/update/console.log" >&2; exit 1; }
[[ $status == 0 ]] || fail "QEMU exit $status"
grep -q 'TILLYOS_UPDATE_STATUS=0' console.log || fail 'update-initramfs/depthcharge hook did not succeed'
[[ $after_slot1 == "$before_slot1" ]] || fail 'booted slot 1 was overwritten'
[[ $after_slot2 != "$before_slot2" ]] || fail 'update did not write slot 2'
[[ $(cgpt show -i 2 -S target.img) == 0 && $(cgpt show -i 2 -T target.img) == 1 ]] ||
  fail 'updated slot is not a one-shot unverified try'
(( $(cgpt show -i 2 -P target.img) > $(cgpt show -i 1 -P target.img) )) ||
  fail 'updated slot is not preferred over the fallback'
[[ $(cgpt show -i 1 -S target.img) == 1 ]] || fail 'fallback slot is not marked successful'
echo 'PASS (emulated): Debian hook wrote slot 2 as one-shot try; booted slot 1 kept as successful fallback.'
echo 'NOT TESTED: Depthcharge fallback after a failed boot; requires physical Magneton.'
