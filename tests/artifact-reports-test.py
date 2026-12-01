#!/usr/bin/env python3
import importlib.util
import contextlib
import io
from pathlib import Path
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch
import zipfile

spec = importlib.util.spec_from_file_location("artifact_reports", Path(__file__).resolve().parents[1] / "tools/artifact-reports.py")
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


class ReportsTest(unittest.TestCase):
    def test_reports_skip_image_and_traversal(self):
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w") as archive:
            archive.writestr("candidate.img.zst", b"x" * 1024 * 1024)
            archive.writestr("SHA256SUMS", "checksum")
            archive.writestr("installer-validation.txt", "PASS")
            archive.writestr("../outside.txt", "do not extract")
        blob = data.getvalue()
        reader = module.RangeReader("https://example.invalid", len(blob))
        transferred = []
        def fetch(start, end):
            transferred.append(end - start + 1)
            return blob[start:end + 1]
        reader.fetch = fetch
        with tempfile.TemporaryDirectory() as directory:
            files = module.extract_reports(reader, directory)
            self.assertEqual(files, {"SHA256SUMS", "installer-validation.txt"})
            self.assertLess(sum(transferred), 131072)
            self.assertFalse((Path(directory) / "candidate.img.zst").exists())

    def test_parallel_download_resume(self):
        blob = b'complete ordered artifact bytes'
        reader = module.RangeReader('https://example.invalid', len(blob))
        reader.fetch = lambda start, end: blob[start:end + 1]
        with tempfile.TemporaryDirectory() as directory:
            partial = Path(directory) / 'candidate.zip.partial'
            partial.write_bytes(blob[:5])
            module.download_archive(reader, directory, workers=3, chunk_size=4)
            self.assertEqual(partial.read_bytes(), blob)

    def test_download_failure_preserves_completed_bytes(self):
        reader = module.RangeReader('https://example.invalid', 12)
        def fetch(start, end):
            if start >= 4:
                raise ValueError('transport failed')
            return b'abcd'
        reader.fetch = fetch
        with tempfile.TemporaryDirectory() as directory:
            with self.assertRaises(ValueError):
                module.download_archive(reader, directory, workers=2, chunk_size=4)
            self.assertEqual((Path(directory) / 'candidate.zip.partial').read_bytes(), b'abcd')

    def test_missing_reports_fail(self):
        data = io.BytesIO()
        with zipfile.ZipFile(data, "w") as archive:
            archive.writestr("SHA256SUMS", "checksum")
        data.seek(0)
        with tempfile.TemporaryDirectory() as directory, self.assertRaises(ValueError):
            module.extract_reports(data, directory)

    def test_seek_and_large_read_rejected(self):
        reader = module.RangeReader("https://example.invalid", 20 * 1024 * 1024)
        with self.assertRaises(ValueError):
            reader.seek(-1)
        with self.assertRaises(ValueError):
            reader.read()

    def test_ignored_http_range_rejected(self):
        reader = module.RangeReader("https://example.invalid", 5)
        response = SimpleNamespace(status=200, headers={})
        with patch.object(module.urllib.request, "urlopen", return_value=contextlib.nullcontext(response)):
            with self.assertRaisesRegex(ValueError, "did not honor"):
                reader.fetch(0, 4)

    def test_truncated_http_range_rejected(self):
        reader = module.RangeReader("https://example.invalid", 5)
        response = SimpleNamespace(status=206, headers={"Content-Range": "bytes 0-4/5"}, read=lambda size: b"123")
        with patch.object(module.urllib.request, "urlopen", return_value=contextlib.nullcontext(response)):
            with self.assertRaisesRegex(ValueError, "Truncated"):
                reader.fetch(0, 4)


if __name__ == "__main__":
    unittest.main()
