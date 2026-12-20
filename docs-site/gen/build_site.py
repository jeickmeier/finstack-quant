"""Run the local documentation publication gate, then build the static site."""

from __future__ import annotations

import argparse
from datetime import UTC, datetime
import subprocess
import sys
import time

from common import BUILD, SITE, write_json


def main() -> int:
    """Run the notebooks, build the API pages, export the site and check its links."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jobs", type=int, default=None, help="Notebooks to run at once")
    parser.add_argument(
        "--force",
        action="store_true",
        help="Run every notebook, even when its results are current",
    )
    args = parser.parse_args()
    if args.jobs is not None and args.jobs < 1:
        parser.error("--jobs must be at least 1")

    extra: list[str] = []
    if args.jobs is not None:
        extra.extend(["--jobs", str(args.jobs)])
    if args.force:
        extra.append("--force")

    commands = [
        [sys.executable, str(SITE / "gen" / "build_references.py")],
        [sys.executable, str(SITE / "gen" / "build_notebooks.py"), *extra],
        [sys.executable, str(SITE / "gen" / "build_api_docs.py"), "--require-complete"],
        ["npm", "run", "build"],
        [sys.executable, "-c", "from pathlib import Path; Path('out/.nojekyll').write_text('', encoding='utf-8')"],
        [sys.executable, str(SITE / "gen" / "check_links.py")],
    ]
    report = {"started_utc": datetime.now(UTC).isoformat(), "status": "running", "stages": []}
    started = time.monotonic()
    write_json(BUILD / "release.json", report)
    for command in commands:
        stage_started = time.monotonic()
        completed = subprocess.run(command, cwd=SITE, check=False)
        report["stages"].append({
            "command": command[1:] if command[0] == sys.executable else command,
            "seconds": time.monotonic() - stage_started,
            "exit_code": completed.returncode,
        })
        write_json(BUILD / "release.json", report)
        if completed.returncode:
            report.update(
                status="failed", finished_utc=datetime.now(UTC).isoformat(), seconds=time.monotonic() - started
            )
            write_json(BUILD / "release.json", report)
            return completed.returncode
    report.update(status="passed", finished_utc=datetime.now(UTC).isoformat(), seconds=time.monotonic() - started)
    write_json(BUILD / "release.json", report)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
