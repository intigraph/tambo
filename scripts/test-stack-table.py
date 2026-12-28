#!/usr/bin/env python3
"""Offline controls for the public stack-table drift check."""

import importlib.util
from contextlib import redirect_stderr, redirect_stdout
import io
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import call, patch, MagicMock
from urllib.error import HTTPError

SCRIPT = Path(__file__).with_name("check-stack-table.py")
CANONICAL = SCRIPT.parents[1] / "docs/stack-table.md"
SPEC = importlib.util.spec_from_file_location("stack_table", SCRIPT)
CHECK = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(CHECK)


class StackTableControls(unittest.TestCase):
    def check_copy(self, data):
        with tempfile.TemporaryDirectory() as directory:
            readme = Path(directory) / "README.md"
            readme.write_bytes(data)
            return subprocess.run(
                [sys.executable, str(SCRIPT), "--canonical", str(CANONICAL), str(readme)],
                capture_output=True, text=True, check=False,
            )

    def test_canonical_copy_passes_but_changed_wording_fails(self):
        data = CANONICAL.read_bytes()
        self.assertEqual(self.check_copy(data).returncode, 0)
        changed = data.replace(b"can read policies from Quipu", b"ignores policies from Quipu")
        self.assertNotEqual(changed, data)
        result = self.check_copy(changed)
        self.assertEqual(result.returncode, 1)
        self.assertIn("differs", result.stderr)

    def test_lead_drift_is_not_normalized_away(self):
        data = CANONICAL.read_bytes()
        changed = data.replace(b"governed, bitemporal", b"unaccountable, timeless")
        self.assertNotEqual(changed, data)
        self.assertEqual(self.check_copy(changed).returncode, 1)

    def test_lead_without_table_or_separator_fails(self):
        for body in (b"An overview.\n", b"An overview.\n\n| tool | value |\n| bad | row |\n"):
            with self.subTest(body=body):
                with self.assertRaisesRegex(ValueError, "complete stack overview"):
                    CHECK.marked_table(CHECK.START + b"\n" + body + CHECK.END + b"\n", "fixture")

    def test_missing_duplicate_or_reversed_markers_fail(self):
        data = CANONICAL.read_bytes()
        for bad in (data.replace(CHECK.START, b""), data + CHECK.START,
                    CHECK.END + b"\n" + CHECK.START + b"\n"):
            with self.subTest(data=bad[:50]):
                self.assertEqual(self.check_copy(bad).returncode, 1)

    def test_whitespace_drift_is_not_normalized_away(self):
        data = CANONICAL.read_bytes().replace(b"| tool |", b"|  tool |")
        self.assertEqual(self.check_copy(data).returncode, 1)

    def test_remote_error_is_not_a_clean_zero(self):
        with patch.object(CHECK, "remote_readme", side_effect=OSError("offline")), \
             patch.object(sys, "argv", [str(SCRIPT), "--remote"]), \
             redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            self.assertEqual(CHECK.main(), 1)

    def test_new_rikuy_and_shantytown_missing_blocks_fail(self):
        canonical = CANONICAL.read_bytes()
        for missing, expected in ((None, 0), ("shantytown", 1), ("rikuy", 1)):
            seen = []

            def read(repo):
                seen.append(repo)
                return b"A README without a stack block.\n" if repo == missing else canonical

            with self.subTest(missing=missing), \
                 patch.object(CHECK, "remote_readme", side_effect=read), \
                 patch.object(sys, "argv", [str(SCRIPT), "--remote"]), \
                 redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
                self.assertEqual(CHECK.main(), expected)
                self.assertEqual(seen.count("shantytown"), 1)
                self.assertEqual(seen.count("rikuy"), 1)
                self.assertEqual(len(seen), 12)

    def audit_remote(self, outcomes, repos=("camayoc",)):
        def fetch(request, timeout):
            outcome = next(responses)
            if isinstance(outcome, int):
                raise HTTPError(request.full_url, outcome, "unavailable", {}, io.BytesIO())
            return io.BytesIO(outcome)

        responses = iter(outcomes)
        out, err = io.StringIO(), io.StringIO()
        with patch.object(CHECK, "REPOS", repos), \
             patch.object(CHECK, "urlopen", side_effect=fetch) as opened, \
             patch("time.sleep") as sleep, \
             patch.object(sys, "argv", [str(SCRIPT), "--remote"]), \
             redirect_stdout(out), redirect_stderr(err):
            status = CHECK.main()
        self.assertEqual(opened.call_count, len(outcomes))
        return status, out.getvalue(), err.getvalue(), opened, sleep

    def test_503_then_match(self):
        status, out, err, _, sleep = self.audit_remote([503, CANONICAL.read_bytes()])
        self.assertEqual(status, 0)
        self.assertIn("PASS: camayoc", out)
        self.assertEqual(err, "")
        sleep.assert_called_once_with(1)

    def test_exhausted_503_across_stack(self):
        repos = CHECK.REPOS
        status, out, err, opened, sleep = self.audit_remote([503] * 3 * len(repos), repos)
        self.assertEqual(status, 1)
        self.assertIn(f"failed={len(repos)}", out)
        self.assertEqual(sleep.call_args_list, [call(1), call(2)] * len(repos))
        for repo in repos:
            self.assertIn(f"FAIL: {repo}: HTTP Error 503", err)
        timeouts = sum(c.kwargs["timeout"] for c in opened.call_args_list)
        self.assertLessEqual(timeouts + sum(c.args[0] for c in sleep.call_args_list), 240)

    def test_permanent_http_error_fails_immediately(self):
        status, _, err, _, sleep = self.audit_remote([404])
        self.assertEqual(status, 1)
        self.assertIn("FAIL: camayoc: HTTP Error 404", err)
        sleep.assert_not_called()

    def test_503_then_link_drift(self):
        changed = CANONICAL.read_bytes().replace(b"intigraph/camayoc", b"alias/camayoc")
        status, _, err, _, sleep = self.audit_remote([503, changed])
        self.assertEqual(status, 1)
        self.assertIn("camayoc: stack table differs", err)
        sleep.assert_called_once_with(1)

    def test_remote_response_has_a_size_limit(self):
        response = MagicMock()
        response.__enter__.return_value.read.return_value = b"x" * (CHECK.MAX_BYTES + 1)
        with patch.object(CHECK, "urlopen", return_value=response):
            with self.assertRaisesRegex(ValueError, "size limit"):
                CHECK.remote_readme("tambo")


if __name__ == "__main__":
    unittest.main()
