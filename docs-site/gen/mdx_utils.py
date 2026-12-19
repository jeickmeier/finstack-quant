"""Shared Markdown/MDX fence masking and strict JSON helpers for docs-site generators."""

from __future__ import annotations

from collections.abc import Iterator
import re
from typing import NoReturn

FENCE_START_RE = re.compile(r"^ {0,3}(`{3,}+|~{3,}+)(.*)$")
COMMENT_RE = re.compile(r"\{/\*.*?\*/\}|<!--.*?-->", re.S)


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


def _mask_preserving_newlines(value: str) -> str:
    return "".join(ch if ch in "\r\n" else " " for ch in value)


def visible_mdx(text: str, *, mask_comments: bool = True) -> str:
    """Mask fenced code blocks (and optionally MDX/HTML comments) while preserving offsets."""
    parts = [
        _mask_preserving_newlines(line) if in_fence else line
        for _num, line, in_fence, _info in iter_markdown_fences(text)
    ]
    result = "".join(parts)
    if mask_comments:
        return COMMENT_RE.sub(lambda match: _mask_preserving_newlines(match[0]), result)
    return result


def reject_json_constant(token: str) -> NoReturn:
    """Reject non-standard JSON tokens such as NaN and Infinity."""
    raise ValueError(f"Non-standard JSON constant: {token}")
