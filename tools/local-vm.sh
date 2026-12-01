#!/usr/bin/env bash
# Full-system ARM64 guest: no host devices, capabilities or Docker socket.
set -euo pipefail
cd /workspace
ssh_guest() {
  ssh -i /vm/id_ed25519 -p 2222 -o BatchMode=yes -o ConnectTimeout=5 \
    -o StrictHostKeyChecking=accept-new -o UserKnownHostsFile=/vm/known_hosts root@127.0.0.1 "$@"
}
case ${1:-} in
  boot)
    cd /vm
    digest=cb7b8eeebba4ba932fbae212e4753d01ea6df1886d896ce8aee90200744bae7ef9b737de117ac9c3fd89b65a1c282f0fbaf3143769d00c619390c9c3117c052f
    if [[ ! -f base.qcow2 ]]; then
      curl --fail --location --proto '=https' --output base.partial \
        https://cloud.debian.org/images/cloud/trixie/20261130-2678/debian-13-generic-arm64-20261130-2678.qcow2
      echo "$digest  base.partial" | sha512sum --check
      mv base.partial base.qcow2
    fi
    echo "$digest  base.qcow2" | sha512sum --check
    if [[ ! -f guest.qcow2 ]]; then
      qemu-img create -f qcow2 -F qcow2 -b /vm/base.qcow2 guest.qcow2 64G
      cp /usr/share/AAVMF/AAVMF_VARS.fd vars.fd
      ssh-keygen -q -t ed25519 -N '' -f id_ed25519
      python3 - <<'PY'
import json
from pathlib import Path
config = {'disable_root': False, 'ssh_pwauth': False,
          'users': [{'name': 'root', 'ssh_authorized_keys': [Path('id_ed25519.pub').read_text().strip()]}]}
Path('user-data').write_text('#cloud-config\n' + json.dumps(config))
Path('meta-data').write_text('instance-id: magneton-build-v1\nlocal-hostname: magneton-build\n')
PY
      cloud-localds seed.img user-data meta-data
    fi
    exec qemu-system-aarch64 -machine virt -cpu max -accel tcg,thread=multi \
      -smp 4 -m 6144 -nographic \
      -drive if=pflash,format=raw,readonly=on,file=/usr/share/AAVMF/AAVMF_CODE.fd \
      -drive if=pflash,format=raw,file=/vm/vars.fd \
      -drive if=virtio,format=qcow2,file=/vm/guest.qcow2 \
      -drive if=virtio,format=raw,readonly=on,file=/vm/seed.img \
      -netdev user,id=net,hostfwd=tcp:127.0.0.1:2222-:22 -device virtio-net-pci,netdev=net,romfile=
    ;;
  ready) ssh_guest 'test -f /var/lib/cloud/instance/boot-finished && uname -m && cat /sys/devices/system/cpu/cpu0/regs/identification/midr_el1' ;;
  build)
    # Bundle contains tracked source/history, preserving Unix modes and symlinks.
    ssh_guest 'mkdir -p /compile/local /compile/source'
    scp -q -i /vm/id_ed25519 -P 2222 -o UserKnownHostsFile=/vm/known_hosts \
      /workspace/build/source.bundle root@127.0.0.1:/compile/source.bundle
    scp -q -i /vm/id_ed25519 -P 2222 -o UserKnownHostsFile=/vm/known_hosts \
      /workspace/tools/build-packages.txt root@127.0.0.1:/compile/build-packages.txt
    ssh_guest 'bash -s' <<'GUEST'
set -euo pipefail
exec 8>/compile/.local-driver.lock
flock -n 8 || { echo 'Another local VM operation is active' >&2; exit 1; }
id=$(date -u +%Y%m%dT%H%M%SZ)
apt-get update
xargs apt-get -o APT::Keep-Downloaded-Packages=true install -y --no-install-recommends </compile/build-packages.txt
git clone -b magneton-testing /compile/source.bundle "/compile/source/$id"
cd "/compile/source/$id"
mkdir -p "/compile/local/runs/$id"
export IMAGEBUILDER_ISOLATED_VM=1 IB_BASE=/compile/local
export BUILD_ROOT="$IB_BASE/runs/$id/root" MOUNT_POINT="$IB_BASE/runs/$id/mnt"
export IMAGE_DIR="$IB_BASE/runs/$id/images"
make test
make build
printf '%s\n' "$IMAGE_DIR" >/compile/local/latest-success
GUEST
    ;;
  clean)
    ssh_guest bash -s <<'GUEST'
set -euo pipefail
cd "/compile/source/$(ls -1 /compile/source | sort | tail -1)"
bash tools/clean.sh
GUEST
    ;;
  inspect)
    image=$(realpath "${2:?Specify a raw image below /workspace/build}")
    [[ "$image" == /workspace/build/* && -f "$image" && "$image" == *.img ]]
    target=$(ssh_guest 'mktemp -d /compile/local/validation.XXXXXX')
    [[ "$target" =~ ^/compile/local/validation\.[a-zA-Z0-9]+$ ]]
    scp -q -i /vm/id_ed25519 -P 2222 -o UserKnownHostsFile=/vm/known_hosts \
      "$image" "root@127.0.0.1:$target/image.img"
    ssh_guest bash -s -- "$target" <<'GUEST'
set -euo pipefail
target=$1
exec 9>/compile/local/.imagebuilder.lock
flock -n 9 || { echo 'Build workspace is busy' >&2; exit 1; }
cd "/compile/source/$(ls -1 /compile/source | sort | tail -1)"
export IB_BASE=/compile/local IMAGEBUILDER_ISOLATED_VM=1
bash tools/preflight.sh
bash tools/validate-image.sh "$target/image.img"
rm -- "$target/image.img"
GUEST
    ;;
  export)
    # Stream only the completed directory; host extracts into a new output folder.
    ssh_guest bash -s <<'GUEST'
set -euo pipefail
tar -C "$(cat /compile/local/latest-success)" -cf - .
GUEST
    ;;
  *) echo 'Usage: local-vm.sh boot|ready|build|export|clean|inspect [image]' >&2; exit 2 ;;
esac
