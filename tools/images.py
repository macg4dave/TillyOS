"""Persistent local image catalogue and Windows/Docker workflow entry point."""
import argparse
import hashlib
import gzip
import json
import tempfile
import urllib.request
from pathlib import Path
import subprocess
import shutil
import sys
import tarfile
import time
from datetime import datetime, timezone

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / 'build' / 'images'


def run(*args, **kwargs):
    return subprocess.run(args, cwd=ROOT, check=True, **kwargs)


def run_logged(log, *args):
    with log.open('w', encoding='utf-8') as output:
        process = subprocess.Popen(args, cwd=ROOT, stdout=subprocess.PIPE,
                                   stderr=subprocess.STDOUT, text=True, errors='replace')
        for line in process.stdout:
            print(line, end='', flush=True)
            output.write(line)
            output.flush()
        status = process.wait()
        if status:
            raise RuntimeError(f'Local build failed ({status}); diagnostics retained at {log}')


def digest(path):
    with path.open('rb') as stream:
        return hashlib.file_digest(stream, 'sha256').hexdigest()


def checksums(directory):
    result = {}
    for line in (directory / 'SHA256SUMS').read_text().splitlines():
        value, name = line.split(maxsplit=1)
        name = name.removeprefix('*').removeprefix('./')
        if Path(name).name != name or len(value) != 64:
            raise ValueError('Unsafe checksum entry')
        int(value, 16)
        result[name] = value.lower()
    return result


def validate(directory):
    sums = checksums(directory)
    found = 0
    for name, expected in sums.items():
        path = directory / name
        if path.is_file():
            actual = digest(path)
            if actual != expected:
                raise ValueError(f'SHA256 mismatch: {path}')
            print(f'PASS {path} {path.stat().st_size} bytes SHA256 {actual}', flush=True)
            found += 1
    if not found:
        raise ValueError('No image found for recorded checksums')
    return sums


def decompress(directory):
    sums = validate(directory)
    names = [n for n in sums if n.endswith('.img.zst')]
    if len(names) != 1 or names[0][:-4] not in sums:
        raise ValueError('Need exactly one compressed and raw image checksum')
    compressed = directory / names[0]
    target = directory / names[0][:-4]
    if target.exists():
        if digest(target) != sums[target.name]:
            raise ValueError('Existing raw image has wrong checksum; preserve and inspect it')
        return target
    relative = compressed.relative_to(ROOT).as_posix()
    temporary = target.with_suffix('.img.partial')
    with temporary.open('wb') as output:
        run('docker', 'compose', 'run', '--rm', '-T', 'dev', 'zstd', '-dc',
            '/workspace/' + relative, stdout=output)
    if digest(temporary) != sums[target.name]:
        raise ValueError('Raw image SHA256 mismatch; partial retained')
    temporary.replace(target)
    print(f'Rufus image: {target}', flush=True)
    validate(directory)
    return target


def build():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    branch = run('git', 'branch', '--show-current', capture_output=True, text=True).stdout.strip()
    if branch != 'magneton-testing':
        raise ValueError('Switch to magneton-testing before building')
    # A Git bundle preserves executable bits/symlinks from a Windows checkout.
    if run('git', 'status', '--porcelain', capture_output=True, text=True).stdout.strip():
        raise ValueError('Commit source first: local builds require a clean source identity')
    run('git', 'bundle', 'create', 'build/source.bundle', 'magneton-testing')
    run('docker', 'compose', 'build', 'vm')
    run('docker', 'compose', 'up', '-d', 'vm')
    deadline = time.monotonic() + 1800
    while True:
        status = subprocess.run(['docker', 'compose', 'exec', '-T', 'vm', 'bash',
                                 'tools/local-vm.sh', 'ready'], cwd=ROOT,
                                stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        if status.returncode == 0:
            print(status.stdout.decode(), flush=True)
            break
        running = run('docker', 'compose', 'ps', '--status', 'running', '--quiet',
                      'vm', capture_output=True, text=True).stdout.strip()
        if not running:
            run('docker', 'compose', 'logs', '--tail', '80', 'vm')
            raise RuntimeError('ARM64 VM exited before readiness; inspect the logs above')
        if time.monotonic() >= deadline:
            run('docker', 'compose', 'logs', '--tail', '80', 'vm')
            raise TimeoutError('ARM64 guest readiness failed; inspect docker compose logs vm')
        print('Waiting for ARM64 guest boot/cloud-init (30 minute deadline)...', flush=True)
        time.sleep(10)
    identity = datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ')
    logs = ROOT / 'build' / 'logs'
    logs.mkdir(parents=True, exist_ok=True)
    run_logged(logs / ('local-' + identity + '.log'), 'docker', 'compose', 'exec',
               '-T', 'vm', 'bash', 'tools/local-vm.sh', 'build')
    export_completed(identity)


def export_completed(identity=None):
    """Allow an interrupted host export to resume without rebuilding the guest."""
    identity = identity or datetime.now(timezone.utc).strftime('%Y%m%dT%H%M%SZ')
    OUTPUT.mkdir(parents=True, exist_ok=True)
    pending = OUTPUT / ('local-' + identity + '.pending')
    pending.mkdir()
    archive = pending / 'export.tar.partial'
    with archive.open('wb') as stream:
        run('docker', 'compose', 'exec', '-T', 'vm', 'bash', 'tools/local-vm.sh',
            'export', stdout=stream)
    with tarfile.open(archive) as source:
        source.extractall(pending, filter='data')
    archive.unlink()
    sums = validate(pending)
    raw = [name for name in sums if name.endswith('.img')]
    if len(raw) != 1 or raw[0] + '.zst' not in sums:
        raise ValueError('Completed build needs checksums for both raw and compressed images')
    required = {raw[0], raw[0] + '.zst', 'build-report.txt', 'packages.tsv',
                'host-packages.tsv', 'kernel-verification.txt', 'installer-validation.txt'}
    if any(not (pending / name).is_file() for name in required):
        raise ValueError('Completed build export is missing images or validation/provenance reports')
    pending.rename(OUTPUT / ('local-' + identity))
    print(f'Completed: {OUTPUT / ("local-" + identity)}', flush=True)


def installer():
    """Acquire Debian's unmodified Depthcharge installer; never write a device."""
    lock = json.loads((ROOT / 'systems/chromebook_corsola/installer.lock.json').read_text())
    destination = OUTPUT / ('debian-installer-' + lock['version'])
    name = 'debian-installer.img.gz'
    OUTPUT.mkdir(parents=True, exist_ok=True)
    if destination.exists():
        # Recheck the repository pins, not a potentially modified local manifest.
        if (digest(destination / name) != lock['compressed_sha256'] or
                digest(destination / name[:-3]) != lock['raw_sha256']):
            raise ValueError('Existing Debian Installer differs from pinned hashes; preserve and inspect it')
        return destination
    with tempfile.TemporaryDirectory(prefix='debian-installer-', dir=OUTPUT) as temporary:
        pending = Path(temporary) / 'complete'
        pending.mkdir()
        for remote, local in [('SHA256SUMS', 'upstream-SHA256SUMS'), (lock['image'], name)]:
            with urllib.request.urlopen(lock['base_url'] + remote, timeout=60) as source:
                if not source.geturl().startswith('https://'):
                    raise ValueError('Debian download redirected away from HTTPS')
                with (pending / local).open('wb') as target:
                    shutil.copyfileobj(source, target)
            expected = lock['checksums_sha256'] if remote == 'SHA256SUMS' else lock['compressed_sha256']
            if digest(pending / local) != expected:
                raise ValueError('Pinned Debian Installer SHA256 mismatch: ' + remote)
        with gzip.open(pending / name, 'rb') as source, (pending / name[:-3]).open('wb') as target:
            shutil.copyfileobj(source, target)
        raw = pending / name[:-3]
        if raw.stat().st_size != lock['raw_size'] or digest(raw) != lock['raw_sha256']:
            raise ValueError('Pinned Debian Installer raw size/SHA256 mismatch')
        (pending / 'SHA256SUMS').write_text(
            lock['compressed_sha256'] + '  ' + name + '\n' +
            lock['raw_sha256'] + '  ' + raw.name + '\n', encoding='utf-8')
        (pending / 'installer-source.json').write_text(json.dumps(lock, indent=2) + '\n', encoding='utf-8')
        (pending / 'build-report.txt').write_text(
            'Official Debian Installer ' + lock['version'] + '\n' +
            'Unmodified upstream Depthcharge netboot image; SHA256 verified.\n' +
            'NOT VALIDATED: Magneton boot, audio safety, installation, updates or recovery.\n', encoding='utf-8')
        pending.rename(destination)
    return destination


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['build', 'export', 'download', 'installer', 'validate', 'decompress', 'list', 'clean'])
    parser.add_argument('path', nargs='?', type=Path)
    parser.add_argument('--run-id', type=int)
    parser.add_argument('--full', action='store_true', help='Repeat read-only structural checks in the provisioned local ARM64 VM')
    args = parser.parse_args()
    if args.action == 'build':
        build()
    elif args.action == 'export':
        export_completed()
    elif args.action == 'installer':
        print(installer())
        print('Research candidate only: see docs/DEBIAN-INSTALLER.md before any hardware test.')
    elif args.action == 'download':
        shell = shutil.which('powershell') or shutil.which('pwsh') or shutil.which('powershell.exe')
        if shell is None:
            raise ValueError('Candidate download requires PowerShell and authenticated GitHub CLI')
        command = [shell, '-NoProfile', '-File', 'tools/download-candidate.ps1']
        if args.run_id:
            command += ['-RunId', str(args.run_id)]
        run(*command)
    elif args.action in ('validate', 'decompress'):
        if args.path is None:
            parser.error('Specify an image directory containing SHA256SUMS')
        directory = args.path.resolve()
        if args.action == 'validate':
            validate(directory)
            if args.full:
                raw = decompress(directory)
                relative = raw.relative_to(ROOT / 'build').as_posix()
                run_logged(directory / 'local-validation.log', 'docker', 'compose', 'exec',
                           '-T', 'vm', 'bash', 'tools/local-vm.sh', 'inspect',
                           '/workspace/build/' + relative)
            else:
                print('Transport/content checksums passed; filesystem/installer evidence is in retained build reports.')
        else:
            decompress(directory)
    elif args.action == 'list':
        for path in sorted(OUTPUT.glob('*')):
            print(path)
            for image in sorted(path.glob('*.img*')):
                print(f'  {image.name}: {image.stat().st_size:,} bytes')
            report = path / 'build-report.txt'
            if report.exists():
                print('  source: ' + report.read_text().splitlines()[0])
            sums = path / 'SHA256SUMS'
            if sums.exists():
                print(sums.read_text(), end='')
    else:
        # Existing VM cleanup checks locks/mounts and removes empty directories only.
        run('docker', 'compose', 'exec', '-T', 'vm', 'bash', 'tools/local-vm.sh', 'clean')


if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError, TimeoutError, RuntimeError) as error:
        sys.exit(str(error))
