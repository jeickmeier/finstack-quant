"""Shared pricing helpers for instrument-level golden fixtures."""

from __future__ import annotations

import json

from finstack_quant.calibration import (
    CalibrationEnvelopeError,
    calibrate,
)
from finstack_quant.core.market_data import MarketContext
from finstack_quant.valuations.instruments import price_instrument
from tests.golden.pricing_validation import requested_metrics, validated_instrument_json
from tests.golden.schema import GoldenFixture


def _resolve_market(market: dict) -> MarketContext:
    """Return a MarketContext from a `snapshot` or `envelope` market block.

    A `snapshot` carries materialized MarketContext JSON; an `envelope`
    carries a CalibrationEnvelope routed through the calibration engine. On
    envelope failures the wrapped exception preserves the structured
    ``CalibrationEnvelopeError`` payload (``kind``, ``step_id``, ``details``).
    """
    kind = market.get("kind")
    if kind == "snapshot":
        return MarketContext.from_json(json.dumps(market["data"]))
    if kind == "envelope":
        envelope = market["envelope"]
        plan_id = envelope.get("plan", {}).get("id", "?")
        try:
            result = calibrate(envelope)
        except CalibrationEnvelopeError as exc:
            raise CalibrationEnvelopeError(
                f"calibrate market envelope for plan '{plan_id}' failed ({exc.kind}, step={exc.step_id}): {exc}"
            ) from exc
        return result.market
    msg = f"pricing fixture market.kind must be 'snapshot' or 'envelope', got {kind!r}"
    raise ValueError(msg)


def run_pricing_fixture(fixture: GoldenFixture) -> dict[str, float]:
    """Run one common pricing fixture through the Python bindings."""
    body = fixture.body
    market = _resolve_market(body["market"])
    instrument_json = validated_instrument_json(body["instrument"])
    metrics = requested_metrics(fixture.expected)
    stochastic_structured_credit = body["model"] == "structured_credit_stochastic"
    deterministic_metrics = (
        [metric for metric in metrics if metric in {"cs01", "z_spread"}] if stochastic_structured_credit else []
    )
    stochastic_metrics = [
        metric for metric in metrics if not stochastic_structured_credit or metric not in {"cs01", "z_spread"}
    ]
    result = price_instrument(
        instrument_json,
        market,
        fixture.metadata.valuation_date,
        model=body["model"],
        metrics=stochastic_metrics,
    )
    # The structured-credit goldens pin stochastic expected loss and
    # deterministic cashflow-based spread risk on their respective paths.
    deterministic_result = (
        price_instrument(
            instrument_json,
            market,
            fixture.metadata.valuation_date,
            metrics=deterministic_metrics,
        )
        if deterministic_metrics
        else None
    )

    actuals: dict[str, float] = {}
    for metric in fixture.expected:
        if metric == "npv":
            actuals[metric] = float(result.price)
            continue
        metric_result = deterministic_result if metric.split("::", 1)[0] in {"cs01", "z_spread"} else result
        if metric_result is None:
            msg = f"result missing metric {metric!r}"
            raise ValueError(msg)
        value = metric_result.get_metric(metric)
        if value is None:
            raise ValueError(f"result missing metric {metric!r}")
        actuals[metric] = float(value)
    return actuals


def run(fixture: GoldenFixture) -> dict[str, float]:
    """Run a fixture that follows the shared pricing input contract."""
    return run_pricing_fixture(fixture)
