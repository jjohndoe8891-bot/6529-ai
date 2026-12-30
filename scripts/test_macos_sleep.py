"""The last step of deploy/release/test-macos-sleep.sh, with a stand-in service.

The script needs a Mac at an unlocked screen. This runs its `finish` alone,
with `api` and `jq` replaced, so it checks how the script counts, not how a
Mac behaves."""

from pathlib import Path
import platform
import re
import subprocess
import tempfile
import unittest

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "deploy/release/test-macos-sleep.sh"

# The sessions are lines of $SESSIONS. $STOP says what a stop does.
STAND_IN = r"""
set -uo pipefail
pass=12
fail=0
made='{"id":"a"}'
api() {
  [ "$STOP" != gone ] || { echo "curl: (7) Failed to connect" >&2; return 7; }
  case "$1 $2" in
    "GET /ai/v1/vm/sessions") cat "$SESSIONS" ;;
    "POST /ai/v1/vm/sessions/"*/stop)
      id=${2#/ai/v1/vm/sessions/}
      id=${id%/stop}
      if [ "$STOP" = works ]; then
        grep -vx "$id" "$SESSIONS" > "$SESSIONS.new"
        mv "$SESSIONS.new" "$SESSIONS"
      else
        echo '{"error":{"code":"host_error"}}'
      fi ;;
  esac
}
jq() { [ "$*" = "-r .data[].id" ] || { echo "jq $*: not in the stand-in" >&2; return 3; }; cat; }
"""


@unittest.skipIf(platform.system() == "Windows", "The script is for bash on a Mac.")
class MacosSleep(unittest.TestCase):
    def finish(self, stop):
        text = SCRIPT.read_text(encoding="utf-8")
        functions = re.findall(r"^(?:ok|bad)\(\) \{.*\}$", text, re.M)
        functions += re.findall(r"^finish\(\) \{\n.*?^\}$", text, re.M | re.S)
        self.assertEqual(len(functions), 3)
        with tempfile.TemporaryDirectory() as tmp:
            sessions = Path(tmp) / "sessions"
            sessions.write_text("a\nb\n", encoding="utf-8")
            run = subprocess.run(["bash", "-c", "\n".join([STAND_IN, *functions, "finish"])],
                                 env={"PATH": "/usr/bin:/bin", "SESSIONS": str(sessions), "STOP": stop},
                                 capture_output=True, text=True)
            return run.returncode, run.stdout, sessions.read_text(encoding="utf-8").split()

    def test_sessions_that_end_pass(self):
        code, out, left = self.finish("works")
        self.assertEqual((code, left), (0, []), out)

    def test_a_session_that_does_not_end_fails(self):
        code, out, left = self.finish("fails")
        self.assertEqual(left, ["a", "b"])
        self.assertEqual(code, 1, out)

    def test_a_service_that_is_gone_at_the_end_fails(self):
        code, out, _ = self.finish("gone")
        self.assertEqual(code, 1, out)


if __name__ == "__main__":
    unittest.main()
