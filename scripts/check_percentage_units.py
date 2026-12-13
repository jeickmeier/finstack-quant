"""Require explicit hundred-scale units on public numeric percentage fields."""

from __future__ import annotations

from collections.abc import Iterator
from pathlib import Path
import re
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))

from rust_source import iter_rust_sources, mask_non_code

PUBLIC_FIELD = re.compile(r"\bpub\s+(\w+)\s*:\s*([^;{}\n]+)")
# Enum variant members inherit the enum's visibility. Match the body after
# masking strings and comments so braces in examples never count as variants.
PUBLIC_ENUM = re.compile(r"\bpub\s+enum\s+\w+[^;{}]*\{(?:[^{}]|\{[^{}]*\})*\}")
VARIANT_FIELD = re.compile(r"\b(\w+)\s*:(?!:)\s*([^;{}\n]+)")
NUMBER = re.compile(r"\b(?:[fiu]\d+|[iu]size|Decimal)\b")
UNITS = re.compile(r"\bpercent(?:age)?\b|%|\bper\s+100\b|\b100(?:\.0)?\s*=\s*par\b", re.I)
FRACTION = re.compile(r"\b(?:fraction(?:al)?|decimal)\b", re.I)
EXAMPLE = re.compile(r"(\d+(?:\.\d+)?)\s*(?:=|for|means|is)\s*(\d+(?:\.\d+)?)\s*%")


def violations(source: str) -> Iterator[tuple[int, str]]:
    """Report missing units and fractions described under a percent name."""
    if not ("pct" in source or "percent" in source):
        return
    lines = source.splitlines()
    code = mask_non_code(source)
    fields = list(PUBLIC_FIELD.finditer(code))
    for enum in PUBLIC_ENUM.finditer(code):
        fields.extend(VARIANT_FIELD.finditer(code, enum.start(), enum.end()))
    for field in fields:
        name, ty = field.groups()
        if not {"pct", "percent", "percentage"}.intersection(name.split("_")) or not NUMBER.search(ty):
            continue
        index = code.count("\n", 0, field.start())
        first = index
        while first and lines[first - 1].lstrip().startswith(("///", "#[")):
            first -= 1
        docs = " ".join(line.strip()[3:] for line in lines[first:index] if line.lstrip().startswith("///"))
        examples = EXAMPLE.findall(docs.replace("\x60", ""))
        if not UNITS.search(docs) or FRACTION.search(docs) or any(float(a) != float(b) for a, b in examples):
            yield index + 1, name


def main() -> int:
    """Inspect public fields in hand-written Rust sources."""
    failed = False
    for path in iter_rust_sources(Path(__file__).resolve().parents[1]):
        for line, name in violations(path.read_text(encoding="utf-8")):
            print(f"{path}:{line}: {name} needs explicit percent or per-100 units. Use _fraction for a decimal share.")
            failed = True
    return int(failed)


if __name__ == "__main__":
    raise SystemExit(main())
