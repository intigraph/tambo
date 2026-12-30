#!/usr/bin/env python3
# arming: ci Documentation workflow, after its pinned lychee install
"""Real-lychee controls for the production self-repository remap wrapper."""
import json
import os
from pathlib import Path
import shutil
import socket
import subprocess
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

REPO = Path(__file__).resolve().parent.parent
# Compatibility controls intentionally exercise former repository/site aliases.
OWN = "https://github.com/scbrown/caboodle/blob/main/"
LEGACY = "https://github.com/scbrown/tambo/blob/main/"
CANONICAL = "https://github.com/intigraph/tambo/blob/main/"
TARGETS = [
    "skills/tambo/SKILL.md",
    "docs/design/txtai-gap-analysis.md",
    "docs/design/vision.md",
    "docs/stack/README-STANDARD.md",
    "docs/stack/README-TEMPLATE.md",
]


class DocumentationLinks(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="caboodle-doc-links-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name) / "space $cash #hash"
        (self.root / "scripts").mkdir(parents=True)
        shutil.copyfile(REPO / "scripts/check-doc-links.sh", self.root / "scripts/check-doc-links.sh")
        shutil.copyfile(REPO / ".lychee.toml", self.root / ".lychee.toml")
        self.env = dict(os.environ, HOME=str(self.root))
        for name in ("GITHUB_TOKEN", "GH_TOKEN"):
            self.env.pop(name, None)
        self.input = self.root / "input.md"

    def check(self, links, offline=True):
        self.input.write_text("\n".join(f"[target]({url})" for url in links) + "\n")
        argv = [
            "sh", str(self.root / "scripts/check-doc-links.sh"),
            "--no-progress", "--format", "json", "--max-retries", "0", "--timeout", "2",
        ]
        if offline:
            argv.append("--offline")
        site = self.root / "site"
        site.mkdir(exist_ok=True)
        argv += ["--root-dir", str(site), str(self.input)]
        result = subprocess.run(argv, env=self.env, capture_output=True, text=True, timeout=20)
        self.assertTrue(result.stdout.startswith("{"), result.stdout + result.stderr)
        return result.returncode, json.loads(result.stdout)

    def test_actual_five_targets_checked_not_excluded_and_deleted_target_fails(self):
        for target in TARGETS:
            dest = self.root / target
            dest.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(REPO / target, dest)
        links = [prefix + target for prefix in (OWN, LEGACY, CANONICAL) for target in TARGETS]
        rc, result = self.check(links)
        self.assertEqual(rc, 0, result)
        self.assertEqual((result["successful"], result["remaps"], result["excludes"]), (15, 15, 0))
        (self.root / TARGETS[0]).unlink()
        rc, result = self.check(links)
        self.assertNotEqual(rc, 0)
        self.assertEqual((result["successful"], result["errors"], result["excludes"]), (12, 3, 0))
        self.assertIn("SKILL.md", json.dumps(result["error_map"]))

    def test_existing_anchor_passes_missing_anchor_fails(self):
        (self.root / "target.md").write_text("# Target\n\n## Present\n")
        rc, result = self.check([OWN + "target.md#present"])
        self.assertEqual(rc, 0, result)
        self.assertEqual((result["successful"], result["excludes"]), (1, 0))
        rc, result = self.check([OWN + "target.md#missing"])
        self.assertNotEqual(rc, 0)
        self.assertEqual(result["errors"], 1)

    def test_own_pages_anchor_uses_fresh_build(self):
        site = self.root / "site" / "tambo"
        site.mkdir(parents=True)
        page = site / "introduction.html"
        page.write_text('<h2 id="why-use-it">Why use it</h2>')
        link = "https://scbrown.github.io/caboodle/introduction.html#why-use-it"
        canonical = "https://scbrown.github.io/tambo/introduction.html#why-use-it"
        rc, result = self.check([link, canonical, "https://intigraph.github.io/tambo/introduction.html#why-use-it"])
        self.assertEqual(rc, 0, result)
        self.assertEqual((result["successful"], result["remaps"], result["excludes"]), (3, 3, 0))
        page.write_text('<h2 id="new-heading">New heading</h2>')
        rc, result = self.check([link, canonical, "https://intigraph.github.io/tambo/introduction.html#why-use-it"])
        self.assertNotEqual(rc, 0, result)
        self.assertEqual((result["errors"], result["excludes"]), (3, 0))

    def test_other_pages_books_are_not_remapped(self):
        rc, result = self.check([
            "https://other.github.io/caboodle/missing.html",
            "https://scbrown.github.io/other/missing.html",
            "https://scbrown.github.io/caboodle-other/missing.html",
            "https://scbrown.github.io/tambo-other/missing.html",
        ])
        self.assertEqual(rc, 0, result)
        self.assertEqual((result["remaps"], result["excludes"]), (0, 4))

    def test_other_owner_repo_and_branch_are_not_remapped(self):
        # Offline is a scope probe, not evidence that remote links pass.
        # An overbroad remap would turn these missing paths into file errors.
        links = [
            "https://github.com/other/caboodle/blob/main/missing.md",
            "https://github.com/scbrown/other/blob/main/missing.md",
            "https://github.com/scbrown/caboodle/blob/v1.0.0/missing.md",
            "https://github.com/scbrown/caboodle/tree/main/missing.md",
            "https://github.com/other/tambo/blob/main/missing.md",
            "https://github.com/scbrown/tambo/blob/v1.0.0/missing.md",
            "https://github.com/intigraph/other/blob/main/missing.md",
            "https://github.com/intigraph/tambo/blob/v1.0.0/missing.md",
            "https://github.com/intigraph/tambo/tree/main/missing.md",
        ]
        rc, result = self.check(links)
        self.assertEqual(rc, 0, result)
        self.assertEqual((result["remaps"], result["excludes"], result["successful"]), (0, 9, 0))

    def test_normal_mode_still_checks_unrelated_remote_failure(self):
        # A real disposable HTTP server supplies a positive 200 control and a
        # negative 404. NORMAL mode must contact it; no offline switch may
        # swallow the error. IPv6 is outside the illustrative URL exclusions.
        hits = []

        class Handler(BaseHTTPRequestHandler):
            def do_GET(self):
                hits.append(self.path)
                self.send_response(200 if self.path == "/present" else 404)
                self.end_headers()
                self.wfile.write(b"fixture")

            def log_message(self, *args):
                pass

        class Server(ThreadingHTTPServer):
            address_family = socket.AF_INET6

        server = Server(("::1", 0), Handler)
        thread = threading.Thread(target=server.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        base = f"http://[::1]:{server.server_port}"
        rc, result = self.check([base + "/present"], offline=False)
        self.assertEqual(rc, 0, result)
        self.assertEqual((result["successful"], result["excludes"]), (1, 0))
        rc, result = self.check([base + "/missing"], offline=False)
        self.assertNotEqual(rc, 0)
        self.assertEqual((result["errors"], result["excludes"], result["remaps"]), (1, 0, 0))
        self.assertIn("/missing", hits)
        self.assertIn("404", json.dumps(result["error_map"]))


class ServerErrorRetries(unittest.TestCase):
    """check-docs.sh with stubbed tools: only server errors are checked again."""

    BUSY = "[503] https://example.org/page | Rejected status code"
    GONE = "[404] https://example.org/page | Rejected status code"

    def run_check(self, *outcomes):
        temp = tempfile.TemporaryDirectory(prefix="docs-retry-")
        self.addCleanup(temp.cleanup)
        root = Path(temp.name)
        (root / "scripts").mkdir()
        (root / "bin").mkdir()
        shutil.copyfile(REPO / "scripts/check-docs.sh", root / "scripts/check-docs.sh")
        for number, line in enumerate(outcomes, 1):
            (root / f"outcome-{number}").write_text(line)
        stubs = {
            "bin/mdbook": "exit 0",
            "bin/sleep": f'echo "$1" >> "{root}/sleeps"',
            "scripts/check-doc-links.sh": (
                f'echo x >> "{root}/calls"\n'
                f'line=$(cat "{root}/outcome-$(grep -c x "{root}/calls")")\n'
                '[ -z "$line" ] || { echo "$line"; exit 2; }'
            ),
        }
        for name, body in stubs.items():
            (root / name).write_text(f"#!/bin/sh\n{body}\n")
            (root / name).chmod(0o755)
        env = dict(os.environ, PATH=f"{root / 'bin'}:{os.environ['PATH']}")
        result = subprocess.run(["sh", str(root / "scripts/check-docs.sh")], env=env,
                                capture_output=True, text=True, timeout=20)
        sleeps = root / "sleeps"
        waited = sleeps.read_text().split() if sleeps.exists() else []
        calls = len((root / "calls").read_text().split())
        return result, calls, waited

    def test_recovered_server_passes(self):
        result, calls, waited = self.run_check(self.BUSY, "")
        self.assertEqual((result.returncode, calls, waited), (0, 2, ["10"]))
        self.assertIn(self.BUSY, result.stdout)

    def test_persistent_server_error_fails(self):
        result, calls, waited = self.run_check(self.BUSY, self.BUSY, self.BUSY)
        self.assertEqual((result.returncode, calls, waited), (2, 3, ["10", "20"]))

    def test_broken_link_fails_without_another_check(self):
        result, calls, waited = self.run_check(self.GONE)
        self.assertEqual((result.returncode, calls, waited), (2, 1, []))

    def test_clean_links_are_checked_once(self):
        result, calls, waited = self.run_check("")
        self.assertEqual((result.returncode, calls, waited), (0, 1, []))


if __name__ == "__main__":
    unittest.main(verbosity=2)
