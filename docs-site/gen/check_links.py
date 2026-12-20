"""Reject broken local links, fragment targets and assets in the static export."""

from __future__ import annotations

import argparse
from html.parser import HTMLParser
import os
from pathlib import Path
from urllib.parse import unquote, urlsplit

from common import SITE


class Links(HTMLParser):
    """Collect links and anchors from rendered HTML rather than raw MDX."""

    def __init__(self) -> None:
        """Create empty link and anchor inventories."""
        super().__init__()
        self.links: set[str] = set()
        self.anchors: set[str] = set()

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        """Record supported URL-bearing elements and fragment targets."""
        fields = dict(attrs)
        if fields.get("id"):
            self.anchors.add(fields["id"])
        if tag == "a" and fields.get("name"):
            self.anchors.add(fields["name"])
        if tag == "link" and {"preconnect", "dns-prefetch"}.intersection((fields.get("rel") or "").lower().split()):
            return
        attribute = "href" if tag in {"a", "link"} else "src" if tag in {"img", "script", "iframe", "source"} else None
        if attribute and fields.get(attribute):
            self.links.add(fields[attribute])


def _normalize_base_path(base_path: str) -> str:
    stripped = base_path.strip().strip("/")
    return f"/{stripped}" if stripped else ""


def _resolve_link_target(root: Path, page: Path, raw: str, prefix: str, href: str) -> tuple[Path | None, str | None]:
    """Resolve one decoded URL path relative to the static export root."""
    if raw.startswith("/"):
        if prefix:
            if raw == prefix:
                raw = "/"
            elif raw.startswith(prefix + "/"):
                raw = raw[len(prefix) :]
            else:
                return None, f"{page.relative_to(root)}: root-relative link missing base path {prefix}: {href}"
        target = (root / raw.lstrip("/")).resolve()
    elif raw:
        target = (page.parent / raw).resolve()
    else:
        target = page
    if not target.is_relative_to(root):
        return None, f"{page.relative_to(root)}: destination escapes export: {href}"
    if target.is_dir():
        target = target / "index.html"
    elif not target.exists() and not target.suffix:
        target = target.with_suffix(".html")
    return target, None


def check(root: Path, base_path: str = "") -> list[str]:
    """Check every locally rendered destination and return actionable failures."""
    root = root.resolve()
    prefix = _normalize_base_path(base_path)
    pages: dict[Path, Links] = {}
    for path in root.rglob("*.html"):
        parser = Links()
        parser.feed(path.read_text(encoding="utf-8"))
        pages[path] = parser
    if not pages:
        return [f"No rendered HTML found under {root}"]
    errors = []
    for page, parsed in pages.items():
        for href in parsed.links:
            url = urlsplit(href)
            if url.scheme or url.netloc:
                continue
            target, error = _resolve_link_target(root, page, unquote(url.path), prefix, href)
            if error:
                errors.append(error)
                continue
            if target is None or not target.is_file():
                errors.append(f"{page.relative_to(root)}: missing destination {href}")
            elif (
                url.fragment
                and target in pages
                and not {url.fragment, unquote(url.fragment)}.intersection(pages[target].anchors)
            ):
                errors.append(f"{page.relative_to(root)}: missing fragment {href}")
    return sorted(set(errors))


def main() -> int:
    """Validate the selected static export and report broken links."""
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=SITE / "out")
    parser.add_argument(
        "--base-path",
        default=os.environ.get("NEXT_PUBLIC_BASE_PATH", ""),
        help="Optional configured Next.js basePath prefix (defaults to NEXT_PUBLIC_BASE_PATH)",
    )
    args = parser.parse_args()
    errors = check(args.root, base_path=args.base_path)
    for error in errors:
        print(error)
    if not errors:
        print("All rendered local links and assets resolve")
    return int(bool(errors))


if __name__ == "__main__":
    raise SystemExit(main())
