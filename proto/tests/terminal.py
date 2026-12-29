"""Runs a command in a terminal, waits for the picker, and presses the given keys."""
import os
import pty
import sys

KEYS = {'up': b'\x1b[A', 'down': b'\x1b[B', 'space': b' ', 'enter': b'\r', 'ctrl-c': b'\x03'}

keys = [KEYS[name] for name in sys.argv[1].split(',')]
pid, fd = pty.fork()
if pid == 0:
    os.execvp(sys.argv[2], sys.argv[2:])

seen = b''
redraws = 0
while True:
    try:
        data = os.read(fd, 4096)
    except OSError:
        break
    if not data:
        break
    seen += data
    # Each drawing ends with the last language, so press one key per drawing.
    if seen.count(b'] typescript') > redraws and keys:
        redraws = seen.count(b'] typescript')
        os.write(fd, keys.pop(0))

sys.stdout.buffer.write(seen)
sys.exit(os.waitstatus_to_exitcode(os.waitpid(pid, 0)[1]))
