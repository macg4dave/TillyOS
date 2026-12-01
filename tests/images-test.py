import importlib.util
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
import io
import tarfile

spec = importlib.util.spec_from_file_location('images', Path(__file__).resolve().parents[1] / 'tools/images.py')
images = importlib.util.module_from_spec(spec)
spec.loader.exec_module(images)


class ImagesTest(unittest.TestCase):
    def test_failed_export_preserves_successful_images(self):
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary)
            previous = output / 'local-previous'
            previous.mkdir()
            (previous / 'good.img').write_bytes(b'previous successful image')
            data = io.BytesIO()
            with tarfile.open(fileobj=data, mode='w') as archive:
                for name, content in [('candidate.img', b'corrupt'),
                                      ('SHA256SUMS', ('0' * 64 + '  ./candidate.img\n').encode())]:
                    member = tarfile.TarInfo(name)
                    member.size = len(content)
                    archive.addfile(member, io.BytesIO(content))
            def export(*args, **kwargs):
                kwargs['stdout'].write(data.getvalue())
            with patch.object(images, 'OUTPUT', output), patch.object(images, 'run', export):
                with self.assertRaisesRegex(ValueError, 'SHA256 mismatch'):
                    images.export_completed('failure')
            self.assertEqual((previous / 'good.img').read_bytes(), b'previous successful image')
            self.assertFalse((output / 'local-failure').exists())
            self.assertTrue((output / 'local-failure.pending').is_dir())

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

    def test_incomplete_export_is_not_published(self):
        with tempfile.TemporaryDirectory() as temporary:
            output = Path(temporary)
            image = output / 'source.img'
            image.write_bytes(b'valid bytes')
            sums = images.digest(image) + '  ./candidate.img\n'
            data = io.BytesIO()
            with tarfile.open(fileobj=data, mode='w') as archive:
                for name, content in [('candidate.img', image.read_bytes()),
                                      ('SHA256SUMS', sums.encode())]:
                    member = tarfile.TarInfo(name)
                    member.size = len(content)
                    archive.addfile(member, io.BytesIO(content))
            def export(*args, **kwargs):
                kwargs['stdout'].write(data.getvalue())
            with patch.object(images, 'OUTPUT', output), patch.object(images, 'run', export):
                with self.assertRaisesRegex(ValueError, 'both raw and compressed'):
                    images.export_completed('incomplete')
            self.assertFalse((output / 'local-incomplete').exists())


if __name__ == '__main__':
    unittest.main()
