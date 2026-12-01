import importlib.util
from pathlib import Path
import tempfile
import unittest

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


if __name__ == '__main__':
    unittest.main()
