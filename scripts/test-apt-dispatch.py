#!/usr/bin/env python3
"""Replay the APT notification offline in CI and just check."""

from pathlib import Path
import re
import subprocess
import tempfile
import textwrap
import unittest

ROOT = Path(__file__).resolve().parents[1]
workflow = (ROOT / ".github/workflows/release.yml").read_text()
job = re.split(r"^  \S", workflow.split("\n  notify-apt:\n", 1)[1], maxsplit=1, flags=re.M)[0]


class AptDispatch(unittest.TestCase):
    def test_follows_successful_publication(self):
        self.assertIn("    needs: publish\n", job)
        self.assertIn("    if: always() && needs.publish.result == 'success'\n", job)
        self.assertIn("    permissions: {}\n", job)
        self.assertIn("          GH_TOKEN: ${{ secrets.APT_DISPATCH_TOKEN }}\n", job)
        self.assertNotIn("continue-on-error", job)

    def dispatch(self, token="test-only", status=0):
        script = textwrap.dedent(job.split("        run: |\n", 1)[1])
        with tempfile.TemporaryDirectory() as directory:
            gh = Path(directory) / "gh"
            gh.write_text("""#!/bin/sh
printf '%s\\n' "$@" >> args
test "$GH_TOKEN" = test-only || exit 2
exit "$STATUS"
""")
            gh.chmod(0o755)
            result = subprocess.run(
                ["/bin/bash", "-c", script], cwd=directory, capture_output=True,
                text=True, timeout=5,
                env={"PATH": directory, "GH_TOKEN": token, "STATUS": str(status)},
            )
            if token:
                self.assertNotIn(token, result.stdout + result.stderr)
            args = Path(directory) / "args"
            if token:
                self.assertEqual(args.read_text().splitlines(), [
                    "api", "--method", "POST", "repos/scbrown/apt/dispatches",
                    "-f", "event_type=release-published", "--silent",
                ])
            else:
                self.assertFalse(args.exists())
            return result

    def test_dispatch_once(self):
        result = self.dispatch()
        self.assertEqual(result.returncode, 0)
        self.assertNotIn("::warning", result.stdout)

    def test_missing_secret_warns_and_skips_dispatch(self):
        result = self.dispatch(token="")
        self.assertEqual(result.returncode, 0)
        self.assertIn("::warning ", result.stdout)
        self.assertIn("APT_DISPATCH_TOKEN is not set", result.stdout)
        self.assertIn("scheduled run", result.stdout)

    def test_dispatch_failure_propagates(self):
        self.assertEqual(self.dispatch(status=1).returncode, 1)


if __name__ == "__main__":
    unittest.main()
