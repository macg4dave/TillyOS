import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import io
import gzip
import hashlib
import json

spec = importlib.util.spec_from_file_location('images', Path(__file__).resolve().parents[1] / 'tools/images.py')
images = importlib.util.module_from_spec(spec)
spec.loader.exec_module(images)


class ImagesTest(unittest.TestCase):
    def test_corruption_rejected_and_preserved(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary)
            image = path / 'candidate.img'
            image.write_bytes(b'correct')
            (path / 'SHA256SUMS').write_text(images.digest(image) + '  ./candidate.img\n')
            images.validate(path)
            image.write_bytes(b'corrupt')
            with self.assertRaises(ValueError):
                images.validate(path)
            self.assertEqual(image.read_bytes(), b'corrupt')

    def test_checksum_path_escape_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary)
            (path / 'SHA256SUMS').write_text('0' * 64 + '  ../private.img\n')
            with self.assertRaises(ValueError):
                images.checksums(path)

    def test_empty_image_directory_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary)
            (path / 'SHA256SUMS').write_text('0' * 64 + '  ./missing.img\n')
            with self.assertRaises(ValueError):
                images.validate(path)

class DebianInstallerTest(unittest.TestCase):
    def prepare(self, root):
        raw = b'fixture installer image'
        compressed = gzip.compress(raw)
        checksum_list = b'upstream checksum fixture'
        lock = dict(version='fixture', base_url='https://example.invalid/', image='netboot/image.gz',
                    checksums_sha256=hashlib.sha256(checksum_list).hexdigest(),
                    compressed_sha256=hashlib.sha256(compressed).hexdigest(),
                    raw_sha256=hashlib.sha256(raw).hexdigest(), raw_size=len(raw))
        directory = root / 'systems/chromebook_corsola'
        directory.mkdir(parents=True)
        (directory / 'installer.lock.json').write_text(json.dumps(lock))
        def download(url, **kwargs):
            data = checksum_list if url.endswith('SHA256SUMS') else compressed
            response = io.BytesIO(data)
            response.geturl = lambda: url
            return response
        return lock, download, raw

    def test_verified_image_and_reuse_without_network(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            _, download, raw = self.prepare(root)
            with patch.object(images, 'ROOT', root), patch.object(images, 'OUTPUT', root / 'images'):
                with patch.object(images.urllib.request, 'urlopen', download):
                    result = images.installer()
                self.assertEqual((result / 'debian-installer.img').read_bytes(), raw)
                images.validate(result)
                with patch.object(images.urllib.request, 'urlopen', side_effect=AssertionError('network')):
                    self.assertEqual(images.installer(), result)
                (result / 'debian-installer.img').write_bytes(b'corrupt')
                with self.assertRaisesRegex(ValueError, 'Existing Debian Installer'):
                    images.installer()
                self.assertEqual((result / 'debian-installer.img').read_bytes(), b'corrupt')

    def test_corrupt_download_and_wrong_raw_pin_not_published(self):
        for field in ['checksums_sha256', 'compressed_sha256', 'raw_sha256', 'raw_size']:
            with self.subTest(field=field), tempfile.TemporaryDirectory() as temporary:
                root = Path(temporary)
                lock, download, _ = self.prepare(root)
                lock[field] = 1 if field == 'raw_size' else '0' * 64
                (root / 'systems/chromebook_corsola/installer.lock.json').write_text(json.dumps(lock))
                with patch.object(images, 'ROOT', root), patch.object(images, 'OUTPUT', root / 'images'):
                    with patch.object(images.urllib.request, 'urlopen', download):
                        with self.assertRaises(ValueError):
                            images.installer()
                self.assertFalse((root / 'images/debian-installer-fixture').exists())

    def test_network_failure_does_not_publish(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            self.prepare(root)
            with patch.object(images, 'ROOT', root), patch.object(images, 'OUTPUT', root / 'images'):
                with patch.object(images.urllib.request, 'urlopen', side_effect=OSError('offline')):
                    with self.assertRaisesRegex(OSError, 'offline'):
                        images.installer()
            self.assertFalse((root / 'images/debian-installer-fixture').exists())

    def test_insecure_redirect_rejected(self):
        with tempfile.TemporaryDirectory() as temporary:
            root = Path(temporary)
            self.prepare(root)
            response = io.BytesIO(b'')
            response.geturl = lambda: 'http://example.invalid/'
            with patch.object(images, 'ROOT', root), patch.object(images, 'OUTPUT', root / 'images'):
                with patch.object(images.urllib.request, 'urlopen', return_value=response):
                    with self.assertRaisesRegex(ValueError, 'HTTPS'):
                        images.installer()


if __name__ == '__main__':
    unittest.main()
