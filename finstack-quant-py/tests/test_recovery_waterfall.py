"""Behavioral tests for the Python recovery-waterfall bindings."""

from __future__ import annotations

import pytest

from finstack_quant.models.credit.recovery_waterfall import (
    RecoveryAllocation,
    RecoveryClaim,
    RecoveryWaterfallResult,
    allocate_recovery,
)


def test_recovery_waterfall_delegates_collateral_and_priority_allocation() -> None:
    claims = [
        RecoveryClaim(
            id="secured",
            seniority="first_lien",
            priority=1,
            principal=100.0,
            accrued=0.0,
            penalties=0.0,
            collateral_haircut=0.25,
            collateral_value=60.0,
        ),
        RecoveryClaim(
            id="peer",
            seniority="first_lien",
            priority=1,
            principal=100.0,
            accrued=0.0,
            penalties=0.0,
            collateral_haircut=0.0,
        ),
        RecoveryClaim(
            id="junior",
            seniority="subordinated",
            priority=2,
            principal=50.0,
            accrued=0.0,
            penalties=0.0,
            collateral_haircut=0.0,
        ),
    ]

    result = allocate_recovery(100.0, claims)

    assert isinstance(result, RecoveryWaterfallResult)
    assert result.total_distributed == pytest.approx(100.0)
    assert result.undistributed_estate == 0.0
    assert result.apr_satisfied
    assert [allocation.id for allocation in result.allocations] == [
        "secured",
        "peer",
        "junior",
    ]
    assert all(isinstance(allocation, RecoveryAllocation) for allocation in result.allocations)
    # 45 is secured. The remaining 55 is shared in the ratio 55:100 by the first liens.
    for allocation, claim, collateral, general, total in zip(
        result.allocations,
        [100.0, 100.0, 50.0],
        [45.0, 0.0, 0.0],
        [19.516129032258064, 35.483870967741936, 0.0],
        [64.51612903225806, 35.483870967741936, 0.0],
        strict=True,
    ):
        assert allocation.total_claim == claim
        assert allocation.collateral_recovery == pytest.approx(collateral)
        assert allocation.general_recovery == pytest.approx(general, abs=1e-12)
        assert allocation.total_recovery == pytest.approx(total, abs=1e-12)


def test_recovery_waterfall_maps_rust_validation_errors() -> None:
    claim = RecoveryClaim(
        id="bad", seniority="first_lien", priority=1, principal=-1.0, accrued=0.0, penalties=0.0, collateral_haircut=0.0
    )

    with pytest.raises(ValueError, match="principal"):
        allocate_recovery(10.0, [claim])


def test_recovery_waterfall_accepts_decimal_collateral_rounding() -> None:
    claims = [
        RecoveryClaim(
            id="first",
            seniority="first_lien",
            priority=1,
            principal=0.1,
            accrued=0.0,
            penalties=0.0,
            collateral_haircut=0.0,
            collateral_value=0.1,
        ),
        RecoveryClaim(
            id="second",
            seniority="first_lien",
            priority=1,
            principal=0.2,
            accrued=0.0,
            penalties=0.0,
            collateral_haircut=0.0,
            collateral_value=0.2,
        ),
    ]

    result = allocate_recovery(0.3, claims)

    assert result.total_distributed == pytest.approx(0.3, abs=1e-15)
    assert result.undistributed_estate == pytest.approx(0.0, abs=1e-15)
    for allocation, name, amount in zip(result.allocations, ["first", "second"], [0.1, 0.2], strict=True):
        assert allocation.id == name
        assert allocation.total_claim == amount
        assert allocation.collateral_recovery == pytest.approx(amount, abs=1e-15)
        assert allocation.general_recovery == pytest.approx(0.0, abs=1e-15)
        assert allocation.total_recovery == pytest.approx(amount, abs=1e-15)
        assert allocation.total_recovery <= amount


def test_recovery_claim_and_allocation_round_trip() -> None:
    import pickle

    claim = RecoveryClaim(
        id="SEN",
        seniority="secured",
        priority=1,
        principal=100.0,
        accrued=0.0,
        penalties=0.0,
        collateral_haircut=0.25,
        collateral_value=60.0,
    )
    assert RecoveryClaim.from_json(claim.to_json()) == claim
    assert pickle.loads(pickle.dumps(claim)) == claim  # noqa: S301 - trusted in-process round trip
    assert repr(claim) == 'RecoveryClaim(id="SEN", seniority="secured", priority=1, total_claim=100)'

    allocation = allocate_recovery(100.0, [claim]).allocations[0]
    assert RecoveryAllocation.from_json(allocation.to_json()) == allocation
    frame = allocation.to_pandas()
    assert len(frame) == 1
    assert frame["id"].iloc[0] == "SEN"
    assert frame["collateral_recovery"].iloc[0] == pytest.approx(45.0)


def test_recovery_waterfall_rejects_duplicate_trimmed_ids() -> None:
    claims = [
        RecoveryClaim(
            id="duplicate",
            seniority="first_lien",
            priority=1,
            principal=1.0,
            accrued=0.0,
            penalties=0.0,
            collateral_haircut=0.0,
        ),
        RecoveryClaim(
            id=" duplicate ",
            seniority="subordinated",
            priority=2,
            principal=1.0,
            accrued=0.0,
            penalties=0.0,
            collateral_haircut=0.0,
        ),
    ]

    with pytest.raises(
        ValueError,
        match="duplicate recovery claim id after trimming: 'duplicate'",
    ):
        allocate_recovery(2.0, claims)


def test_recovery_claim_requires_accrued_penalties_and_haircut() -> None:
    """MODA-006: no binding-invented zeros; the Rust wire form requires all three."""
    with pytest.raises(ValueError, match="missing field `accrued`"):
        RecoveryClaim(id="SEN", seniority="secured", priority=1, principal=100.0, collateral_value=50.0)  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="missing field `collateral_haircut`"):
        RecoveryClaim(id="SEN", seniority="secured", priority=1, principal=100.0, accrued=0.0, penalties=0.0)  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="collateral_haircut"):
        RecoveryClaim.from_json(
            '{"id":"A","seniority":"s","priority":1,"principal":100.0,"accrued":0.0,"penalties":0.0}'
        )
    claim = RecoveryClaim(
        id="SEN",
        seniority="secured",
        priority=1,
        principal=100.0,
        accrued=0.0,
        penalties=0.0,
        collateral_haircut=0.3,
        collateral_value=50.0,
    )
    other = RecoveryClaim(
        id="JUN", seniority="unsecured", priority=2, principal=100.0, accrued=0.0, penalties=0.0, collateral_haircut=0.0
    )
    assert allocate_recovery(60.0, [claim, other]).allocations[0].collateral_recovery == pytest.approx(35.0)
