import signal
import subprocess
import unittest
from unittest.mock import Mock, patch
from ProcessCleanup import stop_owned


class CleanupTests(unittest.TestCase):
    def test_group_denial_is_retained_and_child_reaped(self):
        child = Mock(pid=123)
        child.poll.return_value = None
        with patch("ProcessCleanup.os.killpg", side_effect=PermissionError("owned group denied")):
            errors = stop_owned(child)
        self.assertEqual(len(errors), 1)
        child.send_signal.assert_called_once_with(signal.SIGTERM)
        child.wait.assert_called_once_with(timeout=6)

    def test_denied_unreaped_child_reports_debt(self):
        child = Mock(pid=123)
        child.poll.return_value = None
        child.send_signal.side_effect = PermissionError("direct denied")
        child.wait.side_effect = subprocess.TimeoutExpired("owned fixture", 3)
        with patch("ProcessCleanup.os.killpg", side_effect=PermissionError("owned group denied")):
            errors = stop_owned(child)
        self.assertEqual(len(errors), 5)
        self.assertIn("did not reap", errors[-1])
        self.assertEqual(child.wait.call_count, 2)


if __name__ == "__main__": unittest.main()
