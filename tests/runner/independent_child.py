"""Start a detached console child, preserving inherited output pipes in captured mode."""
import pathlib
import subprocess
import sys
import time

child = subprocess.Popen(
    [sys.executable, "-c", "import time; time.sleep(60)"],
    creationflags=subprocess.DETACHED_PROCESS,
)
pathlib.Path("child.pid").write_text(str(child.pid), encoding="ascii")
print("child-ready", flush=True)
if sys.argv[1] == "wait":
    time.sleep(60)
