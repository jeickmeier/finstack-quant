"""Find fenced code in Markdown."""

from __future__ import annotations

from collections.abc import Iterator
import re

FENCE_START_RE = re.compile(r"^ {0,3}(`{3,}+|~{3,}+)(.*)$")


def iter_markdown_fences(text: str) -> Iterator[tuple[int, str, bool, str]]:
    """Yield ``(line_number, line, in_fence, fence_info)`` for each line in ``text``.

    ``in_fence`` is True for the opening fence line, every line inside the fence,
    and the closing fence line. ``fence_info`` holds the info string of the active
    fence (stripped) while inside a fence, or ``""`` outside.
    """
    fence: str | None = None
    info = ""
    for line_number, line in enumerate(text.splitlines(keepends=True), start=1):
        stripped = line.rstrip("\r\n")
        match = FENCE_START_RE.match(stripped)
        if fence is None:
            if match:
                fence = match[1]
                info = match[2].strip()
                yield line_number, line, True, info
            else:
                yield line_number, line, False, ""
            continue
        yield line_number, line, True, info
        if match and match[1][0] == fence[0] and len(match[1]) >= len(fence) and not match[2].strip():
            fence = None
            info = ""
