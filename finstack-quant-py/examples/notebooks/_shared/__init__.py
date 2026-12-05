"""Example-only helpers for the notebooks: staged books and markets, dated history, fixtures.

Import a helper from the module that defines it, for example
``from _shared.analyst_book import build_market``.
"""

from .market import DEMO_AS_OF
from .paths import REPOSITORY_ROOT

__all__ = [
    "DEMO_AS_OF",
    "REPOSITORY_ROOT",
]
