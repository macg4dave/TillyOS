"""Persistent local image catalogue and Windows/Docker workflow entry point."""
import argparse
import hashlib
from pathlib import Path
import subprocess
import shutil
import sys

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / 'build' / 'images'


def run(*args, **kwargs):
    return subprocess.run(args, cwd=ROOT, check=True, **kwargs)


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


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('action', choices=['download', 'validate', 'decompress', 'list'])
    parser.add_argument('path', nargs='?', type=Path)
    parser.add_argument('--run-id', type=int)
    args = parser.parse_args()
    if args.action == 'download':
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


if __name__ == '__main__':
    try:
        main()
    except (ValueError, OSError, subprocess.CalledProcessError, TimeoutError, RuntimeError) as error:
        sys.exit(str(error))
