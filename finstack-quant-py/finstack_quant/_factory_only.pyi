"""Typing marker for native classes constructed only by factories or return values."""

from typing import Never, Self

class _FactoryOnly:
    """Exclude direct construction from the stub surface."""

    def __new__(cls, unavailable: Never, /) -> Self: ...
