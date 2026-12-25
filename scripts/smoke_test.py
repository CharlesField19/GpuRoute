"""Bounded startup/scan/close check for source or a packaged Windows EXE."""
import os
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory


def main() -> int:
    root = Path(__file__).resolve().parents[1]
    target = Path(sys.argv[1]).resolve() if len(sys.argv) > 1 else root / "main.py"
    command = ([sys.executable, str(target)] if target.suffix == ".py" else [str(target)])
    with TemporaryDirectory(prefix="gpuroute-smoke-runner-") as directory:
        env = dict(os.environ, QT_QPA_PLATFORM="offscreen", GPUROUTE_CONFIG_DIR=directory)
        try:
            result = subprocess.run(command + ["--demo", "--smoke-test"], cwd=root, env=env,
                                    capture_output=True, text=True, errors="replace", timeout=45)
        except subprocess.TimeoutExpired:
            print(f"Smoke test timed out: {target.name}", file=sys.stderr)
            return 1
        if result.returncode:
            print(result.stdout, result.stderr, file=sys.stderr)
            print(f"Smoke test failed: {target.name} ({result.returncode})", file=sys.stderr)
            return 1
    print(f"Smoke test passed: {target.name}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
