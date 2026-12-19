"""Render the canonical bibliography with its exact reference anchors."""

from __future__ import annotations

import os
import re

from common import REPO, SITE, markdown_heading_slug
from mdx_utils import iter_markdown_fences
from nbconvert.filters.markdown_mistune import markdown2html_mistune

_MARKDOWN_LINK_RE = re.compile(r"(?<!!)\[([^\]]+)\]\(([^)\s]+)(?:\s+\"[^\"]*\")?\)")
_EXTERNAL_OR_ABSOLUTE_PREFIXES = ("http://", "https://", "mailto:", "#", "/")


def rewrite_relative_links(markdown: str) -> str:
    """Convert repo-relative Markdown links outside code fences into readable text."""

    def replace(match: re.Match[str]) -> str:
        label, target = match[1], match[2]
        if target.startswith(_EXTERNAL_OR_ABSOLUTE_PREFIXES):
            return match[0]
        return f"{label} (`{target}`)"

    parts = [
        line if in_fence else _MARKDOWN_LINK_RE.sub(replace, line)
        for _num, line, in_fence, _info in iter_markdown_fences(markdown)
    ]
    return "".join(parts)


def render_references_html(source: str, base_path: str = "") -> str:
    """Render REFERENCES.md text to standalone HTML with preserved heading anchors."""
    anchors = set(re.findall(r'<a\s+(?:id|name)=["\']([^"\']+)', source))

    def heading_anchor(match: re.Match[str]) -> str:
        """Preserve the syllabus's Markdown heading slugs in nbconvert HTML."""
        slug = markdown_heading_slug(match[2])
        if slug in anchors:
            return match[0]
        anchors.add(slug)
        return f'<a id="{slug}"></a>\n\n{match[0]}'

    normalized = rewrite_relative_links(source)
    normalized = re.sub(r"^(#{1,6})[ \t]+(\S.*)$", heading_anchor, normalized, flags=re.M)
    body = markdown2html_mistune(normalized)
    prefix = f"/{base_path.strip('/')}" if base_path.strip("/") else ""
    return (
        '<!doctype html><html lang="en"><meta charset="utf-8">'
        '<meta name="viewport" content="width=device-width,initial-scale=1">'
        "<title>Finstack Quant references</title>"
        "<style>body{max-width:76ch;margin:3rem auto;padding:0 1.2rem;font:17px/1.65 system-ui;color:#183a32;background:#fafbf9}"
        "a{color:#286d60}h2{margin-top:3rem}code{font-size:.9em}"
        "nav{display:flex;gap:1.25rem;margin-bottom:2rem;font-size:.95rem}</style>"
        f'<nav><a href="{prefix}/">Overview</a><a href="{prefix}/reference/">API Reference</a></nav>'
        f"<main>{body}</main></html>"
    )


def main() -> int:
    """Generate a local supporting bibliography without a duplicate reference source."""
    source = (REPO / "docs/REFERENCES.md").read_text(encoding="utf-8")
    base_path = os.environ.get("NEXT_PUBLIC_BASE_PATH", "")
    target = SITE / "public/references.html"
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(render_references_html(source, base_path=base_path), encoding="utf-8")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
