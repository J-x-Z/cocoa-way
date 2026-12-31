"""Bounded cleanup for a Popen owned by this supervisor, never arbitrary PIDs."""
import os
import signal
import subprocess


def stop_owned(child):
    errors = []
    def send(sig):
        if child.poll() is not None: return
        try: os.killpg(child.pid, sig)
        except ProcessLookupError: pass
        except PermissionError as error:
            # Preserve group-cleanup uncertainty even if the direct child exits.
            errors.append(repr(error))
            try: child.send_signal(sig)
            except (ProcessLookupError, PermissionError) as direct: errors.append(repr(direct))
    send(signal.SIGTERM)
    try: child.wait(timeout=6)
    except subprocess.TimeoutExpired:
        send(signal.SIGKILL)
        try: child.wait(timeout=3)
        except subprocess.TimeoutExpired: errors.append("owned process did not reap within cleanup deadline")
    return errors
