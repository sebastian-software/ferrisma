#!/usr/bin/env python3
"""Unit tests for fetch_t83.py retry and fail-closed verification."""

import hashlib
import http.client
import io
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock
import urllib.error

TOOLS_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(TOOLS_DIR))
import fetch_t83  # noqa: E402


class FakeResponse(io.BytesIO):
    def __init__(self, payload: bytes, status: int = 200, content_type: str = "application/zip"):
        super().__init__(payload)
        self.status = status
        self.headers = {"Content-Type": content_type}

    def __enter__(self):
        return self

    def __exit__(self, exc_type, exc, tb):
        self.close()
        return False


class FetchT83DownloadTests(unittest.TestCase):
    def test_retries_transient_short_waf_body_and_network_error_then_succeeds(self):
        valid_payload = b"PK\x03\x04valid-t83-zip-payload"
        valid_hash = hashlib.sha256(valid_payload).hexdigest()
        seen_requests = []
        responses = [
            FakeResponse(b"<html><body>Request Rejected</body></html>" + b" " * 204, 200, "text/html"),
            urllib.error.URLError("temporary reset"),
            http.client.IncompleteRead(b"partial"),
            FakeResponse(valid_payload, 200, "application/x-zip-compressed"),
        ]

        def fake_urlopen(req, timeout=120):
            seen_requests.append(req)
            item = responses.pop(0)
            if isinstance(item, Exception):
                raise item
            return item

        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "T83_data_files.zip"
            with (
                mock.patch.object(fetch_t83, "ZIP_SIZE", len(valid_payload)),
                mock.patch.object(fetch_t83, "ZIP_SHA256", valid_hash),
                mock.patch.object(fetch_t83.urllib.request, "urlopen", side_effect=fake_urlopen),
                mock.patch.object(fetch_t83.time, "sleep") as sleep_mock,
            ):
                fetch_t83.download(dest, attempts=5, backoff_seconds=(1, 2, 3), jitter=False)

            self.assertEqual(dest.read_bytes(), valid_payload)
            self.assertEqual(len(seen_requests), 4)
            self.assertEqual(sleep_mock.call_count, 3)
            self.assertEqual(
                [req.get_header("User-agent") for req in seen_requests],
                [fetch_t83.USER_AGENT] * 4,
            )
            # No leftover temp files in destination directory.
            self.assertEqual(sorted(p.name for p in Path(tmp).iterdir()), ["T83_data_files.zip"])

    def test_fails_closed_after_exhausting_attempts_and_cleans_up(self):
        def fake_urlopen(req, timeout=120):
            return FakeResponse(b"Request Rejected" * 15, 200, "text/html")

        with tempfile.TemporaryDirectory() as tmp:
            dest = Path(tmp) / "T83_data_files.zip"
            with (
                mock.patch.object(fetch_t83.urllib.request, "urlopen", side_effect=fake_urlopen),
                mock.patch.object(fetch_t83.time, "sleep") as sleep_mock,
            ):
                with self.assertRaises(SystemExit) as ctx:
                    fetch_t83.download(dest, attempts=3, backoff_seconds=(1, 2), jitter=False)

            self.assertIn("240 bytes", str(ctx.exception))
            self.assertIn("Request Rejected", str(ctx.exception))
            self.assertEqual(sleep_mock.call_count, 2)
            self.assertFalse(dest.exists())
            self.assertEqual(list(Path(tmp).iterdir()), [])


if __name__ == "__main__":
    unittest.main()
