"""Statements analytics ECL binding tests."""

from __future__ import annotations

from datetime import date
from decimal import Decimal
import json
import pickle
from typing import TYPE_CHECKING

import pytest

if TYPE_CHECKING:
    from finstack_quant.statements_analytics import Exposure, StagingConfig


_EMBEDDED_STAGING_FIELDS: dict[str, object] = {
    "pd_delta_absolute": 0.01,
    "pd_delta_relative": 2.0,
    "rating_downgrade_notches": 3,
    "rating_scale_labels": None,
    "dpd_stage2_threshold": 30,
    "dpd_stage3_threshold": 90,
    "qualitative_triggers_enabled": True,
    "stage3_qualitative_triggers_enabled": True,
    "cure_periods_stage2_to_1": 3,
    "cure_periods_stage3_to_2": 12,
}


def _staging(**changes: object) -> StagingConfig:
    """Complete explicit staging policy with the embedded values and ``changes``."""
    from finstack_quant.statements_analytics import StagingConfig

    return StagingConfig(**{**_EMBEDDED_STAGING_FIELDS, **changes})  # type: ignore[arg-type]


def _exposure(**kwargs: object) -> Exposure:
    from finstack_quant.statements_analytics import Exposure

    defaults: dict[str, object] = {
        "id": "loan",
        "currency": "USD",
        "ead": 1_000_000.0,
        "lgd": 0.45,
        "eir": 0.06,
        "remaining_maturity_years": 1.0,
    }
    defaults.update(kwargs)
    return Exposure(**defaults)  # type: ignore[arg-type]


def test_classify_stage_uses_canonical_defaults_and_backstop_toggles() -> None:
    """Exposure and classification defaults are resolved by canonical Rust."""
    from finstack_quant.statements_analytics import Stage, classify_stage

    exposure = _exposure(ead=100.0, lgd=0.4, eir=0.05, remaining_maturity_years=5.0)
    assert exposure.days_past_due == 0
    assert exposure.undrawn == 0.0
    assert exposure.ccf is None

    clean = classify_stage(exposure, 0.02, 0.015)
    assert clean.stage == Stage.STAGE_1
    assert Stage.from_name("stage1") == clean.stage
    assert str(clean.stage) == "stage1"
    assert clean.triggers == ["no_trigger"]

    with pytest.raises(AttributeError):
        exposure.days_past_due = 30  # type: ignore[misc]

    dpd30 = _exposure(ead=100.0, lgd=0.4, eir=0.05, remaining_maturity_years=5.0, days_past_due=30)
    assert classify_stage(dpd30, 0.02, 0.015).stage == Stage.STAGE_2

    # Exercise the upper end of the public threshold field separately
    # from the standard 30 and 90 day staging rules.
    no_dpd = _staging(dpd_stage2_threshold=4_294_967_294, dpd_stage3_threshold=4_294_967_295)
    assert classify_stage(dpd30, 0.02, 0.015, no_dpd).stage == Stage.STAGE_1

    dpd91 = _exposure(ead=100.0, lgd=0.4, eir=0.05, remaining_maturity_years=5.0, days_past_due=91)
    assert classify_stage(dpd91, 0.02, 0.015).stage == Stage.STAGE_3
    assert classify_stage(dpd91, 0.02, 0.015, no_dpd).stage == Stage.STAGE_1


def test_classify_stage_uses_default_or_explicit_pd_threshold() -> None:
    """The SICR PD-delta threshold comes from ``StagingConfig``, not the binding."""
    from finstack_quant.statements_analytics import Stage, classify_stage

    exposure = _exposure(ead=100.0, lgd=0.4, eir=0.05, remaining_maturity_years=5.0)
    assert classify_stage(exposure, 0.026, 0.015).stage == Stage.STAGE_2

    relaxed = _staging(pd_delta_absolute=0.02)
    assert classify_stage(exposure, 0.026, 0.015, relaxed).stage == Stage.STAGE_1


def test_classify_stage_result_round_trips_through_json() -> None:
    """``StageResult`` is a serde-backed typed wrapper."""
    from finstack_quant.statements_analytics import StageResult, classify_stage

    result = classify_stage(_exposure(), 0.02, 0.015)
    assert StageResult.from_json(result.to_json()).stage == result.stage
    assert result.cured is False


def test_classify_then_measure_workflow() -> None:
    """The classify-then-measure workflow composes without a string round-trip."""
    from finstack_quant.statements_analytics import classify_stage, compute_ecl

    exposure = _exposure(remaining_maturity_years=5.0)
    stage = classify_stage(exposure, 0.02, 0.015).stage
    result = compute_ecl(exposure, [(0.0, 0.0), (5.0, 0.10)], stage=stage)
    assert result.stage == stage
    # Stage 1 ends at a year. 450,000 loss basis, quarterly 0.5% default
    # increments discounted at 6% to quarter midpoints. Allow binary error.
    assert str(stage) == "stage1"
    assert result.ecl == pytest.approx(8742.73217675127, rel=1e-12)
    # The serde name is accepted interchangeably with the enum.
    assert compute_ecl(exposure, [(0.0, 0.0), (5.0, 0.10)], stage=str(stage)).ecl == pytest.approx(
        8742.73217675127, rel=1e-12
    )


def test_compute_ecl_weighted_validates_scenario_weights() -> None:
    """Weighted ECL rejects malformed scenario probabilities from Rust."""
    from finstack_quant.statements_analytics import EclScenario, compute_ecl_weighted

    scenarios = [
        EclScenario(id="base", weight="0.75", pd_schedule=[(0.0, 0.0), (1.0, 0.02)]),
        EclScenario(id="downside", weight="0.20", pd_schedule=[(0.0, 0.0), (1.0, 0.05)]),
    ]

    with pytest.raises(ValueError, match=r"(?i)probabilities must sum"):
        compute_ecl_weighted(_exposure(), scenarios, "stage1")


def test_compute_ecl_weighted_preserves_public_error_mapping() -> None:
    """Missing scenarios and PD schedules remain public ValueError failures."""
    from finstack_quant.statements_analytics import EclScenario, compute_ecl_weighted

    with pytest.raises(ValueError, match="At least one scenario is required for weighted ECL"):
        compute_ecl_weighted(_exposure(), [], "stage1")

    incomplete = compute_ecl_weighted(_exposure(), [EclScenario(id="absent", weight="1")], "stage1")
    assert incomplete.ecl is None
    assert incomplete.scenario_breakdown[0].id == "absent"


def test_compute_ecl_weighted_returns_probability_weighted_ecl() -> None:
    """Weighted ECL binding delegates the scenario aggregation to Rust."""
    from finstack_quant.statements_analytics import EclScenario, compute_ecl, compute_ecl_weighted

    base_curve = [(0.0, 0.0), (1.0, 0.02)]
    downside_curve = [(0.0, 0.0), (1.0, 0.05)]
    exposure = _exposure()

    base = compute_ecl(exposure, base_curve, "stage1").ecl
    downside = compute_ecl(exposure, downside_curve, "stage1").ecl
    weighted = compute_ecl_weighted(
        exposure,
        [
            EclScenario(id="base", weight="0.70", pd_schedule=base_curve),
            EclScenario(id="downside", weight="0.30", pd_schedule=downside_curve),
        ],
        "stage1",
    )

    # Quarterly midpoint PV of 2%, 5% and 2.9% annual marginal losses.
    assert base == pytest.approx(8742.73217675127, rel=1e-12)
    assert downside == pytest.approx(21856.830441878174, rel=1e-12)
    assert weighted.ecl == pytest.approx(12676.961656289342, rel=1e-12)
    assert len(weighted.scenario_breakdown) == 2
    assert [row.weight for row in weighted.scenario_breakdown] == [Decimal("0.70"), Decimal("0.30")]


def test_weighted_result_exposes_bucket_audit_trail() -> None:
    """``WeightedEclResult`` carries the per-scenario bucket table."""
    from finstack_quant.statements_analytics import EclScenario, WeightedEclResult, compute_ecl_weighted

    result = compute_ecl_weighted(
        _exposure(remaining_maturity_years=2.0),
        [EclScenario(id="base", weight="1", pd_schedule=[(0.0, 0.0), (2.0, 0.04)])],
        stage="stage2",
    )
    frame = result.to_pandas()
    assert result.to_arrow().column_names()[:2] == ["scenario", "weight"]
    assert result.to_polars().height == len(frame)
    assert list(frame.columns)[:2] == ["scenario", "weight"]
    assert frame["ecl"].tolist() == pytest.approx(
        [
            2233.6714073564845,
            2201.368859353849,
            2169.5334591170063,
            2138.15845092393,
            2107.2371767514,
            2076.7630748621214,
            2046.7296784122702,
            2017.1306140791792,
        ],
        rel=1e-12,
    )
    assert result.ecl == pytest.approx(16990.592720856243, rel=1e-12)

    scenario_result = result.scenario_breakdown[0].result
    assert scenario_result is not None
    assert scenario_result.buckets
    assert scenario_result.buckets[0].ead == 1_000_000.0
    assert WeightedEclResult.from_json(result.to_json()).ecl == pytest.approx(16990.592720856243, rel=1e-12)
    bucket = scenario_result.buckets[0]
    outcome = result.scenario_breakdown[0]
    assert pickle.loads(pickle.dumps(bucket)).to_json() == bucket.to_json()  # noqa: S301
    assert pickle.loads(pickle.dumps(outcome)).to_json() == outcome.to_json()  # noqa: S301


def test_compute_ecl_prices_undrawn_commitment() -> None:
    """EAD is derived in Rust as ``ead + undrawn * ccf``."""
    from finstack_quant.statements_analytics import compute_ecl

    curve = [(0.0, 0.0), (1.0, 0.02)]
    drawn = compute_ecl(_exposure(), curve, "stage1").ecl
    revolver = compute_ecl(_exposure(undrawn=1_000_000.0, ccf=0.5), curve, "stage1").ecl
    assert drawn == pytest.approx(8742.73217675127, rel=1e-12)
    assert revolver == pytest.approx(13114.098265126904, rel=1e-12)


def test_compute_ecl_weighted_requires_the_authored_anchor() -> None:
    """Named scenarios require the explicit (0, 0) knot."""
    from finstack_quant.statements_analytics import EclScenario, compute_ecl, compute_ecl_weighted

    anchored = [(0.0, 0.0), (1.0, 0.02)]
    unanchored = [(1.0, 0.02)]
    exposure = _exposure()

    assert compute_ecl(exposure, unanchored, "stage1").ecl == pytest.approx(
        compute_ecl(exposure, anchored, "stage1").ecl
    )
    with pytest.raises(ValueError, match=r"(?i)anchor|start"):
        compute_ecl_weighted(exposure, [EclScenario(id="base", weight="1", pd_schedule=unanchored)], "stage1")


def test_compute_ecl_ead_schedule_reduces_lifetime_ecl() -> None:
    """An amortizing EAD profile lowers ECL versus a constant balance."""
    from finstack_quant.statements_analytics import compute_ecl

    curve = [(0.0, 0.0), (5.0, 0.10)]
    bullet = compute_ecl(_exposure(remaining_maturity_years=5.0), curve, stage="stage2").ecl
    amortizing = compute_ecl(
        _exposure(
            remaining_maturity_years=5.0,
            ead_schedule=[(0.0, 1_000_000.0), (5.0, 0.0)],
        ),
        curve,
        stage="stage2",
    ).ecl
    assert amortizing < bullet


def test_dated_recovery_changes_allowance() -> None:
    from finstack_quant.core.money import Money
    from finstack_quant.statements_analytics import ImpairedExposure, RecoveryEvidence, compute_impaired_ecl

    exposure = ImpairedExposure(
        exposure_id="credit-impaired",
        carrying_amount_source="ledger",
        carrying_amount=Money(100, "USD"),
        reporting_date="2025-01-01",
        effective_interest_rate="0.10",
        recovery_day_count="act_365f",
    )
    immediate = compute_impaired_ecl(
        exposure, RecoveryEvidence(source_id="workout", amount=Money(88, "USD"), date="2025-01-01")
    )
    delayed = compute_impaired_ecl(
        exposure, RecoveryEvidence(source_id="workout", amount=Money(88, "USD"), date="2026-01-01")
    )
    assert immediate.allowance.amount == pytest.approx(12)
    assert delayed.allowance.amount == pytest.approx(20)


def test_ecl_scenario_preserves_exact_probability_and_typed_inputs() -> None:
    """Round-trip the authored schedule and exact scenario weight."""
    from finstack_quant.statements_analytics import EclScenario

    pd_schedule = [(0.0, 0.0), (1.0, 0.02)]
    scenario = EclScenario(id="base", weight="0.700", pd_schedule=pd_schedule, lgd_override=0.25)
    restored = pickle.loads(pickle.dumps(scenario))  # noqa: S301
    assert restored.id == "base"
    assert restored.weight == Decimal("0.700")
    assert restored.pd_schedule == pd_schedule
    assert restored.lgd_override == 0.25


def test_impaired_ecl_exports_exact_recovery_evidence_and_pickles() -> None:
    """Keep typed carrying evidence and unrounded amounts through both exits."""
    from finstack_quant.core.dates import DayCount
    from finstack_quant.core.money import Money
    from finstack_quant.statements_analytics import (
        ImpairedEclResult,
        ImpairedEclScenario,
        ImpairedExposure,
        RecoveryEvidence,
        compute_impaired_ecl,
        compute_impaired_ecl_weighted,
    )

    carrying = Decimal("100.000000000000000001")
    reporting_date = date(2025, 1, 1)
    exposure = ImpairedExposure(
        exposure_id="loan",
        carrying_amount_source="ledger",
        carrying_amount=Money.from_decimal(carrying, "USD"),
        reporting_date=reporting_date,
        effective_interest_rate="0",
        recovery_day_count="act_365f",
    )
    recovery = RecoveryEvidence(source_id="workout", amount=Money(80, "USD"), date=reporting_date)
    scenario = ImpairedEclScenario(id="base", weight="1", recovery=recovery)
    result = compute_impaired_ecl(exposure, recovery)
    weighted = compute_impaired_ecl_weighted(exposure, [scenario])

    for value in (exposure, recovery, scenario, result, weighted):
        restored = pickle.loads(pickle.dumps(value))  # noqa: S301
        assert type(restored) is type(value)
        assert restored.to_json() == value.to_json()

    assert result.exposure.exposure_id == "loan"
    assert result.exposure.carrying_amount_source == "ledger"
    assert result.exposure.reporting_date == reporting_date
    assert result.exposure.effective_interest_rate == Decimal(0)
    assert result.exposure.recovery_day_count == DayCount.ACT_365F
    assert result.recovery.date == reporting_date
    assert result.recovery.source_id == "workout"
    assert result.recovery.amount.amount_decimal == Decimal(80)
    assert scenario.weight == Decimal(1)
    assert scenario.recovery is not None
    assert scenario.recovery.source_id == "workout"
    assert weighted.exposure.carrying_amount_source == "ledger"

    [row] = result.to_pyarrow().to_pylist()
    assert row["currency"] == "USD"
    assert row["reporting_date"] == reporting_date.isoformat()
    assert row["recovery_source"] == "workout"
    assert row["carrying_amount"] == str(carrying)
    assert row["allowance"] == "20.000000000000000001"
    assert result.to_arrow().column_names() == list(row)

    wire = json.loads(result.to_json())
    wire["allowance"]["currency"] = "EUR"
    inconsistent = ImpairedEclResult.from_json(json.dumps(wire))
    with pytest.raises(ValueError, match="Currency mismatch"):
        inconsistent.to_arrow()


def test_same_rating_pd_deterioration_reaches_stage_two() -> None:
    from finstack_quant.statements_analytics import Stage, classify_stage

    exposure = _exposure(current_rating="BBB", origination_rating="BBB")
    assert classify_stage(exposure, 0.20, 0.01).stage == Stage.STAGE_2


def test_performing_ecl_rejects_stage_three_and_invalid_buckets() -> None:
    from finstack_quant.statements_analytics import EclConfig, Stage, compute_ecl

    exposure = _exposure(ead=100.0, lgd=1.0, eir=0.1)
    with pytest.raises(ValueError, match="dated carrying and recovery"):
        compute_ecl(exposure, [(1.0, 0.1)], stage=Stage.STAGE_3)
    for width in [0.0, 1.0e-5, -0.25]:
        with pytest.raises(ValueError, match="bucket_width_years"):
            EclConfig(bucket_width_years=width, lgd_type="point_in_time")
    for invalid in [float("nan"), float("inf")]:
        with pytest.raises(ValueError, match="non-finite"):
            EclConfig(bucket_width_years=invalid, lgd_type="point_in_time")
        with pytest.raises(ValueError, match=r"(?i)knot"):
            compute_ecl(exposure, [(0.0, 0.0), (invalid, 0.1)], stage=Stage.STAGE_2)


def test_compute_ecl_requires_stage_and_honours_custom_staging_policy() -> None:
    """STMT-002: no hidden default-policy staging inside ``compute_ecl``.

    The stage comes from ``classify_stage`` under the desk's policy; omitting it
    is a ``TypeError`` rather than a silent ``StagingConfig()`` classification.
    """
    from finstack_quant.statements_analytics import (
        EclScenario,
        Stage,
        classify_stage,
        compute_ecl,
        compute_ecl_weighted,
    )

    exposure = _exposure(remaining_maturity_years=3.0)
    schedule = [(1.0, 0.02), (3.0, 0.06)]
    lenient = _staging(pd_delta_absolute=0.05, pd_delta_relative=None)

    with pytest.raises(TypeError):
        compute_ecl(exposure, schedule)  # type: ignore[call-arg]
    with pytest.raises(TypeError):
        compute_ecl_weighted(exposure, [EclScenario(id="base", weight="1", pd_schedule=[(0.0, 0.0), *schedule])])  # type: ignore[call-arg]

    assert classify_stage(exposure, 0.03, 0.015).stage == Stage.STAGE_2
    stage = classify_stage(exposure, 0.03, 0.015, lenient).stage
    assert stage == Stage.STAGE_1
    lenient_ecl = compute_ecl(exposure, schedule, stage)
    assert lenient_ecl.stage == Stage.STAGE_1
    assert lenient_ecl.ecl == pytest.approx(8742.732176751271, rel=1e-12)
    assert compute_ecl_weighted(
        exposure, [EclScenario(id="base", weight="1", pd_schedule=[(0.0, 0.0), *schedule])], stage
    ).ecl == pytest.approx(lenient_ecl.ecl)


def test_exposure_counters_default_from_rust() -> None:
    """STMT-006: DPD and cure counters default to the Rust ``Exposure`` default."""
    exposure = _exposure()
    assert (exposure.days_past_due, exposure.consecutive_performing_periods) == (0, 0)
    # An omitted keyword takes the Rust default; ``None`` is not a spelling of it.
    with pytest.raises(ValueError, match="null, expected u32"):
        _exposure(days_past_due=None)


def test_exposure_wire_and_pickle_use_the_rust_shape() -> None:
    import json
    import pickle

    from finstack_quant.statements_analytics import Exposure, Stage, classify_stage

    exposure = _exposure(current_rating="BBB", origination_rating="BBB", segments=["corporate"])
    document = json.loads(exposure.to_json())
    assert set(document).isdisjoint({"current_pd", "origination_pd"})
    restored = Exposure.from_json(exposure.to_json())
    assert restored.to_json() == exposure.to_json()
    round_trip = pickle.loads(pickle.dumps(exposure))  # noqa: S301 - trusted in-process payload
    assert round_trip.to_json() == exposure.to_json()
    assert classify_stage(restored, 0.20, 0.01).stage == Stage.STAGE_2

    document["current_pd"] = 0.20
    with pytest.raises(ValueError, match="unknown field"):
        Exposure.from_json(json.dumps(document))


def test_staging_probabilities_are_required_and_validated() -> None:
    from finstack_quant.statements_analytics import classify_stage

    exposure = _exposure()
    with pytest.raises(TypeError, match="origination_pd"):
        classify_stage(exposure, 0.02)  # type: ignore[call-arg]
    with pytest.raises(TypeError, match="current_pd"):
        classify_stage(exposure, True, 0.02)
    with pytest.raises(ValueError, match="finite probabilities"):
        classify_stage(exposure, 1.01, 0.02)
    with pytest.raises(ValueError, match="finite probabilities"):
        classify_stage(exposure, 0.01, float("nan"))


def _host_fixture() -> Exposure:
    """Fixture pinned identically by the Rust request tests and the WASM facade tests."""
    return _exposure(id="host", ead=100.0, lgd=0.4, eir=0.0, remaining_maturity_years=2.0, ccf=0.0)


def test_compute_ecl_config_selects_the_lgd_methodology() -> None:
    """Golden values match ``request::tests::compute_ecl_applies_the_configured_lgd_methodology``."""
    from finstack_quant.models.credit.lgd import DownturnLgd
    from finstack_quant.statements_analytics import EclConfig, EclScenario, compute_ecl, compute_ecl_weighted

    exposure = _host_fixture()
    schedule = [(0.0, 0.0), (2.0, 0.2)]
    assert compute_ecl(exposure, schedule, "stage2").ecl == pytest.approx(8.0, abs=1e-12)
    pit = EclConfig(bucket_width_years=0.25, lgd_type="point_in_time")
    assert compute_ecl(exposure, schedule, "stage2", pit).ecl == pytest.approx(8.0, abs=1e-12)

    ttc = EclConfig(bucket_width_years=0.25, lgd_type="through_the_cycle", ttc_lgd=0.5)
    assert ttc.lgd_type == "through_the_cycle"
    assert compute_ecl(exposure, schedule, "stage2", ttc).ecl == pytest.approx(10.0, abs=1e-12)

    floor = DownturnLgd.regulatory_floor(0.1, 0.0)
    downturn = EclConfig(bucket_width_years=0.25, lgd_type="downturn", downturn_lgd=floor)
    assert downturn.downturn_lgd is not None
    assert downturn.downturn_lgd.adjust(0.4) == pytest.approx(0.5)
    assert compute_ecl(exposure, schedule, "stage2", downturn).ecl == pytest.approx(10.0, abs=1e-12)
    assert EclConfig.from_json(downturn.to_json()).lgd_type == "downturn"
    assert pickle.loads(pickle.dumps(ttc)).ttc_lgd == 0.5  # noqa: S301

    overridden = [EclScenario(id="base", weight="1", pd_schedule=schedule, lgd_override=0.3)]
    with pytest.raises(ValueError, match=r"(?i)through"):
        compute_ecl_weighted(exposure, overridden, "stage2", ttc)


def test_ecl_config_rejects_inconsistent_lgd_methodology() -> None:
    from finstack_quant.statements_analytics import EclConfig

    with pytest.raises(ValueError, match="ttc_lgd"):
        EclConfig(bucket_width_years=0.25, lgd_type="through_the_cycle")
    with pytest.raises(ValueError, match="downturn_lgd"):
        EclConfig(bucket_width_years=0.25, lgd_type="downturn")
    with pytest.raises(ValueError, match="ttc_lgd"):
        EclConfig(bucket_width_years=0.25, lgd_type="point_in_time", ttc_lgd=0.5)
    with pytest.raises(ValueError, match="unknown variant"):
        EclConfig(bucket_width_years=0.25, lgd_type="stressed")  # type: ignore[arg-type]
    with pytest.raises(ValueError, match="unknown field"):
        EclConfig(bucket_width=0.25, lgd_type="point_in_time")  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="missing field `bucket_width_years`"):
        EclConfig(lgd_type="through_the_cycle", ttc_lgd=0.5)  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="missing field `lgd_type`"):
        EclConfig(bucket_width_years=0.25)  # type: ignore[call-arg]


def test_staging_config_requires_a_complete_policy() -> None:
    from finstack_quant.statements_analytics import StagingConfig

    with pytest.raises(ValueError, match="missing field"):
        StagingConfig(pd_delta_absolute=0.02)  # type: ignore[call-arg]
    with pytest.raises(ValueError, match="dpd_stage2_threshold must be below"):
        _staging(dpd_stage2_threshold=90)


def test_unknown_rating_blocks_stage_one_without_another_trigger() -> None:
    from finstack_quant.statements_analytics import Stage, classify_stage

    exposure = _exposure(current_rating="BB+", origination_rating="BBB")
    with pytest.raises(ValueError, match="not on the staging rating scale"):
        classify_stage(exposure, 0.02, 0.015)
    assert classify_stage(exposure, 0.20, 0.01).stage == Stage.STAGE_2


def test_compute_cecl_applies_scenario_lgd_and_forecast_reversion() -> None:
    """Undiscounted USD losses 8 and 20, weighted 75% and 25%."""
    from finstack_quant.statements_analytics import CeclConfig, CeclResult, EclScenario, compute_cecl

    exposure = _host_fixture()
    scenarios = [
        EclScenario(id="base", weight="0.75", pd_schedule=[(0.0, 0.0), (2.0, 0.2)]),
        EclScenario(id="down", weight="0.25", pd_schedule=[(0.0, 0.0), (2.0, 0.4)], lgd_override=0.5),
    ]
    result = compute_cecl(exposure, scenarios)
    assert result.ecl == pytest.approx(11.0, abs=1e-12)
    assert result.exposure_id == "host"
    assert result.horizon == 2.0
    assert result.methodology == "pd_lgd_ead"
    assert compute_cecl(exposure, scenarios, CeclConfig(**CECL_POLICY)).ecl == pytest.approx(11.0, abs=1e-12)
    assert CeclResult.from_json(result.to_json()).ecl == pytest.approx(11.0, abs=1e-12)

    warm = CeclConfig(**(CECL_POLICY | {"methodology": "warm"}), warm_annual_loss_rate=0.01)
    assert compute_cecl(exposure, [], warm).ecl == pytest.approx(2.0, abs=1e-12)

    method = {"linear": {"reversion_years": 1.0, "lookback_years": 0.25}}
    linear = CeclConfig(**(CECL_POLICY | {"forecast_horizon_years": 1.0, "reversion_method": method}))
    assert linear.reversion_method == method
    assert pickle.loads(pickle.dumps(linear)).forecast_horizon_years == 1.0  # noqa: S301
    # Year-two survival is the geometric mean of 98% historical
    # survival and the annualized final forecast quarter's survival.
    # Apply 75/25 scenario weights with 40%/50% LGDs, no discount.
    assert compute_cecl(exposure, scenarios, linear).ecl == pytest.approx(8.42752783807031, abs=1e-12)


def test_compute_cecl_rejects_missing_or_short_evidence() -> None:
    from finstack_quant.statements_analytics import CeclConfig, EclScenario, compute_cecl

    exposure = _host_fixture()
    absent = [EclScenario(id="base", weight="1")]
    with pytest.raises(ValueError, match="no PD schedule"):
        compute_cecl(exposure, absent)
    short = [EclScenario(id="base", weight="1", pd_schedule=[(0.0, 0.0), (1.0, 0.1)])]
    with pytest.raises(ValueError, match="must cover"):
        compute_cecl(exposure, short)
    with pytest.raises(ValueError, match="sum to exactly one"):
        compute_cecl(exposure, [])
    with pytest.raises(ValueError, match="warm_annual_loss_rate"):
        CeclConfig(**(CECL_POLICY | {"methodology": "warm"}))


CECL_POLICY = {
    "bucket_width_years": 0.25,
    "forecast_horizon_years": 2.0,
    "reversion_method": "immediate",
    "historical_annual_pd": 0.02,
    "impaired_dpd_threshold": 90,
    "impaired_qualitative_triggers_enabled": True,
    "impaired_time_to_recovery_years": 1.0,
    "discount_expected_losses": True,
    "methodology": "pd_lgd_ead",
}


def test_cecl_policy_does_not_inherit_a_missing_discount_choice() -> None:
    from finstack_quant.statements_analytics import CeclConfig

    partial = dict(CECL_POLICY)
    del partial["discount_expected_losses"]
    with pytest.raises(ValueError, match="missing field `discount_expected_losses`"):
        CeclConfig.from_json(json.dumps(partial))


def test_cecl_requires_explicit_ccf_for_positive_undrawn_commitment() -> None:
    from finstack_quant.statements_analytics import CeclConfig, compute_cecl

    exposure = _exposure(undrawn=100.0)
    config = CeclConfig(**(CECL_POLICY | {"methodology": "warm"}), warm_annual_loss_rate=0.01)
    with pytest.raises(ValueError, match="explicit CCF is required"):
        compute_cecl(exposure, [], config)
