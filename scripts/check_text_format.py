"""Check tracked text formatting without modifying files."""

from __future__ import annotations

import argparse
from pathlib import Path
import re


def check_trailing_whitespace(content: bytes) -> bool:
    """Reject trailing whitespace on any line."""
    return all(line == line.rstrip() for line in content.splitlines())


def check_end_of_file(content: bytes) -> bool:
    """Allow an empty file or one terminal line ending, including CRLF."""
    length = len(content)
    if length == 0:
        return True
    last = content[-1]
    if last == 10:  # \n
        if length >= 2 and content[-2] == 13:  # \r\n
            return length >= 3 and content[-3] not in (10, 13)
        return length >= 2 and content[-2] != 10
    if last == 13:  # \r
        return length >= 2 and content[-2] not in (10, 13)
    return False


def main() -> int:
    """Report paths failing the requested text check."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("check", choices=("trailing-whitespace", "end-of-file", "lf", "all"))
    parser.add_argument("--exclude-trailing-whitespace", default=None)
    parser.add_argument("--exclude-end-of-file", default=None)
    parser.add_argument("--exclude-lf", default=None)
    parser.add_argument("paths", nargs="+", type=Path)
    args = parser.parse_args()

    exclude_trailing = (
        re.compile(args.exclude_trailing_whitespace) if args.exclude_trailing_whitespace is not None else None
    )
    exclude_eof = re.compile(args.exclude_end_of_file) if args.exclude_end_of_file is not None else None
    exclude_lf = re.compile(args.exclude_lf) if args.exclude_lf is not None else None

    status = 0
    for path in args.paths:
        content = path.read_bytes()
        rel = path.as_posix()
        if args.check == "all":
            if (exclude_trailing is None or exclude_trailing.search(rel) is None) and not check_trailing_whitespace(
                content
            ):
                print(f"{path}: failed trailing-whitespace check; run mise run all-fmt")
                status = 1
            if (exclude_eof is None or exclude_eof.search(rel) is None) and not check_end_of_file(content):
                print(f"{path}: failed end-of-file check; run mise run all-fmt")
                status = 1
            if (exclude_lf is None or exclude_lf.search(rel) is None) and b"\r" in content:
                print(f"{path}: failed lf check; run mise run all-fmt")
                status = 1
        elif args.check == "trailing-whitespace":
            if (exclude_trailing is None or exclude_trailing.search(rel) is None) and not check_trailing_whitespace(
                content
            ):
                print(f"{path}: failed trailing-whitespace check; run mise run all-fmt")
                status = 1
        elif args.check == "end-of-file":
            if (exclude_eof is None or exclude_eof.search(rel) is None) and not check_end_of_file(content):
                print(f"{path}: failed end-of-file check; run mise run all-fmt")
                status = 1
        elif (exclude_lf is None or exclude_lf.search(rel) is None) and b"\r" in content:
            print(f"{path}: failed lf check; run mise run all-fmt")
            status = 1
    return status


if __name__ == "__main__":
    raise SystemExit(main())
