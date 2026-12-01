"""Adapt the pinned official d-i Depthcharge image, using regular files only.

Run with Debian's /usr/bin/python3 in the development container. No mounts,
loop devices, root privileges, account preseeds or legacy rootfs are used.
"""
import argparse
import json
import lzma
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import urllib.request

from images import ROOT, OUTPUT, digest, installer

NAME = 'tillyos-magneton-debian13-installer-arm64.img'
POLICY = ROOT / 'systems/chromebook_corsola/installer'
# Debian d-i 20250803 release date; fixed timestamps keep builds reproducible.
SOURCE_DATE_EPOCH = 1754179200


def run(*args, **kwargs):
    return subprocess.run(args, check=True, **kwargs)


def firmware(cache, lock):
    cache.mkdir(parents=True, exist_ok=True)
    path = cache / Path(lock['url']).name
    if not path.exists():
        partial = path.with_suffix('.partial')
        with urllib.request.urlopen(lock['url'], timeout=60) as source:
            if not source.geturl().startswith('https://'):
                raise ValueError('Firmware redirect away from HTTPS')
            with partial.open('wb') as target:
                shutil.copyfileobj(source, target)
        if digest(partial) != lock['sha256']:
            raise ValueError('Firmware SHA256 mismatch')
        partial.rename(path)
    if digest(path) != lock['sha256']:
        raise ValueError('Cached firmware SHA256 mismatch')
    return path


def cpio_overlay(directory, archive):
    # Append with cpio itself: preserve upstream device nodes and metadata,
    # replacing its trailer with the overlay and a new trailer.
    paths = sorted(str(p.relative_to(directory)) for p in directory.rglob('*'))
    # Checkout/copy times would otherwise make each build's initrd unique.
    for path in paths:
        os.utime(directory / path, (SOURCE_DATE_EPOCH, SOURCE_DATE_EPOCH), follow_symlinks=False)
    run('cpio', '--null', '-o', '--append', '--file', str(archive), '--format=newc', '--reproducible', '--owner=0:0',
               cwd=directory, input=('\0'.join(paths) + '\0').encode(),
               stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    return archive.read_bytes()


def build(destination):
    import libfdt  # Debian python3-libfdt, not a PyPI dependency.
    if destination.exists():
        raise ValueError('Output already exists; preserve it or select a new directory')
    git = ['git', '-c', 'safe.directory=' + str(ROOT), '-C', str(ROOT)]
    source_commit = run(*git, 'rev-parse', 'HEAD', capture_output=True, text=True).stdout.strip()
    dirty = bool(run(*git, 'status', '--porcelain', capture_output=True, text=True).stdout.strip())
    upstream = installer() / 'debian-installer.img'
    lock = json.loads((POLICY / 'firmware.lock.json').read_text())
    archive = firmware(OUTPUT / 'dependencies', lock)
    destination.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix='tillyos-installer-') as temporary:
        work = Path(temporary)
        image = work / NAME
        # Query the authoritative GPT instead of assuming offsets from another image.
        start = int(run('cgpt', 'show', '-i', '1', '-b', str(upstream),
                        capture_output=True, text=True).stdout)
        sectors = int(run('cgpt', 'show', '-i', '1', '-s', str(upstream),
                          capture_output=True, text=True).stdout)
        packed = work / 'upstream.kernel'
        with upstream.open('rb') as stream:
            stream.seek(start * 512)
            packed.write_bytes(stream.read(sectors * 512))
        fit = work / 'installer.itb'
        run('vbutil_kernel', '--get-vmlinuz', str(packed), '--vmlinuz-out', str(fit))
        tree = libfdt.Fdt(bytearray(fit.read_bytes()))
        original_kernel = bytes(tree.getprop(tree.path_offset('/images/kernel-1'), 'data'))
        ramdisk = bytes(tree.getprop(tree.path_offset('/images/ramdisk-1'), 'data'))
        overlay = work / 'overlay'
        shutil.copytree(POLICY / 'overlay', overlay)
        overlay_hashes = {str(p.relative_to(overlay)): digest(p)
                          for p in sorted(overlay.rglob('*')) if p.is_file()}
        fwroot = work / 'firmware'
        run('dpkg-deb', '-x', str(archive), str(fwroot))
        # Keep Debian copyright and package itself for the standard firmware loader.
        shutil.copytree(fwroot / 'usr/lib/firmware', overlay / 'usr/lib/firmware', dirs_exist_ok=True)
        (overlay / 'firmware').mkdir()
        shutil.copyfile(archive, overlay / 'firmware' / archive.name)
        notices = overlay / 'usr/share/doc/tillyos-installer'
        notices.mkdir(parents=True)
        shutil.copyfile(fwroot / 'usr/share/doc/firmware-mediatek/copyright', notices / 'firmware-copyright')
        for path in overlay.rglob('*'):
            if path.is_dir():
                path.chmod(0o755)
            elif path.is_file():
                path.chmod(0o755 if path.suffix == '.sh' else 0o644)
        initrd_cpio = work / 'initrd.cpio'
        initrd_cpio.write_bytes(lzma.decompress(ramdisk))
        modified = lzma.compress(cpio_overlay(overlay, initrd_cpio),
                                 format=lzma.FORMAT_XZ, check=lzma.CHECK_CRC32)
        tree.resize(len(tree.as_bytearray()) + len(modified) + 65536)
        tree.setprop(tree.path_offset('/images/ramdisk-1'), 'data', modified)
        tree.pack()
        fit.write_bytes(tree.as_bytearray())
        env = dict(os.environ, SOURCE_DATE_EPOCH=str(SOURCE_DATE_EPOCH))
        run('mkimage', '-F', str(fit), env=env, stdout=subprocess.DEVNULL)
        # kernel and every existing DTB/configuration remain owned by Debian.
        check = libfdt.Fdt(bytearray(fit.read_bytes()))
        if bytes(check.getprop(check.path_offset('/images/kernel-1'), 'data')) != original_kernel:
            raise ValueError('Kernel unexpectedly changed')
        config = work / 'cmdline'
        config.write_text('kern_guid=%U --- quiet module_blacklist=snd,snd_sof_mt8186 modprobe.blacklist=snd,snd_sof_mt8186\n')
        bootloader = work / 'bootloader'
        # Same unused 512-byte stub as Debian's mkdepthcharge FIT packer.
        bootloader.write_bytes(bytes(512))
        candidate = work / 'candidate.kernel'
        keys = '/usr/share/vboot/devkeys/'
        run('vbutil_kernel', '--pack', str(candidate), '--keyblock', keys + 'kernel.keyblock',
            '--signprivate', keys + 'kernel_data_key.vbprivk', '--version', '1', '--arch', 'arm',
            '--vmlinuz', str(fit), '--config', str(config), '--bootloader', str(bootloader))
        # Firmware grows the signed FIT beyond Debian's tightly sized netboot
        # slot. Keep the original data payload, move it after a 256 MiB slot.
        data_start = int(run('cgpt', 'show', '-i', '2', '-b', str(upstream),
                             capture_output=True, text=True).stdout)
        data_size = int(run('cgpt', 'show', '-i', '2', '-s', str(upstream),
                            capture_output=True, text=True).stdout)
        start, sectors = 2048, 524288
        if candidate.stat().st_size > sectors * 512:
            raise ValueError('Adapted signed kernel exceeds 256 MiB slot')
        with image.open('wb') as stream:
            stream.truncate(1280 * 1024 * 1024)
        run('cgpt', 'create', str(image))
        run('cgpt', 'boot', '-p', str(image))
        run('cgpt', 'add', '-i', '1', '-b', str(start), '-s', str(sectors),
            '-t', 'kernel', '-l', 'TillyOS installer', '-P', '1', '-T', '1', '-S', '1', str(image))
        run('cgpt', 'add', '-i', '2', '-b', str(start + sectors), '-s', str(data_size),
            '-t', 'basicdata', '-l', 'Debian installer data', str(image))
        with upstream.open('rb') as source, image.open('r+b') as target:
            source.seek(data_start * 512)
            target.seek((start + sectors) * 512)
            remaining = data_size * 512
            while remaining:
                chunk = source.read(min(remaining, 8 * 1024 * 1024))
                if not chunk:
                    raise ValueError('Truncated upstream data partition')
                target.write(chunk)
                remaining -= len(chunk)
        with image.open('r+b') as stream:
            stream.seek(start * 512)
            stream.write(candidate.read_bytes())
            remaining = sectors * 512 - candidate.stat().st_size
            stream.write(bytes(remaining))
        reports = work / 'reports'
        run('bash', str(ROOT / 'tools/inspect-kernel.sh'), str(candidate), str(reports))
        run('cgpt', 'show', str(image), stdout=(reports / 'gpt.txt').open('w'))
        (reports / 'installer-initrd.xz').write_bytes(modified)
        (reports / 'linux').write_bytes(original_kernel)
        run('dpkg-query', '-W', stdout=(reports / 'host-packages.tsv').open('w'))
        run('zstd', '-T0', '-10', str(image), '-o', str(work / (NAME + '.zst')))
        (reports / 'source.json').write_text(json.dumps({'commit': source_commit, 'dirty': dirty,
            'debian': json.loads((ROOT / 'systems/chromebook_corsola/installer.lock.json').read_text()),
            'firmware': lock, 'overlay_sha256': overlay_hashes}, indent=2) + '\n')
        # The package manifest is d-i's installed udeb status, not target packages.
        listing = run('lsinitramfs', str(reports / 'installer-initrd.xz'), capture_output=True, text=True)
        (reports / 'initrd-files.txt').write_text(listing.stdout)
        (reports / 'build-report.txt').write_text(
            f'TillyOS Debian Installer candidate; source {source_commit}; dirty={dirty}\n'
            'Debian kernel/module ABI 6.12.117+deb13-arm64; firmware-mediatek 20250410-2\n'
            'Signed FIT and Magneton DTBs checked. No physical hardware validation.\n'
            'Installation and kernel-update acceptance remain incomplete; see docs/DEBIAN-INSTALLER.md.\n')
        with tempfile.TemporaryDirectory(prefix='.installer-pending-', dir=destination.parent) as staging:
            pending = Path(staging) / 'complete'
            pending.mkdir()
            for path in [image, work / (NAME + '.zst')]:
                shutil.copyfile(path, pending / path.name)
            shutil.copytree(reports, pending / 'reports')
            run(sys.executable, str(ROOT / 'tools/validate-installer.py'),
                str(pending / NAME), str(pending / 'reports/validation'))
            (pending / 'SHA256SUMS').write_text(''.join(
                digest(pending / name) + '  ' + name + '\n' for name in [NAME, NAME + '.zst']))
            pending.rename(destination)
    print(destination)


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('output', type=Path)
    build(parser.parse_args().output.resolve())
