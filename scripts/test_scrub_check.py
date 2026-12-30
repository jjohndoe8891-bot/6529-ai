"""The history check distinguishes an empty remote from a failed lookup."""

import pathlib
import shutil
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import scrub_check


@unittest.skipUnless(shutil.which("git"), "needs git")
class HistoryTest(unittest.TestCase):
    def test_unreachable_remote(self):
        git = scrub_check.git

        def empty_history(*args, **kwargs):
            # An empty repository has no HEAD. Keep the remote lookup real.
            return "" if args == ("rev-list", "HEAD") else git(*args, **kwargs)

        with tempfile.TemporaryDirectory() as tmp, patch.object(scrub_check, "ROOT", pathlib.Path(tmp)):
            subprocess.run(["git", "init", "-q"], cwd=tmp, check=True)
            with patch.object(scrub_check, "git", empty_history):
                self.assertEqual(scrub_check.main(["--history", "--remote", "."]), 0)
                with self.assertRaises(SystemExit) as error:
                    scrub_check.main(["--history", "--remote", "./missing"])
                self.assertEqual(error.exception.code, 2)
