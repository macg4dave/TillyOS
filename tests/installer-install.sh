#!/usr/bin/env bash
# Networked integration test: only newly created regular files reach QEMU.
set -euo pipefail
[[ $# == 2 && -f $1/tillyos-magneton-debian13-installer-arm64.img ]] || {
  echo 'Usage: installer-install.sh media-directory new-private-test-directory' >&2; exit 2;
}
media=$(realpath "$1")
test_root=$(realpath -m "$2")
[[ ! -e $test_root ]] || { echo 'Preserve the previous test; choose a new directory.' >&2; exit 2; }
mkdir -p "$(dirname "$test_root")"
mkdir -m 700 "$test_root"
cd "$test_root"
mkdir http
cp --reflink=auto "$media/tillyos-magneton-debian13-installer-arm64.img" medium.img
truncate -s 12G target.img
guid=$(cgpt show -i 1 -u medium.img)
sha256sum medium.img >medium-before.sha256
# Random credentials exist only in this private, ignored test directory.
password=$(openssl rand -hex 32)
password_hash=$(printf '%s\n' "$password" | openssl passwd -6 -stdin)
printf '%s\n' "$password_hash" >expected-password-hash
unset password
cat >http/preseed.cfg <<EOF
d-i debian-installer/locale string en_GB.UTF-8
d-i keyboard-configuration/xkb-keymap select gb
d-i netcfg/choose_interface select auto
d-i netcfg/get_hostname string tillyos-vm-test
d-i netcfg/get_domain string test.invalid
d-i mirror/country string manual
d-i mirror/http/hostname string deb.debian.org
d-i mirror/http/directory string /debian
d-i mirror/http/proxy string
d-i passwd/root-login boolean false
d-i passwd/user-fullname string Disposable VM Test
d-i passwd/username string vmtest
d-i passwd/user-password-crypted password $password_hash
d-i clock-setup/utc boolean true
d-i time/zone string Europe/London
d-i clock-setup/ntp boolean false
d-i partman-auto/disk string /dev/vdb
d-i partman-auto/method string regular
d-i partman-auto/choose_recipe select tillyos
d-i partman-partitioning/confirm_write_new_label boolean true
d-i partman/choose_partition select finish
d-i partman/confirm boolean true
d-i partman/confirm_nooverwrite boolean true
d-i partman-basicfilesystems/no_swap boolean false
d-i depthcharge-tools-installer/board string magneton
tasksel tasksel/first multiselect standard
d-i pkgsel/upgrade select none
popularity-contest popularity-contest/participate boolean false
d-i finish-install/reboot_in_progress note
d-i debian-installer/exit/poweroff boolean true
EOF
unset password_hash
python3 -m http.server 18080 --bind 127.0.0.1 --directory http >http.log 2>&1 &
server=$!
# d-i's log_host/log_port send its syslog here, so failures keep their cause.
python3 -u -c '
import socket, sys
s = socket.socket(socket.AF_INET, socket.SOCK_DGRAM)
s.bind(("127.0.0.1", 5514))
with open(sys.argv[1], "ab", 0) as log:
    while True:
        log.write(s.recv(65535).rstrip(b"\n") + b"\n")
' syslog.log &
syslog=$!
trap 'kill "$server" "$syslog"; wait "$server" "$syslog" || [[ $? == 143 ]]' EXIT
status=0
timeout --kill-after=10 3600 qemu-system-aarch64 \
  -machine virt -cpu cortex-a72 -accel tcg,thread=multi -smp 4 -m 2048 \
  -display none -monitor none -no-reboot -serial stdio \
  -kernel "$media/reports/linux" -initrd "$media/reports/installer-initrd.xz" \
  -append "console=ttyAMA0 auto=true priority=critical url=http://10.0.2.2:18080/preseed.cfg log_host=10.0.2.2 log_port=5514 kern_guid=$guid cros_secure module_blacklist=snd,snd_sof_mt8186" \
  -drive if=virtio,format=raw,file=medium.img \
  -drive if=virtio,format=raw,file=target.img \
  -netdev user,id=net -device virtio-net-pci,netdev=net,romfile= >console.log 2>&1 || status=$?
printf 'qemu_exit=%s\n' "$status" >result.txt
sha256sum --check medium-before.sha256
if [[ $status != 0 ]] || ! grep -q 'Power down' console.log; then
  echo "FAIL: installation did not power off successfully; inspect $test_root/console.log and syslog.log" >&2; exit 1
fi
echo 'PASS: fresh d-i installation powered off; medium unchanged. Target inspection still required.'
