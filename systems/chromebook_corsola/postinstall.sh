#!/bin/bash
set -e -o pipefail

cp -v etc/X11/xorg.conf.d.samples/11-modesetting.conf etc/X11/xorg.conf.d
cp -v etc/X11/xorg.conf.d.samples/13-panfrost-swapped-dri-nodes.conf etc/X11/xorg.conf.d
cp -v etc/X11/xorg.conf.d.samples/31-monitor.conf etc/X11/xorg.conf.d
cp -v etc/X11/xorg.conf.d.samples/51-touchpad.conf etc/X11/xorg.conf.d

# Keep both codec variants unavailable pending safe physical audio validation.
for codec in sof-mt8186_rt10 sof-mt8186_rt56; do
  rm -f "usr/share/alsa/ucm2/conf.d/$codec"
  if [ -d "usr/share/alsa/ucm2/$codec" ]; then
    mv "usr/share/alsa/ucm2/$codec" "usr/share/alsa/ucm2/$codec.off"
  fi
done
# Prevent even a newer package's alternate UCM from activating the SOF card.
mkdir -p etc/modprobe.d
printf '%s\n' 'blacklist snd_sof_mt8186' 'install snd_sof_mt8186 /bin/false' > etc/modprobe.d/magneton-audio-disabled.conf

# Ship the same reviewed installer source used by VM regression tests.
install_dir=usr/local/lib/magneton-imagebuilder
mkdir -p "$install_dir/scripts" "$install_dir/tools" "$install_dir/systems/chromebook_corsola"
cp "$WORKDIR/scripts/build-runtime.sh" "$WORKDIR/scripts/chromebook-functions.sh" "$WORKDIR/scripts/board-functions.sh" "$install_dir/scripts/"
install -m 0755 "$WORKDIR/tools/install-to-emmc.sh" "$WORKDIR/tools/magneton-doctor.sh" "$install_dir/tools/"
mkdir -p usr/local/bin
ln -sfn ../lib/magneton-imagebuilder/tools/install-to-emmc.sh usr/local/bin/magneton-install
ln -sfn ../lib/magneton-imagebuilder/tools/magneton-doctor.sh usr/local/bin/magneton-doctor
install -Dm 0644 "$WORKDIR/tools/device-packages.txt" usr/local/share/magneton-imagebuilder/device-packages.txt
cp "$WORKDIR/systems/chromebook_corsola/gpt-partitions.txt" "$install_dir/systems/chromebook_corsola/"
