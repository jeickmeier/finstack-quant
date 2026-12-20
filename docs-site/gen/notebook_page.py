"""Turn one executed notebook into a searchable site page and its captured outputs."""

from __future__ import annotations

import base64
from collections.abc import Callable
import html
import json
from pathlib import Path
import posixpath
import re

import nbformat

SETUP_TAG = "setup"
_QUESTION = re.compile(r"^\*\*Desk question:\*\*[ \t]*(.+?)[ \t]*$", re.M)
_TITLE = re.compile(r"\A#[ \t]+(.+?)[ \t]*(?:\n+|\Z)")
# Code and maths are copied through untouched; everything else is prose.
_LITERAL = re.compile(r"(```.*?```|`[^`\n]+`|\$\$.*?\$\$|\$[^$\n]+\$)", re.S)
_LINK = re.compile(r"\]\(([^)\s#]+\.ipynb)(#[^)\s]*)?\)")
_STYLE = re.compile(r"<style[^>]*>(.*?)</style>\s*", re.S)
_HOUSE_TABLE = re.compile(r'id="T_finstack_\d+"')
_RIGHT_ALIGNED = re.compile(r"\.col(\d+)\s*\{\s*text-align:\s*right", re.S)


def _prose(text: str, relative: str, published: dict[str, str]) -> str:
    """Escape the characters MDX would read as code and point notebook links at pages."""

    def link(match: re.Match[str]) -> str:
        target = posixpath.normpath(posixpath.join(posixpath.dirname(relative), match[1]))
        if target not in published:
            raise ValueError(f"{relative}: link to an unpublished notebook: {match[1]}")
        return f"](/notebooks/{target.removesuffix('.ipynb')}{match[2] or ''})"

    return _LINK.sub(link, re.sub(r"([{}<$])", r"\\\1", text))


def _literal(text: str, published: dict[str, str]) -> str:
    """Put display maths on its own lines and link a notebook path written as code."""
    if text.startswith("$$"):
        return f"$$\n{text[2:-2].strip()}\n$$"
    path = text.strip("`")
    if path in published:
        return f"[{_prose(published[path], path, published)}](/notebooks/{path.removesuffix('.ipynb')})"
    return text


def markdown_to_mdx(source: str, relative: str, published: dict[str, str]) -> str:
    """Return one markdown cell as MDX, leaving its code and maths intact."""
    parts = _LITERAL.split(source)
    return "".join(
        _literal(part, published) if number % 2 else _prose(part, relative, published)
        for number, part in enumerate(parts)
    )


def _fence(source: str) -> str:
    ticks = max([2, *(len(run) for run in re.findall(r"`+", source))]) + 1
    return f"{'`' * ticks}python\n{source.rstrip()}\n{'`' * ticks}"


def _table(markup: str) -> str:
    """Let the site style a house table; a heatmap keeps the colours it came with."""
    style = _STYLE.search(markup)
    if style is None or not _HOUSE_TABLE.search(markup):
        return markup
    body = _STYLE.sub("", markup)
    for column in _RIGHT_ALIGNED.findall(style[1]):
        body = re.sub(rf'(class="[^"]*\bcol{column})(?=[\s"])', r"\1 numeric", body)
    return body


def capture_outputs(cell: nbformat.NotebookNode, save_image: Callable[[str, bytes], str]) -> list[dict[str, str]]:
    """Return a cell's outputs as text, table and image records, in display order."""
    records: list[dict[str, str]] = []
    for number, output in enumerate(cell.outputs):
        if output.output_type == "stream":
            if records and records[-1]["type"] == "text":
                records[-1]["text"] += output.text
            else:
                records.append({"type": "text", "text": output.text})
            continue
        data = output.get("data", {})
        if "image/png" in data:
            name = save_image(f"{cell.id}-{number}.png", base64.b64decode(data["image/png"]))
            records.append({"type": "image", "src": name})
        elif "text/html" in data:
            records.append({"type": "html", "html": _table(data["text/html"])})
        elif "text/plain" in data:
            records.append({"type": "text", "text": data["text/plain"]})
        else:
            raise ValueError(f"cell {cell.id}: no page form for output {sorted(data)}")
    return records


def title(notebook: nbformat.NotebookNode, relative: str) -> str:
    """Return the level-one heading that opens a notebook."""
    first = notebook.cells[0]
    match = _TITLE.match(first.source) if first.cell_type == "markdown" else None
    if match is None:
        raise ValueError(f"{relative}: the first cell must open with a level-one heading")
    return match[1]


def render_page(notebook: nbformat.NotebookNode, relative: str, published: dict[str, str], assets: Path) -> str:
    """Write a notebook's captured outputs below ``assets`` and return its MDX page.

    ``published`` maps each published notebook path to its title.
    """
    question = _QUESTION.search(notebook.cells[0].source)
    slug = relative.removesuffix(".ipynb")
    target = assets / slug
    target.mkdir(parents=True, exist_ok=True)

    def save_image(name: str, content: bytes) -> str:
        (target / name).write_bytes(content)
        return f"/notebook-assets/{slug}/{name}"

    outputs: dict[str, list[dict[str, str]]] = {}
    body = []
    for number, cell in enumerate(notebook.cells):
        if cell.cell_type == "markdown":
            source = cell.source
            if number == 0:
                source = _QUESTION.sub("", _TITLE.sub("", source, count=1), count=1).lstrip()
            body.append(markdown_to_mdx(source, relative, published))
            continue
        fence = _fence(cell.source)
        if SETUP_TAG in cell.metadata.get("tags", []):
            summary = cell.source.splitlines()[0].lstrip("# ").rstrip(".")
            fence = f"<NotebookSetup title={{{json.dumps(summary)}}}>\n\n{fence}\n\n</NotebookSetup>"
        body.append(fence)
        if cell.outputs:
            outputs[cell.id] = capture_outputs(cell, save_image)
            body.append(f'<NotebookOutput notebook="{slug}" cell="{cell.id}" />')
    (target / "outputs.json").write_text(json.dumps(outputs, indent=1, ensure_ascii=False))
    description = html.unescape(question[1].strip().strip('"')) if question else ""
    heading = json.dumps(published[relative].replace("`", ""), ensure_ascii=False)
    frontmatter = f"---\ntitle: {heading}\ndescription: {json.dumps(description, ensure_ascii=False)}\n---\n"
    return frontmatter + "\n" + "\n\n".join(body) + "\n"
