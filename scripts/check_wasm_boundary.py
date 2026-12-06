"""Reject WASM bindings that bypass the structured serializer or error path.

Two rules, both run by `mise run wasm-lint` and the `wasm-boundary` pre-commit hook:

- `serde_wasm_bindgen::to_value` emits ES `Map`s that `JSON.stringify`
  silently drops. Every binding returns through `crate::utils::to_js_value`,
  which uses the `json_compatible` serializer; `src/utils/serialize.rs` is the only
  legitimate call site.
- A JS error built from a string (`JsValue::from_str`,
  `JsValue::from(format!(..))`, `js_sys::Error::new`) has no `name` or `kind`,
  unlike every error routed through `crate::utils::to_js_err`. Helpers return a
  typed Rust error, not `Result<_, String>`. Comment lines are ignored.
"""

from __future__ import annotations

from pathlib import Path
import re
import sys

WASM_SRC = Path(__file__).resolve().parents[1] / "finstack-quant-wasm" / "src"

RAW_SERIALIZER = "serde_wasm_bindgen::to_value"
BARE_ERROR = re.compile(r"JsValue::from_str|js_sys::Error::new|Err\(JsValue::from|JsValue::from\(format!")
STRING_ERROR = re.compile(r"-> Result<[^>]*, String>")
COMMENT = re.compile(r"^\s*//")
_ERROR_TOKENS = ("JsValue::from", "js_sys::Error::new", ", String>")


def _serializer_offenders_in_text(path: Path, text: str) -> list[str]:
    if RAW_SERIALIZER not in text:
        return []
    return [
        f"{path}:{number}: {line.strip()}"
        for number, line in enumerate(text.splitlines(), start=1)
        if RAW_SERIALIZER in line
    ]


def _error_offenders_in_text(path: Path, text: str) -> list[str]:
    if not any(token in text for token in _ERROR_TOKENS):
        return []
    return [
        f"{path}:{number}: {line.strip()}"
        for number, line in enumerate(text.splitlines(), start=1)
        if not COMMENT.match(line) and (BARE_ERROR.search(line) or STRING_ERROR.search(line))
    ]


def serializer_offenders(src: Path) -> list[str]:
    """Return `path:line: text` for every raw serializer call outside `src/utils/serialize.rs`."""
    helper = src / "utils" / "serialize.rs"
    found: list[str] = []
    for path in sorted(src.rglob("*.rs")):
        if path == helper:
            continue
        found.extend(_serializer_offenders_in_text(path, path.read_text(encoding="utf-8")))
    return found


def error_offenders(src: Path) -> list[str]:
    """Return `path:line: text` for every string-built error under `src/api`."""
    api_dir = src / "api"
    if not api_dir.is_dir():
        return []
    found: list[str] = []
    for path in sorted(api_dir.rglob("*.rs")):
        found.extend(_error_offenders_in_text(path, path.read_text(encoding="utf-8")))
    return found


def main(src: Path = WASM_SRC) -> int:
    """Print every violation and return a non-zero exit status when any exist."""
    helper = src / "utils" / "serialize.rs"
    api_dir = src / "api"
    serializer: list[str] = []
    errors: list[str] = []
    for path in sorted(src.rglob("*.rs")):
        check_serializer = path != helper
        check_errors = path.is_relative_to(api_dir)
        if not check_serializer and not check_errors:
            continue
        text = path.read_text(encoding="utf-8")
        if check_serializer:
            serializer.extend(_serializer_offenders_in_text(path, text))
        if check_errors:
            errors.extend(_error_offenders_in_text(path, text))
    status = 0
    if serializer:
        print("Raw serde_wasm_bindgen::to_value is banned outside src/utils/serialize.rs.")
        print("It emits ES Maps that JSON.stringify drops; use crate::utils::to_js_value.")
        print("\n".join(serializer))
        status = 1
    if errors:
        print("Bindings must throw through crate::utils::to_js_err (structured FinstackError with kind).")
        print("\n".join(errors))
        status = 1
    if status == 0:
        print("WASM boundary check passed: serializer and error paths are structured.")
    return status


if __name__ == "__main__":
    sys.exit(main())
