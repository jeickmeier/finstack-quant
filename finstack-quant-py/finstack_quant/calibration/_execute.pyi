"""Stub declarations mirroring ``finstack-quant-py/src/bindings/calibration/execute.rs``."""

from __future__ import annotations

import datetime
from typing import Any
from finstack_quant.core import FinstackError
from finstack_quant.core.market_data import MarketContext
from finstack_quant._wire.calibration import CalibrationEnvelope as CalibrationEnvelopeInput
from finstack_quant._wire.valuations import InstrumentEnvelope, LmmLoadingProfile
from finstack_quant._wire.portfolio import CalibrationQuoteCoordinate
from finstack_quant.calibration._envelope import CalibrationEnvelope
from finstack_quant.calibration._report import CalibrationValidationReport
from finstack_quant.calibration._result import CalibrationResultEnvelope
from finstack_quant.valuations.instruments import BermudanSwaption

class CalibrationEnvelopeError(FinstackError):
    """Raised when calibration ingestion, validation, or solving fails.

    Carries ``kind``, ``stage``, ``step_id``, ``solver_diagnostics`` (dict of
    fit-acceptance diagnostics for solver failures, else ``None``), ``details``
    (JSON string) and ``diagnostics`` (list of dicts with ``pointer``,
    ``message``, ``code`` and ``expected_version`` for strict-load failures).

    Examples:
    --------
    >>> from finstack_quant.calibration import CalibrationEnvelopeError, dry_run
    >>> try:
    ...     dry_run({})
    ... except CalibrationEnvelopeError as exc:
    ...     isinstance(exc.diagnostics, list)
    True

    """

    kind: str
    stage: str
    step_id: str | None
    solver_diagnostics: dict[str, Any] | None
    details: str
    diagnostics: list[dict[str, Any]]

def validate_calibration(
    envelope: CalibrationEnvelopeInput,
) -> CalibrationEnvelope:
    """Validate a calibration envelope and return it in canonical typed form.

    Parameters
    ----------
    envelope : CalibrationEnvelopeInput
        Typed envelope, or an envelope dict using the schema marker
        ``finstack_quant.calibration/1``. Load JSON text with
        ``CalibrationEnvelope.from_json``.

    Returns
    -------
    CalibrationEnvelope
        The validated envelope.

    Raises
    ------
    TypeError
        If ``envelope`` is neither a typed envelope nor a dict.
    CalibrationEnvelopeError
        If strict loading or static validation rejects the envelope. Static
        validation is fail-fast (first error only); use :func:`dry_run` to list
        every static error. Strict-load failures carry ``diagnostics``.

    Examples:
    --------
    >>> from finstack_quant.calibration import CalibrationEnvelope, CalibrationPlan, validate_calibration
    >>> validate_calibration(CalibrationEnvelope(CalibrationPlan([], id="smoke"), [])).plan.id
    'smoke'

    """

def dry_run(
    envelope: CalibrationEnvelopeInput,
) -> CalibrationValidationReport:
    """Validate an envelope statically without invoking the solver.

    Unlike :func:`validate_calibration`, semantic findings are returned in the
    report rather than raised, and every static error is collected in one pass.

    Parameters
    ----------
    envelope : CalibrationEnvelopeInput
        Typed envelope, or an envelope dict. Load JSON text with
        ``CalibrationEnvelope.from_json``.

    Returns
    -------
    CalibrationValidationReport
        Every static error plus the step dependency graph.

    Raises
    ------
    TypeError
        If ``envelope`` is neither a typed envelope nor a dict.
    CalibrationEnvelopeError
        Only when the input cannot be strictly loaded as an envelope (malformed
        JSON, wrong schema marker, unknown fields, resource limits). Those
        failures carry ``diagnostics`` with JSON pointers.

    Examples:
    --------
    >>> from finstack_quant.calibration import CalibrationEnvelope, CalibrationPlan, dry_run
    >>> dry_run(CalibrationEnvelope(CalibrationPlan([], id="smoke"), [])).errors
    []

    """

def calibrate(
    envelope: CalibrationEnvelopeInput,
) -> CalibrationResultEnvelope:
    """Execute a calibration plan and return the calibrated market and reports.

    Parameters
    ----------
    envelope : CalibrationEnvelopeInput
        Typed envelope, or an envelope dict using the schema marker
        ``finstack_quant.calibration/1``. Load JSON text with
        ``CalibrationEnvelope.from_json``.

    Returns
    -------
    CalibrationResultEnvelope
        Calibrated market, plan-level report, per-step reports and residuals.

    Raises
    ------
    TypeError
        If ``envelope`` is neither a typed envelope nor a dict.
    CalibrationEnvelopeError
        If ingestion, validation, context construction, target construction,
        solving, or final fit acceptance fails. Static validation is fail-fast;
        use :func:`dry_run` to list every static error.

    Examples:
    --------
    >>> from finstack_quant.calibration import CalibrationEnvelope, CalibrationPlan, calibrate
    >>> calibrate(CalibrationEnvelope(CalibrationPlan([], id="smoke"), [])).success
    True

    """

def calibrate_bermudan_lmm_base_vol(
    instrument: BermudanSwaption | InstrumentEnvelope,
    market: MarketContext,
    as_of: datetime.date | str,
) -> float:
    """Calibrate the explicit Bermudan LMM loading scale from the market surface.

    Requires ``instrument_pricing_overrides.model_config.lmm_bermudan`` on the
    swaption to supply the authored displacement and loading profile explicitly
    (or call :func:`calibrate_bermudan_lmm_base_vol_with_config`).

    Parameters
    ----------
    instrument : BermudanSwaption | InstrumentEnvelope
        Typed Bermudan swaption instrument (with explicit
        ``model_config.lmm_bermudan``) or its canonical instrument envelope dict.
    market : MarketContext
        Market carrying the discount curve and a dated Black swaption surface. Its expiry clock must start at ``as_of``; expiry and ATM strike must lie inside the observed grid.
    as_of : datetime.date | datetime.datetime | pandas.Timestamp | str
        Valuation date used for tenor and expiry construction.

    Returns
    -------
    float
        Positive finite LMM base volatility, annualized decimal, to place in
        ``model_config.lmm_base_vol``.

    Raises
    ------
    ValueError
        If ``model_config.lmm_bermudan`` is omitted, the instrument is not a
        Bermudan swaption, or inputs are invalid.
    KeyError
        If a referenced curve or surface is missing from ``market``.
    RuntimeError
        If the Rebonato calibration fails.

    Examples:
    --------
    >>> from finstack_quant.calibration import calibrate_bermudan_lmm_base_vol
    >>> from finstack_quant.core.market_data import MarketContext
    >>> calibrate_bermudan_lmm_base_vol({}, MarketContext(), "2025-01-01")
    Traceback (most recent call last):
    ValueError: ...

    """

def calibrate_bermudan_lmm_base_vol_with_config(
    instrument: BermudanSwaption | InstrumentEnvelope,
    market: MarketContext,
    as_of: datetime.date | str,
    displacement: float,
    loading_profile: LmmLoadingProfile,
) -> float:
    """Calibrate the explicit Bermudan LMM loading scale with an authored displacement and loading profile.

    Mirrors Rust ``calibrate_bermudan_lmm_base_vol_with_config``: supplies
    ``displacement`` and ``loading_profile`` directly instead of reading
    ``model_config.lmm_bermudan`` from ``instrument``.

    Parameters
    ----------
    instrument : BermudanSwaption | InstrumentEnvelope
        Typed Bermudan swaption instrument or its canonical instrument
        envelope dict.
    market : MarketContext
        Market carrying the discount curve and a dated Black swaption surface.
        Its expiry clock must start at ``as_of``; expiry and ATM strike must
        lie inside the observed grid.
    as_of : datetime.date | datetime.datetime | pandas.Timestamp | str
        Valuation date used for tenor and expiry construction.
    displacement : float
        Authored shifted-lognormal displacement ``d`` as a finite decimal rate.
    loading_profile : LmmLoadingProfile
        Authored two-factor loading profile label (for example
        ``"linear_two_factor_v1"``).

    Returns
    -------
    float
        Positive finite LMM base volatility, annualized decimal, to place in
        ``model_config.lmm_base_vol``.

    Raises
    ------
    ValueError
        If the instrument is not a Bermudan swaption or inputs are invalid.
    KeyError
        If a referenced curve or surface is missing from ``market``.
    RuntimeError
        If the Rebonato calibration fails.

    Examples:
    --------
    >>> from finstack_quant.calibration import calibrate_bermudan_lmm_base_vol_with_config
    >>> from finstack_quant.core.market_data import MarketContext
    >>> calibrate_bermudan_lmm_base_vol_with_config({}, MarketContext(), "2025-01-01", 0.01, "linear_two_factor_v1")
    Traceback (most recent call last):
    ValueError: ...

    """

def quote_coordinates(market: MarketContext, curve_id: str) -> list[CalibrationQuoteCoordinate]:
    """The quote coordinates a calibrated curve recorded, in quote order.

    Each coordinate names an authored quote and the contractual date it matured
    on after holiday rules, exactly as the calibration executed it. These are the
    ``quote`` records ``GirrQuoteTarget`` takes and the values of a
    ``CsrQuoteSource``'s ``vertices``. A discount or forward curve reports its
    executed rate-quote bindings; a hazard curve its par-spread replay quotes.

    Parameters
    ----------
    market : MarketContext
        Market holding the calibrated curve.
    curve_id : str
        Identifier of a discount, forward or hazard curve built by calibration.
        When curves of several kinds share the identifier and record quotes,
        they must record the same coordinates.

    Returns
    -------
    list[CalibrationQuoteCoordinate]
        ``{"quote_id": str, "pillar_date": str}`` records with ISO dates.

    Raises
    ------
    ValueError
        If no discount, forward or hazard curve of that identifier records its
        quotes (a hand-built curve, or a rate curve built from a transcribed
        quote list), or if curves of different kinds under the identifier
        record different coordinates.

    Examples
    --------
    >>> from finstack_quant.calibration import (
    ...     CalibrationEnvelope,
    ...     CalibrationPlan,
    ...     CalibrationStep,
    ...     DiscountCurveParams,
    ...     RateQuote,
    ...     calibrate,
    ...     quote_coordinates,
    ... )
    >>> quotes = [
    ...     RateQuote.deposit("DEP-3M", "USD-SOFR-OIS", "3M", 0.052),
    ...     RateQuote.deposit("DEP-6M", "USD-SOFR-OIS", "6M", 0.051),
    ... ]
    >>> step = CalibrationStep(
    ...     "USD-OIS", DiscountCurveParams(curve_id="USD-OIS", currency="USD", base_date="2025-01-15"), quote_set="ois"
    ... )
    >>> plan = CalibrationPlan([step], quote_sets={"ois": [q.id for q in quotes]})
    >>> market = calibrate(CalibrationEnvelope(plan, quotes)).market
    >>> quote_coordinates(market, "USD-OIS")
    [{'quote_id': 'DEP-3M', 'pillar_date': '2025-04-17'}, {'quote_id': 'DEP-6M', 'pillar_date': '2025-07-17'}]
    """
    ...
