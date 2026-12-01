"""Offline failure-path checks for the file-only d-i adapter."""
import importlib.util
import io
import json
import os
from pathlib import Path
import sys
import subprocess
import struct
import tempfile
import unittest
import zlib
from unittest.mock import patch

ROOT = Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))


def load(name):
    spec = importlib.util.spec_from_file_location(name, ROOT / 'tools' / (name + '.py'))
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


media = load('installer-media')
validator = load('validate-installer')


def entry(name, content, mode=0o100644):
    fields = [1, mode, 0, 0, 1, 0, len(content), 0, 0, 0, 0, len(name) + 1, 0]
    header = b'070701' + ''.join(f'{f:08x}' for f in fields).encode() + name.encode() + b'\0'
    header += bytes(-len(header) % 4)
    return header + content + bytes(-len(content) % 4)


class InstallerTests(unittest.TestCase):
    def test_gpt_crc_backup_geometry_and_overlap(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'disk.img'
            def fixture(second_start=128):
                table = bytearray(128 * 128)
                for index, first, last in [(0, 64, 127), (1, second_start, 255)]:
                    table[index * 128:index * 128 + 16] = bytes.fromhex('5d2a3afe324fa741b725accc3285a309')
                    struct.pack_into('<QQQ', table, index * 128 + 32, first, last, 0x111 << 48)
                def header(current, other, entries_lba):
                    data = bytearray(512)
                    data[:8] = b'EFI PART'
                    struct.pack_into('<IIIIQQQQ', data, 8, 0x10000, 92, 0, 0, current, other, 34, 2014)
                    struct.pack_into('<QIII', data, 72, entries_lba, 128, 128, zlib.crc32(table))
                    struct.pack_into('<I', data, 16, zlib.crc32(data[:92]))
                    return data
                image = bytearray(2048 * 512)
                image[450] = 0xee
                image[510:512] = b'\x55\xaa'
                image[512:1024] = header(1, 2047, 2)
                image[1024:1024 + len(table)] = table
                image[2015 * 512:2047 * 512] = table
                image[2047 * 512:] = header(2047, 1, 2015)
                return image
            path.write_bytes(fixture())
            self.assertEqual(len(validator.gpt(path)), 2)
            for offset in [520, 1024, 2047 * 512 + 10, 2015 * 512]:
                damaged = fixture()
                damaged[offset] ^= 1
                path.write_bytes(damaged)
                with self.subTest(offset=offset), self.assertRaises(ValueError):
                    validator.gpt(path)
            path.write_bytes(fixture(second_start=100))
            with self.assertRaisesRegex(ValueError, 'Overlapping'):
                validator.gpt(path)

    def test_overlay_last_archive_wins_and_preserves_modes(self):
        data = entry('etc/policy', b'old') + entry('TRAILER!!!', b'') + bytes(16)
        data += entry('etc/policy', b'new', 0o100755) + entry('TRAILER!!!', b'')
        self.assertEqual(validator.newc(data)['etc/policy'], (0o100755, b'new'))

    def test_overlay_archive_independent_of_checkout_mtimes(self):
        # The same source must give the same initrd whenever it was checked out.
        outputs = []
        for mtime in [1000000000, 1900000000]:
            with tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                overlay = root / 'overlay'
                (overlay / 'etc').mkdir(parents=True)
                (overlay / 'etc/policy').write_bytes(b'policy\n')
                for path in [overlay / 'etc/policy', overlay / 'etc']:
                    os.utime(path, (mtime, mtime))
                archive = root / 'initrd.cpio'
                archive.write_bytes(subprocess.run(['cpio', '-o', '--format=newc'], input=b'',
                                                   capture_output=True, check=True).stdout)
                outputs.append(media.cpio_overlay(overlay, archive))
        self.assertEqual(outputs[0], outputs[1])

    def test_reject_broken_cpio(self):
        for data in [b'bad', entry('test', b'abcd')[:-2]]:
            with self.subTest(data=data), self.assertRaises(ValueError):
                validator.newc(data)

    def test_firmware_reuses_verified_cache(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'firmware.deb'
            path.write_bytes(b'verified fixture')
            lock = {'url': 'https://example.test/firmware.deb', 'sha256': media.digest(path)}
            with patch.object(media.urllib.request, 'urlopen', side_effect=AssertionError('network')):
                self.assertEqual(media.firmware(Path(directory), lock), path)

    def test_firmware_rejects_corrupt_cache_without_overwrite(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'firmware.deb'
            path.write_bytes(b'corrupt')
            with self.assertRaisesRegex(ValueError, 'Cached firmware'):
                media.firmware(Path(directory), {'url': 'https://example.test/firmware.deb', 'sha256': '0' * 64})
            self.assertEqual(path.read_bytes(), b'corrupt')

    def test_firmware_failed_network_does_not_publish(self):
        with tempfile.TemporaryDirectory() as directory:
            with patch.object(media.urllib.request, 'urlopen', side_effect=OSError('offline')):
                with self.assertRaises(OSError):
                    media.firmware(Path(directory), {'url': 'https://example.test/fw.deb'})
            self.assertFalse((Path(directory) / 'fw.deb').exists())

    def test_firmware_rejects_redirect_and_wrong_digest(self):
        for url in ['http://example.test/fw.deb', 'https://example.test/fw.deb']:
            with self.subTest(url=url), tempfile.TemporaryDirectory() as directory:
                source = io.BytesIO(b'wrong contents')
                source.geturl = lambda: url
                with patch.object(media.urllib.request, 'urlopen', return_value=source):
                    with self.assertRaises(ValueError):
                        media.firmware(Path(directory), {'url': 'https://example.test/fw.deb', 'sha256': '0' * 64})
                self.assertFalse((Path(directory) / 'fw.deb').exists())

    def test_no_account_or_disk_confirmation_preseed(self):
        preseed = (media.POLICY / 'overlay/preseed.cfg').read_text()
        for forbidden in ['passwd/', 'user-setup/', 'partman-auto/disk', 'partman/confirm',
                          'preseed/late_command', 'autologin']:
            self.assertNotIn(forbidden, preseed)
        self.assertEqual(preseed.count('method{ cros }'), 2)
        json.loads((media.POLICY / 'firmware.lock.json').read_text())
        audio = (media.POLICY / 'overlay/etc/modprobe.d/magneton-audio-disabled.conf').read_text()
        self.assertIn('install snd /bin/false', audio)
        self.assertIn('install snd_sof_mt8186 /bin/false', audio)

    def test_medium_guard_and_fail_closed_paths_without_devices(self):
        original = (media.POLICY / 'overlay/usr/lib/partman/init.d/01tillyos-media.sh').read_text()
        for case in ['valid', 'missing', 'ambiguous', 'probe-failed']:
            with self.subTest(case=case), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                for name in ['dev', 'sys/class/block', 'sys/block', 'devices/block/sda/sda1',
                             'devices/block/sda/sda2', 'devices/block/sdb']:
                    (root / name).mkdir(parents=True, exist_ok=True)
                for name in ['sda', 'sda1', 'sda2', 'sdb']:
                    (root / 'dev' / name).touch()
                for name in ['sda1', 'sda2']:
                    (root / 'devices/block/sda' / name / 'partition').write_text('1')
                for name in ['sda', 'sda1', 'sda2', 'sdb']:
                    target = root / 'devices/block' / ('sda/' + name if name in ['sda1', 'sda2'] else name)
                    (root / 'sys/class/block' / name).symlink_to(target)
                for name in ['sda', 'sdb']:
                    (root / 'sys/block' / name).symlink_to(root / 'devices/block' / name)
                (root / 'cmdline').write_text('quiet' if case == 'missing' else 'kern_guid=ABCDEF01-2345-6789-ABCD-0123456789AB quiet')
                script = original.replace('/proc/cmdline', str(root / 'cmdline'))
                script = script.replace('/run/tillyos-install-medium', str(root / 'medium'))
                for prefix in ['/sys/class/block', '/sys/block', '/dev/']:
                    script = script.replace(prefix, str(root) + prefix)
                (root / 'guard.sh').write_text(script)
                matches = str(root / 'dev/sda1')
                if case == 'ambiguous':
                    matches += '\n' + str(root / 'dev/sdb')
                # Every command with write capability is mocked; no real disks.
                harness = '''set -eu
function [ { if [[ $1 == -b ]]; then test -f "$2"; else builtin [ "$@"; fi; }
udevadm() { :; }
logger() { :; }
blkid() {
    if [[ $CASE == probe-failed || $2 != PARTUUID=abcdef01-2345-6789-abcd-0123456789ab ]]; then return 2; fi
    printf '%s\\n' "$MATCHES"
}
blockdev() { if [[ $1 == --getro ]]; then echo 1; else printf '%s\\n' "$2" >>"$LOG"; fi; }
source "$GUARD"
'''
                import os
                env = dict(os.environ, CASE=case, MATCHES=matches, LOG=str(root / 'writes'), GUARD=str(root / 'guard.sh'))
                result = subprocess.run(['bash', '-c', harness], env=env, capture_output=True, text=True)
                self.assertEqual(result.returncode, 0 if case == 'valid' else 1, result.stderr)
                protected = (root / 'writes').read_text().splitlines() if (root / 'writes').exists() else []
                expected = ['sda', 'sda1', 'sda2'] if case == 'valid' else []
                self.assertEqual(protected, [str(root / 'dev' / name) for name in expected])
                if case == 'valid':
                    self.assertEqual((root / 'medium').read_text().strip(), str(root / 'dev/sda'))

    def test_overlay_preserves_usrmerge(self):
        for name in ['lib', 'bin', 'sbin']:
            self.assertFalse((media.POLICY / 'overlay' / name).exists())

    def test_partman_discards_only_the_readonly_medium(self):
        original = (media.POLICY / 'overlay/usr/lib/partman/init.d/31tillyos-media-hide.sh').read_text()
        for case in ['valid', 'wrong-device', 'not-readonly']:
            with self.subTest(case=case), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                devices = root / 'devices'
                medium = devices / '=dev=sda'
                target = devices / '=dev=sdb'
                medium.mkdir(parents=True)
                target.mkdir()
                (medium / 'device').write_text('/dev/sdb' if case == 'wrong-device' else '/dev/sda')
                (target / 'device').write_text('/dev/sdb')
                (root / 'record').write_text('/dev/sda\n')
                (root / 'base.sh').write_text(f'''DEVICES={devices}
# Real partman-base treats this optional, unset variable as an empty string.
if [ "$PARTMAN_TEST" ]; then exit 22; fi
open_dialog() {{ printf '%s %s\\n' "$PWD" "$1" >>{root / 'closed'}; }}
close_dialog() {{ :; }}
blockdev() {{ echo {0 if case == 'not-readonly' else 1}; }}
''')
                script = original.replace('/lib/partman/lib/base.sh', str(root / 'base.sh'))
                script = script.replace('/run/tillyos-install-medium', str(root / 'record'))
                result = subprocess.run(['sh', '-c', script], capture_output=True, text=True)
                self.assertEqual(result.returncode, 0 if case == 'valid' else 1, result.stderr)
                self.assertTrue(target.exists())
                self.assertEqual(medium.exists(), case != 'valid')
                if case == 'valid':
                    self.assertEqual((root / 'closed').read_text().strip(), str(medium) + ' CLOSE')
                else:
                    self.assertFalse((root / 'closed').exists())

    def test_target_policy_uses_pinned_local_firmware_before_kernel_install(self):
        original = (media.POLICY / 'overlay/usr/lib/post-base-installer.d/05tillyos-audio.sh').read_text()
        for fail in [False, True]:
            with self.subTest(fail=fail), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                for name in ['target/tmp', 'installer/etc/modprobe.d', 'firmware', 'bin']:
                    (root / name).mkdir(parents=True, exist_ok=True)
                policy = 'install snd /bin/false\n'
                (root / 'installer/etc/modprobe.d/magneton-audio-disabled.conf').write_text(policy)
                (root / 'firmware/firmware-mediatek_fixture_all.deb').write_bytes(b'pinned package fixture')
                apt = root / 'bin/apt-install'
                apt.write_text('''#!/bin/sh
case "$1" in /tmp/*/firmware-mediatek.deb) ;; *) exit 100 ;; esac
test "$(cat "$TEST_ROOT/target$1")" = 'pinned package fixture' || exit 101
printf '%s\\n' "$1" >"$TEST_ROOT/apt-called"
exit "$TEST_APT_STATUS"
''')
                apt.chmod(0o755)
                script = original.replace('/target', str(root / 'target'))
                script = script.replace('/etc/modprobe.d/magneton-audio-disabled.conf',
                                        str(root / 'installer/etc/modprobe.d/magneton-audio-disabled.conf'))
                script = script.replace('/firmware/', str(root / 'firmware') + '/')
                import os
                env = dict(os.environ, PATH=str(root / 'bin') + os.pathsep + os.environ['PATH'],
                           TEST_ROOT=str(root), TEST_APT_STATUS='9' if fail else '0')
                result = subprocess.run(['sh', '-c', script], env=env, capture_output=True, text=True)
                self.assertEqual(result.returncode, 9 if fail else 0, result.stderr)
                self.assertEqual((root / 'target/etc/modprobe.d/magneton-audio-disabled.conf').read_text(), policy)
                self.assertEqual(list((root / 'target/tmp').iterdir()), [])

    def test_target_gets_upstream_steelix_dt_compatible_override(self):
        overlay = media.POLICY / 'overlay'
        source = overlay / 'usr/share/tillyos/depthcharge-tools-steelix.conf'
        hook = (overlay / 'usr/lib/post-base-installer.d/06tillyos-depthcharge.sh').read_text()
        import configparser
        parsed = configparser.ConfigParser()
        parsed.read_string(source.read_text())
        # Upstream dd3839ec011b value; Magneton DTBs declare google,steelix-sku39321x.
        self.assertEqual(parsed['boards/arm64/mt8186/corsola/steelix']['dt-compatible'], 'google,steelix')
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            script = hook.replace('/target', str(root / 'target')).replace('/usr/share/tillyos/', str(source.parent) + '/')
            result = subprocess.run(['sh', '-c', script], capture_output=True, text=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            installed = root / 'target/etc/depthcharge-tools/config.d/tillyos-steelix'
            self.assertEqual(installed.read_bytes(), source.read_bytes())


if __name__ == '__main__':
    unittest.main()
