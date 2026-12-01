"""Inspect an actual d-i target without mounting it or attaching devices."""
import importlib.util
import json
import lzma
from pathlib import Path
import re
import struct
import subprocess
import sys
import tempfile
import uuid

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
spec = importlib.util.spec_from_file_location('installer_validator', ROOT / 'tools/validate-installer.py')
validator = importlib.util.module_from_spec(spec)
spec.loader.exec_module(validator)


def run(*args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)


def copy_partition(image, part, output):
    # Preserve holes in the throwaway filesystem copy; never mount guest data.
    with image.open('rb') as source, output.open('wb') as target:
        source.seek(part[0] * 512)
        remaining = (part[1] - part[0] + 1) * 512
        while remaining:
            data = source.read(min(remaining, 8 * 1024 * 1024))
            if not data:
                raise ValueError('Truncated target partition')
            if data.strip(b'\0'):
                target.write(data)
            else:
                target.seek(len(data), 1)
            remaining -= len(data)
        target.truncate()


def inspect(directory, reports):
    image = directory / 'target.img'
    if not image.is_file() or image.is_block_device():
        raise ValueError('Expected the owned regular virtual target')
    parts = validator.gpt(image)
    kernel_type = '5d2a3afe324fa741b725accc3285a309'
    if len(parts) != 3 or any(p[3] != kernel_type for p in parts[:2]):
        raise ValueError('Expected two ChromeOS kernel slots and a root')
    reports.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='tillyos-target-') as temporary:
        work = Path(temporary)
        root = work / 'root.ext4'
        copy_partition(image, parts[2], root)
        run('e2fsck', '-fn', str(root), stdout=subprocess.PIPE, stderr=subprocess.PIPE)

        def read(path):
            data = run('debugfs', '-R', 'cat ' + path, str(root), capture_output=True).stdout
            if not data:
                raise ValueError('Missing/empty target file: ' + path)
            return data.decode()

        passwd = [line.split(':') for line in read('/etc/passwd').splitlines()]
        personal = [p[0] for p in passwd if 1000 <= int(p[2]) < 60000]
        if personal != ['vmtest'] or any(p[0] == 'linux' for p in passwd):
            raise ValueError('Unexpected personal/default accounts')
        shadow = dict(line.split(':', 1) for line in read('/etc/shadow').splitlines())
        expected = (directory / 'expected-password-hash').read_text().strip()
        if shadow['vmtest'].split(':')[0] != expected or shadow['root'][0] not in '!*':
            raise ValueError('d-i did not install the requested private credential policy')
        policy = ROOT / 'systems/chromebook_corsola/installer/overlay/etc/modprobe.d/magneton-audio-disabled.conf'
        if read('/etc/modprobe.d/magneton-audio-disabled.conf') != policy.read_text():
            raise ValueError('Target audio restriction differs')
        steelix = ROOT / 'systems/chromebook_corsola/installer/overlay/usr/share/tillyos/depthcharge-tools-steelix.conf'
        if read('/etc/depthcharge-tools/config.d/tillyos-steelix') != steelix.read_text():
            raise ValueError('Target depthcharge-tools Magneton dt-compatible override differs')
        status =read('/var/lib/dpkg/status')
        packages = {}
        for paragraph in status.split('\n\n'):
            fields = dict(line.split(': ', 1) for line in paragraph.splitlines()
                          if ': ' in line and not line.startswith(' '))
            if fields.get('Status') == 'install ok installed':
                packages[fields['Package']] = fields
        firmware = json.loads((ROOT / 'systems/chromebook_corsola/installer/firmware.lock.json').read_text())
        if packages['firmware-mediatek']['Version'] != firmware['version']:
            raise ValueError('Pinned firmware package was not installed')
        if 'depthcharge-tools' not in packages or 'velvet-tools' in packages:
            raise ValueError('Target boot tools differ from Debian policy')
        kernels = [name.removeprefix('linux-image-') for name in packages if re.fullmatch(r'linux-image-[0-9][A-Za-z0-9.+-]*', name)]
        if len(kernels) != 1:
            raise ValueError('Expected one initial Debian kernel package')
        release = kernels[0]
        if 'CONFIG_SND=m\n' not in read('/boot/config-' + release):
            raise ValueError('Target sound core is not modular')
        for hook in ['/etc/initramfs/post-update.d/depthcharge-tools',
                     '/etc/kernel/postinst.d/zz-depthcharge-tools']:
            if 'depthchargectl write' not in read(hook):
                raise ValueError('Debian kernel update hook missing')
        fs_uuid = run('blkid', '-p', '-s', 'UUID', '-o', 'value', str(root), capture_output=True, text=True).stdout.strip()
        if fs_uuid not in read('/etc/fstab'):
            raise ValueError('fstab does not identify the new root UUID')
        with image.open('rb') as source:
            source.seek(512 + 72)
            table = struct.unpack('<Q', source.read(8))[0]
            source.seek(table * 512 + 2 * 128 + 16)
            part_uuid = str(uuid.UUID(bytes_le=source.read(16)))
        populated = 0
        for index, part in enumerate(parts[:2], 1):
            slot = work / f'kernel-{index}'
            copy_partition(image, part, slot)
            with slot.open('rb') as source:
                magic = source.read(8)
            if magic == bytes(8):
                continue  # Stock d-i initially writes one slot; report it explicitly.
            slot_reports = reports / f'kernel-{index}'
            run('bash', str(ROOT / 'tools/inspect-kernel.sh'), str(slot), str(slot_reports))
            config = (slot_reports / 'kernel-verification.txt').read_text().lower().split()
            if not any(root_id in config for root_id in ['root=uuid=' + fs_uuid, 'root=partuuid=' + part_uuid]):
                raise ValueError('Signed target kernel root identity differs')
            if not ((part[2] >> 48) & 15) or not ((part[2] >> 52) & 31):
                raise ValueError('Written target slot is not bootable')
            populated += 1
        if not populated:
            raise ValueError('No signed target boot image')
        (reports / 'packages.tsv').write_text(''.join(f'{name}\t{p["Version"]}\t{p["Architecture"]}\n' for name, p in sorted(packages.items())))
        (reports / 'result.json').write_text(json.dumps({
            'packages': len(packages), 'kernel': release, 'firmware': firmware['version'],
            'signed_populated_slots': populated, 'personal_accounts': personal,
            'physical_boot': 'NOT RUN', 'kernel_upgrade_and_rollback': 'NOT RUN'}, indent=2) + '\n')
    print('PASS: installed account/credentials, root/fstab, firmware, audio, update hooks and signed boot metadata')


if __name__ == '__main__':
    if len(sys.argv) != 3:
        raise SystemExit('Usage: installer-target-test.py private-test-directory report-directory')
    inspect(Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve())
