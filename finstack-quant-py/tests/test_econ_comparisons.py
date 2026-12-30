"""Validation of two-group and rank comparisons through Python."""

from __future__ import annotations

import pytest

from finstack_quant import econ


def test_comparisons_reject_incomplete_pairs_and_all_tied_ranks() -> None:
    """Require typed validation failures for undefined tests."""
    with pytest.raises(ValueError, match="dimensions"):
        econ.compare_groups({"method": "paired_t", "groups": [[1, 2], [1, 2, 3]]})
    with pytest.raises(ValueError, match="variation"):
        econ.compare_groups({"method": "kendall", "groups": [[1, 1, 1], [2, 1, 3]]})
