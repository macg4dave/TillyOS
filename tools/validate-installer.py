"""Read-only structural validation for TillyOS d-i media (no block devices)."""
import argparse
import hashlib
import json
import lzma
import re
from pathlib import Path
import struct
import subprocess
import tempfile
import zlib

from images import ROOT, digest


def newc(data):
    """Read concatenated newc archives, retaining the last entry for overlays."""
    entries = {}
    offset = 0
    while offset < len(data):
        if data[offset] == 0:
            offset += 1
            continue
        if data[offset:offset + 6] not in (b'070701', b'070702'):
            raise ValueError(f'Invalid newc header at {offset}')
        fields = [int(data[offset + 6 + i * 8:offset + 14 + i * 8], 16) for i in range(13)]
        mode, size, namesize = fields[1], fields[6], fields[11]
        name_start = offset + 110
        name = data[name_start:name_start + namesize - 1].decode()
        start = (name_start + namesize + 3) & ~3
        end = start + size
        if end > len(data) or namesize < 1:
            raise ValueError('Truncated newc entry')
        if name != 'TRAILER!!!':
            entries[name.removeprefix('./')] = (mode, data[start:end])
        offset = (end + 3) & ~3
    return entries


def gpt(image):
    with image.open('rb') as stream:
        mbr = stream.read(512)
        if mbr[510:512] != b'\x55\xaa' or mbr[450] != 0xee:
            raise ValueError('Protective MBR missing')
        stream.seek(512)
        header = bytearray(stream.read(512))
        if header[:8] != b'EFI PART':
            raise ValueError('Missing GPT')
        size, crc = struct.unpack_from('<II', header, 12)
        struct.pack_into('<I', header, 16, 0)
        if zlib.crc32(header[:size]) != crc:
            raise ValueError('GPT header CRC mismatch')
        lba, count, width, expected = struct.unpack_from('<QIII', header, 72)
        if count > 128 or width != 128:
            raise ValueError('Unexpected GPT table geometry')
        stream.seek(lba * 512)
        table = stream.read(count * width)
        if zlib.crc32(table) != expected:
            raise ValueError('GPT table CRC mismatch')
        result = []
        for i in range(count):
            entry = table[i * width:(i + 1) * width]
            if entry[:16] == bytes(16):
                continue
            first, last, attrs = struct.unpack_from('<QQQ', entry, 32)
            if first > last or last * 512 >= image.stat().st_size - 33 * 512:
                raise ValueError('Partition outside usable disk')
            result.append((first, last, attrs, entry[:16].hex()))
        for a, b in zip(sorted(result), sorted(result)[1:]):
            if a[1] >= b[0]:
                raise ValueError('Overlapping partitions')
        # Compare backup table/header as well; independent of cgpt's display.
        backup_lba = struct.unpack_from('<Q', header, 32)[0]
        stream.seek(backup_lba * 512)
        backup = bytearray(stream.read(512))
        backup_crc = struct.unpack_from('<I', backup, 16)[0]
        struct.pack_into('<I', backup, 16, 0)
        if backup[:8] != b'EFI PART' or zlib.crc32(backup[:size]) != backup_crc:
            raise ValueError('Backup GPT header CRC mismatch')
        stream.seek(struct.unpack_from('<Q', backup, 72)[0] * 512)
        if stream.read(len(table)) != table:
            raise ValueError('Backup GPT table differs')
        return result


def validate(image, output):
    import libfdt
    if not image.is_file() or image.is_block_device():
        raise ValueError('Expected a regular image file')
    parts = gpt(image)
    if len(parts) != 2 or parts[0][3] != '5d2a3afe324fa741b725accc3285a309':
        raise ValueError('Expected kernel and data partitions')
    if (parts[0][2] >> 48) & 0x1ff != 0x111:
        raise ValueError('Kernel priority/tries/success attributes differ')
    output.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as temporary:
        work = Path(temporary)
        packed, fit = work / 'kernel', work / 'fit'
        with image.open('rb') as stream:
            stream.seek(parts[0][0] * 512)
            packed.write_bytes(stream.read((parts[0][1] - parts[0][0] + 1) * 512))
        subprocess.run(['bash', str(ROOT / 'tools/inspect-kernel.sh'), str(packed), str(output)], check=True)
        verified = (output / 'kernel-verification.txt').read_text()
        for parameter in ['kern_guid=%U', 'module_blacklist=snd,snd_sof_mt8186',
                          'modprobe.blacklist=snd,snd_sof_mt8186']:
            if parameter not in verified:
                raise ValueError('Signed boot parameter missing: ' + parameter)
        subprocess.run(['vbutil_kernel', '--get-vmlinuz', str(packed), '--vmlinuz-out', str(fit)], check=True)
        tree = libfdt.Fdt(bytearray(fit.read_bytes()))
        node = tree.first_subnode(tree.path_offset('/images'))
        fit_hashes = 0
        while node >= 0:
            content = bytes(tree.getprop(node, 'data'))
            child = tree.first_subnode(node)
            while child >= 0:
                algo = tree.getprop(child, 'algo').as_str()
                actual = (struct.pack('>I', zlib.crc32(content)) if algo == 'crc32'
                          else hashlib.new(algo, content).digest())
                if bytes(tree.getprop(child, 'value')) != actual:
                    raise ValueError('FIT payload hash mismatch: ' + tree.get_name(node))
                fit_hashes += 1
                child = tree.next_subnode(child, quiet=(libfdt.NOTFOUND,))
            node = tree.next_subnode(node, quiet=(libfdt.NOTFOUND,))
        ramdisk = bytes(tree.getprop(tree.path_offset('/images/ramdisk-1'), 'data'))
        entries = newc(lzma.decompress(ramdisk))
        for name in ['lib', 'bin', 'sbin']:
            mode, content = entries[name]
            if mode & 0o170000 != 0o120000 or content != ('usr/' + name).encode():
                raise ValueError('Broken usrmerge symlink: ' + name)
        policy = ROOT / 'systems/chromebook_corsola/installer/overlay'
        for path in policy.rglob('*'):
            if path.is_file():
                mode, content = entries[str(path.relative_to(policy))]
                if content != path.read_bytes() or (path.suffix == '.sh' and mode & 0o111 != 0o111):
                    raise ValueError('Policy missing/changed/not executable: ' + str(path))
        release = '6.12.117+deb13-arm64'
        modules = 0
        required_firmware = set()
        for name, (_, content) in entries.items():
            if name.endswith('.ko.xz'):
                module = lzma.decompress(content)
                if ('vermagic=' + release + ' ').encode() not in module:
                    raise ValueError('Mismatched module ABI: ' + name)
                if '/mt7921/' in name:
                    required_firmware.update(v.decode() for v in re.findall(rb'\x00firmware=([^\x00]+)', module))
                modules += 1
        if not modules:
            raise ValueError('No installer modules')
        firmware = [n for n in entries if '/firmware/' in n]
        for name, (_, content) in entries.items():
            if name.endswith('/modules.builtin') and (b'snd-sof-mt8186' in content or b'/snd.ko' in content):
                raise ValueError('Audio driver is built in; module blacklist cannot protect speakers')
        if not required_firmware:
            raise ValueError('MT7921 driver firmware declarations missing')
        for required in sorted(required_firmware):
            if not any(n.endswith('/firmware/' + required) for n in firmware):
                raise ValueError('Driver-declared firmware missing: ' + required)
        for name in ['usr/sbin/blockdev', 'usr/sbin/blkid', 'usr/bin/udevadm']:
            if name not in entries:
                raise ValueError('Missing media guard dependency: ' + name)
        (output / 'udeb-status').write_bytes(entries['var/lib/dpkg/status'][1])
        (output / 'validation.json').write_text(json.dumps({
            'image': str(image), 'sha256': digest(image), 'size': image.stat().st_size,
            'gpt_partitions': parts, 'module_abi': release, 'modules_checked': modules,
            'fit_hashes_checked': fit_hashes, 'firmware_entries': len(firmware), 'physical_boot': 'NOT RUN',
            'installation': 'NOT RUN', 'kernel_updates': 'NOT RUN'}, indent=2) + '\n')
    print(f'PASS structural validation: GPT, signature, Magneton DTBs, policy, {modules} matched modules and firmware')


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('image', type=Path)
    parser.add_argument('output', type=Path)
    args = parser.parse_args()
    validate(args.image.resolve(), args.output.resolve())
