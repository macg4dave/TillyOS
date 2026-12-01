#!/usr/bin/env python3
"""Fetch small candidate reports with HTTP ranges; never download the image.

The caller supplies a temporary HTTPS artifact URL on stdin, not the command
line. ZIP member CRCs and HTTP Content-Range are checked. This does not verify
the full archive digest or claim that an image has been downloaded/verified.
"""
import io
import json
from pathlib import Path
import sys
import urllib.request
import zipfile
from concurrent.futures import ThreadPoolExecutor


class RangeReader(io.RawIOBase):
    def __init__(self, url, size):
        if not url.startswith("https://") or size <= 0:
            raise ValueError("Expected an HTTPS artifact with positive size")
        self.url, self.size, self.position = url, size, 0
        self.block_start, self.block = -1, b""

    def seekable(self):
        return True

    def tell(self):
        return self.position

    def seek(self, offset, whence=io.SEEK_SET):
        position = offset + (self.position if whence == io.SEEK_CUR else self.size if whence == io.SEEK_END else 0)
        if position < 0 or position > self.size:
            raise ValueError("Seek outside artifact")
        self.position = position
        return position

    def fetch(self, start, end):
        request = urllib.request.Request(self.url, headers={"Range": f"bytes={start}-{end}"})
        with urllib.request.urlopen(request, timeout=60) as response:
            if response.status != 206 or response.headers.get("Content-Range") != f"bytes {start}-{end}/{self.size}":
                raise ValueError("Artifact server did not honor byte range")
            data = response.read(end - start + 2)
        if len(data) != end - start + 1:
            raise ValueError("Truncated artifact range")
        return data

    def read(self, size=-1):
        size = self.size - self.position if size < 0 else min(size, self.size - self.position)
        if size > 10 * 1024 * 1024:
            raise ValueError("Refusing a large report read")
        result = bytearray()
        while size:
            start = self.position // 65536 * 65536
            if start != self.block_start:
                self.block = self.fetch(start, min(start + 65535, self.size - 1))
                self.block_start = start
            offset = self.position - start
            chunk = self.block[offset:offset + size]
            result.extend(chunk)
            self.position += len(chunk)
            size -= len(chunk)
        return bytes(result)


REPORTS = {"SHA256SUMS", "build-report.txt", "packages.tsv", "host-packages.tsv",
           "image.sha256", "installer-validation.txt", "kernel-verification.txt",
           "installer-kernel-verification.txt", "boot-tool-packages.sha256",
           "fit-description.txt"}


def extract_reports(reader, destination):
    destination = Path(destination)
    destination.mkdir(parents=True, exist_ok=True)
    seen = set()
    with zipfile.ZipFile(reader) as archive:
        for member in archive.infolist():
            if member.filename not in REPORTS:
                continue
            if member.filename in seen or member.file_size > 10 * 1024 * 1024:
                raise ValueError("Duplicate or oversized report")
            data = archive.read(member)  # zipfile validates the member CRC.
            (destination / member.filename).write_bytes(data)
            seen.add(member.filename)
    if "SHA256SUMS" not in seen or "installer-validation.txt" not in seen:
        raise ValueError("Candidate reports are incomplete")
    return seen


def download_archive(reader, destination, workers=8, chunk_size=8 * 1024 * 1024):
    """Append verified, ordered batches; any failure preserves completed batches."""
    path = Path(destination) / 'candidate.zip.partial'
    position = path.stat().st_size if path.exists() else 0
    if position > reader.size:
        raise ValueError('Partial artifact exceeds expected size')
    with ThreadPoolExecutor(max_workers=workers) as pool, path.open('ab') as output:
        while position < reader.size:
            ranges = [(start, min(start + chunk_size - 1, reader.size - 1))
                      for start in range(position, min(position + workers * chunk_size, reader.size), chunk_size)]
            # fetch() checks exact HTTP range and length; map yields in input order.
            for data in pool.map(lambda bounds: reader.fetch(*bounds), ranges):
                output.write(data)
                output.flush()
                position += len(data)
                print(f'Downloaded {position / 1048576:,.0f} / {reader.size / 1048576:,.0f} MiB', flush=True)


if __name__ == "__main__":
    args = json.load(sys.stdin)
    reader = RangeReader(args['url'], args['size'])
    if args.get('download'):
        try:
            download_archive(reader, args['destination'])
        except Exception as error:
            # HTTPError text can contain the signed URL; expose status/type only.
            reason = f'HTTP {error.code}' if isinstance(error, urllib.error.HTTPError) else type(error).__name__
            sys.exit(f'Artifact range download failed ({reason}); completed ranges retained. Rerun to refresh URL and resume.')
    else:
        files = extract_reports(reader, args['destination'])
        print(f"Downloaded {len(files)} reports via HTTPS ranges; full archive/image NOT verified locally.")
