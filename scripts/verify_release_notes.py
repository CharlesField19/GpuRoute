"""Reject emoji in release copy without adding a release-only dependency."""
from pathlib import Path
import re
import sys


EMOJI = re.compile("[\U0001F000-\U0001FAFF\u2300-\u23FF\u2600-\u27BF\uFE0F\u200D\u20E3]")


def main() -> int:
    path = Path(sys.argv[1])
    text = path.read_text(encoding="utf-8")
    if not text.strip() or EMOJI.search(text):
        print(f"Release notes are empty or contain emoji: {path}", file=sys.stderr)
        return 1
    print(f"Release notes verified: {path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
