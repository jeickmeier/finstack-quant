"""Location and loading of the shared golden fixtures."""

from __future__ import annotations

import json
from pathlib import Path
from typing import Any

DATA = Path(__file__).resolve().parents[1] / "data"


def load(relative: str) -> Any:
    """Return the parsed JSON fixture at ``goldens/data/<relative>``."""
    return json.loads((DATA / relative).read_text(encoding="utf-8"))
