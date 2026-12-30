"""Cross-host fixture for ``PnlAttribution.pct_of_total_by_bucket``.

The WASM twin is
``finstack-quant-wasm/tests/facade/pnl_bucket_share_parity.test.mjs``: both
hosts read the same pinned attribution and compare to the same pinned records.

The two nonzero amounts are 25,111.870112110 and -2,377.990258833 USD
against 22,733.879853277 USD total. Percentages are in points.
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest

from finstack_quant.attribution import PnlAttribution

FIXTURE = Path(__file__).parent / "fixtures" / "pnl_bucket_shares.json"
ATTRIBUTION = Path(__file__).parent / "data" / "attribution_bond.json"


def test_buckets_match_the_records_pinned_for_both_hosts() -> None:
    actual = PnlAttribution.from_json(ATTRIBUTION.read_text()).pct_of_total_by_bucket()
    fields = [bucket["field"] for bucket in actual]
    assert fields[0] == "carry"
    assert fields[-1] == "residual"
    assert len(fields) == len(set(fields)) == 12
    # Independent decimal division. Allow only floating point roundoff in percent.
    assert [bucket["pct_of_total"] for bucket in actual] == pytest.approx(
        [110.4601162414, -10.4601162414, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], abs=1e-12
    )
    assert actual == json.loads(FIXTURE.read_text())
