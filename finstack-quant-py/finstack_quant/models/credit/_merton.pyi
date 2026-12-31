"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/credit/merton.rs``."""

from __future__ import annotations

from finstack_quant._factory_only import _FactoryOnly
import datetime
import numpy as np
from numpy.typing import NDArray
import pandas
import polars as pl
from finstack_quant.core.dates import DayCount
from finstack_quant.core.market_data import HazardCurve
from finstack_quant.core.table import ArrowTable, LabeledSeries
from typing import Any
from finstack_quant.models.credit._paths import SimulatedPaths
from finstack_quant._wire.models import (
    CdsProxyFit,
    MertonEquityControls,
    MertonEquityDiagnostics,
    MertonHazardTerms,
    MertonPdControls,
    MertonPdDiagnostics,
    MertonReportIssue,
    MertonReportRequest,
)

class MertonBarrierType(_FactoryOnly):
    """
    Default barrier monitoring convention for structural credit models.

    Examples
    --------
    >>> from finstack_quant.models.credit import MertonBarrierType
    >>> MertonBarrierType.terminal() is not None
    True

    """

    @staticmethod
    def terminal() -> MertonBarrierType:
        """
        Classic Merton barrier tested only at maturity.

        Returns
        -------
        MertonBarrierType
            Terminal-barrier specification.

        Notes
        -----
        This method does not raise; it returns a fixed instance.

        Examples
        --------
        >>> from finstack_quant.models.credit import MertonBarrierType
        >>> bt = MertonBarrierType.terminal()
        >>> bt.to_json()
        '"terminal"'
        """
        ...

    @staticmethod
    def first_passage(barrier_growth_rate: float) -> MertonBarrierType:
        """
        Black-Cox first-passage barrier with optional growth rate.

        Parameters
        ----------
        barrier_growth_rate : float
            Continuous growth rate of the default barrier over time, as a
            decimal (e.g. ``0.02`` for 2% annual growth).

        Returns
        -------
        MertonBarrierType
            First-passage barrier specification.

        Notes
        -----
        This method does not raise; it returns a fixed instance.

        Examples
        --------
        >>> from finstack_quant.models.credit import MertonBarrierType
        >>> bt = MertonBarrierType.first_passage(0.02)
        >>> "first_passage" in bt.to_json()
        True

        Sources
        -------
        - Merton (1974): see docs/REFERENCES.md#merton-1974
        """
        ...

    @staticmethod
    def from_json(json: str) -> MertonBarrierType:
        """
        Deserialize a barrier type from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical JSON payload.

        Returns
        -------
        MertonBarrierType
            Parsed barrier type.

        Raises
        ------
        ValueError
            If JSON is malformed or fails validation.

        Examples
        --------
        >>> from finstack_quant.models.credit import MertonBarrierType
        >>> restored = MertonBarrierType.from_json(MertonBarrierType.terminal().to_json())
        >>> restored.to_json()
        '"terminal"'

        """
        ...

    def to_json(self) -> str:
        """
        Serialize this barrier type to compact JSON.

        Returns
        -------
        str
            JSON string.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...

class AssetDynamics(_FactoryOnly):
    """
    Asset return dynamics specification for structural credit models.

    Examples
    --------
    >>> from finstack_quant.models.credit import AssetDynamics
    >>> AssetDynamics.geometric_brownian() is not None
    True

    """

    @staticmethod
    def geometric_brownian() -> AssetDynamics:
        """
        Standard geometric Brownian motion (lognormal diffusion).

        Returns
        -------
        AssetDynamics
            GBM dynamics specification.

        Notes
        -----
        This method does not raise; it returns a fixed instance.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics
        >>> dyn = AssetDynamics.geometric_brownian()
        >>> dyn.to_json()
        '"geometric_brownian"'
        """
        ...

    @staticmethod
    def jump_diffusion(
        jump_intensity: float,
        jump_mean: float,
        jump_vol: float,
        omitted_mass_budget: float,
        max_terms: int,
    ) -> AssetDynamics:
        """
        Merton jump-diffusion asset dynamics.

        Parameters
        ----------
        jump_intensity : float
            Poisson jump arrival intensity (jumps per year).
        jump_mean : float
            Mean log-jump size.
        jump_vol : float
            Volatility of log-jump size.
        omitted_mass_budget : float
            Maximum omitted Poisson probability, strictly between zero and one half.
        max_terms : int
            Maximum conditional normal terms, from 1 through 1,000,000.

        Returns
        -------
        AssetDynamics
            Jump-diffusion specification.

        Notes
        -----
        This method does not raise; it returns a fixed instance.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics
        >>> dyn = AssetDynamics.jump_diffusion(0.5, -0.1, 0.2, 1e-16, 1_000_000)
        >>> "jump_diffusion" in dyn.to_json()
        True
        """
        ...

    @staticmethod
    def credit_grades(
        barrier_uncertainty: float,
        mean_recovery: float,
    ) -> AssetDynamics:
        """
        CreditGrades stochastic-barrier dynamics.

        Parameters
        ----------
        barrier_uncertainty : float
            Log-barrier volatility ``lambda`` (lognormal standard deviation of
            the default barrier).
        mean_recovery : float
            Barrier mean recovery on the model's debt basis as a decimal in
            ``[0, 1]``, independent of recovery on a priced obligation.

        Returns
        -------
        AssetDynamics
            CreditGrades dynamics specification.

        Notes
        -----
        This factory does not raise for numeric arguments. Numerical ranges
        are checked when the dynamics are attached to a model.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics
        >>> dyn = AssetDynamics.credit_grades(0.3, 0.4)
        >>> "credit_grades" in dyn.to_json()
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> AssetDynamics:
        """
        Deserialize asset dynamics from canonical JSON.

        Parameters
        ----------
        json : str
            Canonical JSON payload.

        Returns
        -------
        AssetDynamics
            Parsed dynamics specification.

        Raises
        ------
        ValueError
            If JSON is malformed or fails validation.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics
        >>> restored = AssetDynamics.from_json(AssetDynamics.geometric_brownian().to_json())
        >>> restored.to_json()
        '"geometric_brownian"'

        """
        ...

    def to_json(self) -> str:
        """
        Serialize these asset dynamics to compact JSON.

        Returns
        -------
        str
            JSON string.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...

class MertonReport(_FactoryOnly):
    """
    One Merton report: the model, its term structure and CDS terms.

    Returned by `merton_report`. Per-horizon sequences align with ``horizons``.
    A spread or implied-equity measure Rust rejects for this model reads as
    ``None`` and carries its message in ``errors``.

    Examples
    --------
    >>> from finstack_quant.models.credit import merton_report
    >>> report = merton_report({
    ...     "source": {
    ...         "kind": "equity",
    ...         "controls": {"max_iterations": 100, "value_rel_tol": 1e-11, "vol_rel_tol": 1e-11},
    ...         "equity_value": 50.0,
    ...         "equity_vol": 0.4,
    ...         "debt_barrier": 50.0,
    ...         "risk_free_rate": 0.03,
    ...         "payout_rate": 0.0,
    ...         "maturity": 1.0,
    ...     },
    ...     "horizons": [1.0, 5.0],
    ...     "maturity": 5.0,
    ...     "recovery": 0.4,
    ...     "survival_basis": "terminal_proxy",
    ...     "cds_intervals": 20,
    ... })
    >>> report.default_point
    50.0

    """

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` via the canonical JSON round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(MertonReport.from_json, (json,))`` so unpickling rebuilds the report.

        Notes
        -----
        This accessor does not raise; it serializes the stored value.
        """
        ...

    @staticmethod
    def from_json(json: str) -> MertonReport:
        """
        Deserialize a report from its canonical JSON form.

        Parameters
        ----------
        json : str
            Canonical JSON as produced by `to_json`; unknown fields are rejected.

        Returns
        -------
        MertonReport
            The reconstructed report; nothing is recomputed.

        Raises
        ------
        ValueError
            If ``json`` is malformed or has an unknown field.

        Examples
        --------
        >>> from finstack_quant.models.credit import MertonReport, merton_report
        >>> firm = {"asset_value": 100.0, "asset_vol": 0.25, "debt_barrier": 60.0, "risk_free_rate": 0.03}
        >>> firm |= {"payout_rate": 0.0, "barrier_type": "terminal", "dynamics": "geometric_brownian"}
        >>> source = {"kind": "model", "model": firm}
        >>> report = merton_report({
        ...     "source": source,
        ...     "horizons": [1.0],
        ...     "maturity": 5.0,
        ...     "recovery": 0.4,
        ...     "survival_basis": "terminal_proxy",
        ...     "cds_intervals": 20,
        ... })
        >>> MertonReport.from_json(report.to_json()).horizons
        [1.0]
        """
        ...

    def to_json(self) -> str:
        """
        Serialize the report to canonical JSON.

        Returns
        -------
        str
            Canonical JSON with a rejected measure as ``null`` and its message
            in ``errors``.

        Raises
        ------
        ValueError
            If the report holds a non-finite number that JSON cannot carry.
        """
        ...

    @property
    def model(self) -> MertonModel:
        """
        The model the report was computed from.

        Returns
        -------
        MertonModel
            The supplied model, or the model calibrated from equity.

        Notes
        -----
        This accessor does not raise; it reads the stored value.
        """
        ...

    @property
    def equity_diagnostics(self) -> MertonEquityDiagnostics | None:
        """
        Equity repricing diagnostics for a calibrated report.

        Returns
        -------
        MertonEquityDiagnostics | None
            Iteration count and relative value and volatility errors, or None for a supplied model.

        Notes
        -----
        This accessor does not raise. It reads the stored diagnostics.
        """
        ...

    @property
    def default_point(self) -> float | None:
        """
        Selected barrier of an equity source.

        Returns
        -------
        float | None
            Explicit barrier in the firm's monetary
            unit; ``None`` for a supplied model.

        Notes
        -----
        This accessor does not raise; it reads the stored value.
        """
        ...

    @property
    def horizons(self) -> list[float]:
        """
        The requested horizons in years, in request order.

        Returns
        -------
        list[float]
            Horizons in years; every per-horizon sequence aligns with them.

        Notes
        -----
        This accessor does not raise; it reads the stored value.
        """
        ...

    @property
    def default_probabilities(self) -> list[float]:
        """
        Default probability per horizon.

        Returns
        -------
        list[float]
            Decimal probabilities aligned with ``horizons``.

        Notes
        -----
        This accessor does not raise; it reads the stored value.
        """
        ...

    @property
    def jump_truncation(self) -> list[tuple[int, float]] | None:
        """Return Poisson diagnostics in request order.

        Returns
        -------
        list[tuple[int, float]] or None
            Retained counts and natural log omitted probabilities, or None without active jumps.

        Notes
        -----
        This accessor does not raise. It reads the stored diagnostics.
        """
        ...

    @property
    def probability_basis(self) -> str:
        """Identify the probability law used for the reported default probabilities.

        Returns
        -------
        str
            Either ``risk_neutral`` or the native ``credit_grades`` approximation.

        Notes
        -----
        This accessor does not raise. It reads the stored label.
        """
        ...

    @property
    def distance_to_default(self) -> list[float] | None:
        """
        Distance to default per horizon.

        Returns
        -------
        list[float] | None
            Terminal GBM distance at each horizon or None if unavailable.

        Notes
        -----
        This accessor does not raise; it reads the stored value.
        """
        ...

    @property
    def implied_spread(self) -> list[float] | None:
        """
        Exogenous-recovery zero-coupon spread per horizon.

        Returns
        -------
        list[float] | None
            Decimal per year aligned with ``horizons``; ``None`` when rejected,
            with the message in ``errors``.

        Notes
        -----
        This accessor does not raise; it reads the stored value.
        """
        ...

    @property
    def debt_spread(self) -> list[float] | None:
        """
        Endogenous Merton (1974) debt spread per horizon.

        Returns
        -------
        list[float] | None
            Decimal per year aligned with ``horizons``; ``None`` for a model
            without a terminal barrier, with the message in ``errors``.

        Notes
        -----
        This accessor does not raise; it reads the stored value.
        """
        ...

    @property
    def maturity(self) -> float:
        """
        The requested CDS and implied-equity maturity.

        Returns
        -------
        float
            Maturity in years.

        Notes
        -----
        This accessor does not raise; it reads the stored value.
        """
        ...

    @property
    def recovery(self) -> float:
        """
        The requested recovery.

        Returns
        -------
        float
            Decimal fraction of par used by the implied and CDS spreads.

        Notes
        -----
        This accessor does not raise; it reads the stored value.
        """
        ...

    @property
    def origin_pd(self) -> float:
        """
        Raw default probability at time zero.

        Returns
        -------
        float
            Probability before any survival conditioning.

        Notes
        -----
        This accessor does not raise. It reads the stored value.
        """
        ...

    @property
    def cds_intervals(self) -> int:
        """
        Uniform premium interval count.

        Returns
        -------
        int
            Number of ACT/365F proxy steps.

        Notes
        -----
        This accessor does not raise. It reads the stored value.
        """
        ...

    @property
    def survival_basis(self) -> str:
        """
        Origin and survival convention used for the proxy.

        Returns
        -------
        str
            The selected terminal_proxy, unconditional or alive_conditional law.

        Notes
        -----
        This accessor does not raise. It reads the stored value.
        """
        ...

    @property
    def cds_proxy_spread(self) -> float | None:
        """
        Time-only CDS proxy spread at ``maturity``.

        Returns
        -------
        float | None
            Decimal per year; ``None`` when rejected, with the message in ``errors``.

        Notes
        -----
        This accessor does not raise; it reads the stored value.
        """
        ...

    @property
    def implied_equity(self) -> tuple[float, float] | None:
        """
        Implied equity at ``maturity``.

        Returns
        -------
        tuple[float, float] | None
            ``(equity value, annualized equity volatility)``; ``None`` when
            rejected, with the message in ``errors``.

        Notes
        -----
        This accessor does not raise; it reads the stored value.
        """
        ...

    @property
    def errors(self) -> dict[str, MertonReportIssue]:
        """Return the first failure for each unavailable series or scalar.

        Returns
        -------
        dict[str, MertonReportIssue]
            Measure names mapped to ``horizon`` in years and the original ``message``.

        Raises
        ------
        ValueError
            If the stored failure payload cannot be serialized.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export the Merton report term structure as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            One row per horizon with ``horizon``, ``default_probability``,
            ``distance_to_default``, ``implied_spread`` and ``debt_spread``. Rejected spread columns hold nulls.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export the Merton report term structure as a pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            One row per horizon with ``horizon``, ``default_probability``,
            ``distance_to_default``, ``implied_spread`` and ``debt_spread``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the Merton report term structure as a Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            One row per horizon with ``horizon``, ``default_probability``,
            ``distance_to_default``, ``implied_spread`` and ``debt_spread``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the Merton report term structure as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per horizon with ``horizon``, ``default_probability``,
            ``distance_to_default``, ``implied_spread`` and ``debt_spread``.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def __repr__(self) -> str:
        """
        Return a compact debug representation.

        Returns
        -------
        str
            Debug text naming the class and its serialized fields.

        Notes
        -----
        This accessor does not raise; it serializes the stored value.
        """
        ...

def merton_report(request: MertonReportRequest) -> MertonReport:
    """
    Compute a Merton report in one call.

    Equity calibration uses an explicit positive debt barrier in equity units.

    Parameters
    ----------
    request : MertonReportRequest
        ``MertonReportRequest`` as a dict: ``source`` (``{"kind":
        "model", "model": ...}`` with canonical `MertonModel` JSON, or
        ``{"kind": "equity", "equity_value", "equity_vol", "debt_barrier", "risk_free_rate", "payout_rate", "maturity", "controls"}`` in the
        firm's monetary unit, decimals and years), ``horizons`` (years, finite
        and positive, in display order), ``maturity`` (CDS and implied-equity
        years), ``cds_intervals`` (positive count), ``survival_basis`` (proxy law)
        and ``recovery`` (decimal fraction of par).

    Returns
    -------
    MertonReport
        The full report; a measure rejected for this model reads as ``None``.

    Raises
    ------
    ValueError
        If the request is malformed or has an unknown field, a horizon is
        non-finite or not positive, or the equity calibration rejects its inputs.

    Examples
    --------
    >>> from finstack_quant.models.credit import merton_report
    >>> firm = {"asset_value": 100.0, "asset_vol": 0.25, "debt_barrier": 60.0, "risk_free_rate": 0.03}
    >>> firm |= {"payout_rate": 0.0, "barrier_type": "terminal", "dynamics": "geometric_brownian"}
    >>> source = {"kind": "model", "model": firm}
    >>> report = merton_report({
    ...     "source": source,
    ...     "horizons": [1.0, 5.0],
    ...     "maturity": 5.0,
    ...     "recovery": 0.4,
    ...     "survival_basis": "terminal_proxy",
    ...     "cds_intervals": 20,
    ... })
    >>> (report.default_point, len(report.default_probabilities), report.errors)
    (None, 2, {})
    """
    ...

class MertonModel:
    """
    Merton (1974) structural credit model with optional CreditGrades calibration.

    Firm value follows geometric Brownian motion under the risk-neutral measure;
    default occurs when asset value crosses a debt barrier at horizon. Spreads
    and default probabilities are risk-neutral.

    Examples
    --------
    >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
    >>> model = MertonModel(
    ...     100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
    ... )
    >>> assert abs(model.distance_to_default(1.0) - 0.967574205256839) < 1e-12
    >>> assert abs(model.default_probability(1.0) - 0.16662853244597006) < 1e-12

    """

    def __init__(
        self,
        asset_value: float,
        asset_vol: float,
        debt_barrier: float,
        risk_free_rate: float,
        payout_rate: float,
        barrier_type: MertonBarrierType,
        dynamics: AssetDynamics,
    ) -> None:
        """
        Construct a Merton structural model from firm asset inputs.

        Parameters
        ----------
        asset_value : float
            Firm asset value (positive, finite).
        asset_vol : float
            Annualized asset volatility as a decimal (e.g. ``0.30`` for 30%).
        debt_barrier : float
            Default barrier, typically total debt face value.
        risk_free_rate : float
            Continuously compounded risk-free rate as a decimal.
        payout_rate : float
            Continuously compounded dividend rate as a decimal.
        barrier_type : MertonBarrierType
            Default monitoring rule.
        dynamics : AssetDynamics
            Asset return process.

        Raises
        ------
        ValueError
            If inputs are non-finite or out of range or the barrier and dynamics
            are incompatible. With positive CreditGrades barrier uncertainty,
            the shifted log asset-to-barrier distance must be finite and non-negative.

        Sources
        -------
        See ``docs/REFERENCES.md#merton-1974``.
        """
        ...

    @staticmethod
    def from_equity(
        equity_value: float,
        equity_vol: float,
        total_debt: float,
        risk_free_rate: float,
        payout_rate: float,
        maturity: float,
        controls: MertonEquityControls,
    ) -> tuple[MertonModel, MertonEquityDiagnostics]:
        """
        KMV calibration from observed equity value and volatility.

        Parameters
        ----------
        equity_value : float
            Observed market equity value (positive, finite).
        equity_vol : float
            Equity volatility as a decimal.
        total_debt : float
            Face value of debt used as the default barrier.
        risk_free_rate : float
            Continuously compounded risk-free rate as a decimal.
        payout_rate : float
            Continuous dividend / payout yield on assets as a decimal.
        maturity : float
            Calibration horizon in years.
        controls : MertonEquityControls
            Positive max_iterations and finite nonnegative value_rel_tol and vol_rel_tol.

        Returns
        -------
        tuple[MertonModel, MertonEquityDiagnostics]
            Calibrated model and diagnostics. Iteration count and relative errors in equity value and volatility.

        Raises
        ------
        ValueError
            If the inputs are invalid.
        RuntimeError
            If the represented model cannot meet the requested error limits.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> model, diagnostics = MertonModel.from_equity(
        ...     25.0, 0.30, 80.0, 0.05, 0.0, 1.0, {"max_iterations": 100, "value_rel_tol": 1e-11, "vol_rel_tol": 1e-11}
        ... )
        >>> # QuantLib call value and delta inversion, allowing for calibration convergence.
        >>> assert abs(model.asset_value - 101.09825609377032) < 1e-6
        >>> assert abs(model.asset_vol - 0.07418935937314378) < 1e-9

        """
        ...

    @staticmethod
    def from_cds_proxy_spread(fit: CdsProxyFit) -> tuple[MertonModel, float]:
        """
        Fit terminal GBM volatility to a time-only CDS proxy in a selected bracket.

        Parameters
        ----------
        fit : CdsProxyFit
            Positive ``quote_bp`` and absolute ``quote_tolerance_bp`` in basis points,
            decimal ``recovery`` in [0,1), positive ``debt_barrier`` and ``asset_value``
            in common monetary units, annual decimal continuous ``risk_free_rate``
            and ``payout_rate``, positive ACT/365F ``maturity``, positive uniform
            ``intervals``, increasing positive annual volatility ``bracket``, positive
            ``vol_tolerance`` and positive ``max_iterations``.

        Returns
        -------
        tuple[MertonModel, float]
            Fitted terminal model and signed residual in basis points. A different
            bracket can select another root.

        Raises
        ------
        ValueError
            For invalid controls, inadmissible survival, a bracket without
            opposite signs or a single exact endpoint, or missed repricing tolerance.
        RuntimeError
            If the bounded solver cannot converge.

        Examples
        --------
        >>> from finstack_quant.models.credit import MertonModel
        >>> model, residual = MertonModel.from_cds_proxy_spread({
        ...     "quote_bp": 150.0,
        ...     "quote_tolerance_bp": 1e-8,
        ...     "recovery": 0.4,
        ...     "debt_barrier": 80.0,
        ...     "asset_value": 100.0,
        ...     "risk_free_rate": 0.04,
        ...     "payout_rate": 0.0,
        ...     "maturity": 5.0,
        ...     "intervals": 20,
        ...     "bracket": [0.1, 0.3],
        ...     "vol_tolerance": 1e-13,
        ...     "max_iterations": 100,
        ... })
        >>> # Independent bisection on quarterly normal survival probabilities.
        >>> assert abs(model.asset_vol - 0.13897011452531044) < 1e-9
        >>> assert abs(model.cds_proxy_spread(5.0, 0.40, 20, "terminal_proxy") - 0.015) < 1e-10
        """
        ...

    @staticmethod
    def from_target_pd(
        asset_value: float,
        asset_vol: float,
        risk_free_rate: float,
        payout_rate: float,
        target_pd: float,
        maturity: float,
        controls: MertonPdControls,
    ) -> tuple[MertonModel, MertonPdDiagnostics]:
        """
        Calibrate the debt barrier to match a target cumulative default probability.

        A physical calibration uses the supplied asset drift in the inversion and
        preserves the model's risk-free rate for risk-neutral pricing.

        Parameters
        ----------
        asset_value : float
            Current firm asset value, strictly positive.
        asset_vol : float
            Annualized asset volatility as a decimal, strictly positive. A
            zero-volatility firm has a degenerate step-function default
            probability that cannot hit an interior target.
        risk_free_rate : float
            Continuously compounded risk-free rate as a decimal.
        payout_rate : float
            Continuous payout rate on assets as a decimal. It enters the
            calibration drift and is carried on the returned model, so omitting
            it shifts the barrier whenever the model is later evaluated with a
            non-zero payout.
        target_pd : float
            Target cumulative default probability in ``(0, 1)``.
        maturity : float
            Calibration horizon in years, strictly positive.
        controls : MertonPdControls
            A measure of "risk_neutral" or {"physical": {"asset_drift": mu}} with annual decimal total return mu and a finite nonnegative log_tail_tolerance.

        Returns
        -------
        tuple[MertonModel, MertonPdDiagnostics]
            Calibrated model and diagnostics. Selected measure and absolute error in log PD or log survival on the smaller tail.

        Raises
        ------
        ValueError
            If the inputs are invalid.
        RuntimeError
            If the represented model cannot meet the requested error limits.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> model, diagnostics = MertonModel.from_target_pd(
        ...     100.0, 0.25, 0.05, 0.0, 0.05, 1.0, {"measure": "risk_neutral", "log_tail_tolerance": 1e-11}
        ... )
        >>> assert abs(model.default_probability(1.0) - 0.05) < 1e-10

        """
        ...

    @staticmethod
    def kmv_default_point(short_term_debt: float, long_term_debt: float) -> float:
        """
        Compute the Moody's KMV default point.

        The KMV framework does not use total liabilities as the default
        barrier. Firms empirically default when asset value falls to roughly
        current liabilities plus half of long-term liabilities, because
        long-dated debt does not have to be repaid immediately. Feed the result
        in as the debt barrier when building a model for KMV/EDF work.

        Parameters
        ----------
        short_term_debt : float
            Book value of debt and other liabilities due within one year, in
            the issuer's reporting currency. Must be finite and non-negative.
        long_term_debt : float
            Book value of debt maturing beyond one year, in the same currency.
            Must be finite and non-negative; exactly half of it enters the
            default point.

        Returns
        -------
        float
            ``short_term_debt + 0.5 * long_term_debt``, in the same currency as
            the inputs.

        Raises
        ------
        ValueError
            If either input is negative or non-finite, or if the resulting
            default point is zero.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> MertonModel.kmv_default_point(40.0, 120.0)
        100.0

        """
        ...

    @staticmethod
    def credit_grades(
        equity_value: float,
        equity_vol: float,
        total_debt: float,
        risk_free_rate: float,
        barrier_uncertainty: float,
        mean_recovery: float,
    ) -> MertonModel:
        """
        Build a CreditGrades-style model calibrated from equity inputs.

        Uses current equity value plus the default barrier for firm asset
        value. Scales equity volatility by equity divided by firm asset value.

        Parameters
        ----------
        equity_value : float
            Market equity value (positive, finite).
        equity_vol : float
            Finite positive annualized equity volatility as a decimal.
        total_debt : float
            Finite positive total debt face on the same monetary basis as equity.
        risk_free_rate : float
            Continuously compounded risk-free rate as a decimal; not used by the driftless PD law.
        barrier_uncertainty : float
            Finite non-negative log-barrier standard deviation. Positive
            dispersion introduces an origin default mass.
        mean_recovery : float
            Barrier mean recovery in ``(0, 1]``. The barrier is total debt
            times this fraction; priced obligations specify recovery separately.

        Returns
        -------
        MertonModel
            Calibrated structural model.

        Raises
        ------
        ValueError
            If inputs are non-finite or violate model constraints.
        RuntimeError
            If the resulting asset volatility is unrepresentable.

        Sources
        -------
        See ``docs/REFERENCES.md#merton-1974`` and ``docs/REFERENCES.md#o-kane-2008``.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> model = MertonModel.credit_grades(100.0, 0.3, 80.0, 0.05, 0.3, 0.4)
        >>> assert abs(model.default_probability(1.0) - 0.00013008714735305226) < 1e-12

        """
        ...

    @staticmethod
    def from_json(json: str) -> MertonModel:
        """
        Deserialize a structural credit model from JSON.

        Parameters
        ----------
        json : str
            Canonical JSON payload for ``MertonModel``.

        Returns
        -------
        MertonModel
            Parsed model instance.

        Raises
        ------
        ValueError
            If JSON is malformed or fails validation.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> model = MertonModel(
        ...     100.0, 0.25, 80.0, 0.05, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
        ... )
        >>> assert abs(MertonModel.from_json(model.to_json()).default_probability(1.0) - 0.16662853244597006) < 1e-12

        """
        ...

    def to_json(self) -> str:
        """
        Serialize this model to pretty-printed canonical JSON.

        Returns
        -------
        str
            JSON string.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def asset_value(self) -> float:
        """
        Current firm asset value ``V_0``.

        Returns
        -------
        float
            Asset value in the issuer's reporting currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def asset_vol(self) -> float:
        """
        Annualized asset volatility ``sigma_V``.

        Returns
        -------
        float
            Volatility as a decimal (``0.25`` is 25%).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def debt_barrier(self) -> float:
        """
        Asset-value default barrier ``B`` in the Merton model.

        Returns
        -------
        float
            Barrier level, in the same currency as ``asset_value``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def risk_free_rate(self) -> float:
        """
        Continuously compounded risk-free rate ``r``.

        Returns
        -------
        float
            Rate as a decimal.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def payout_rate(self) -> float:
        """
        Continuous payout (dividend) rate ``q`` on assets.

        Returns
        -------
        float
            Payout rate as a decimal.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def barrier_type(self) -> MertonBarrierType:
        """
        Barrier monitoring convention.

        Returns
        -------
        MertonBarrierType
            Terminal or first-passage barrier specification.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def dynamics(self) -> AssetDynamics:
        """
        Asset return dynamics specification.

        Returns
        -------
        AssetDynamics
            GBM, jump-diffusion, or CreditGrades dynamics.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """Export the Merton model parameters as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-row table with the canonical model fields as columns.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pandas.DataFrame:
        """Export the Merton model parameters as a single-row pandas ``DataFrame``.

        Returns
        -------
        pandas.DataFrame
            Single-row frame with the canonical model fields as columns.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """Export the Merton model parameters as a single-row Polars ``DataFrame``.

        Returns
        -------
        polars.DataFrame
            Single-row frame with the canonical model fields as columns.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """Export the Merton model parameters as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table with the canonical model fields as columns.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be represented as a PyArrow table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
    def jump_truncation(self, horizon: float) -> tuple[int, float] | None:
        """Return the retained count and natural log omitted jump probability.

        Parameters
        ----------
        horizon : float
            Nonnegative model horizon in years.

        Returns
        -------
        tuple[int, float] or None
            Count and log mass, or None without active jumps or at time zero.

        Raises
        ------
        ValueError
            For invalid time, unrepresentable intensity or insufficient term budget.
        RuntimeError
            If the Poisson probability cannot be resolved.
        """
        ...

    def distance_to_default(self, horizon: float) -> float:
        """
        Return risk-neutral distance to default at ``horizon`` years.

        This is the risk-neutral ``d2``, driven by the risk-free rate. It is
        not the Moody's KMV distance-to-default; use
        :meth:`distance_to_default_with_drift` with
        :meth:`kmv_default_point` for that. Only terminal GBM supports this measure.

        Parameters
        ----------
        horizon : float
            Positive finite horizon in years for terminal GBM.

        Returns
        -------
        float
            Distance-to-default statistic (standard-deviation units).

        Raises
        ------
        ValueError
            For a nonfinite horizon or an unrepresentable log drift or distance.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> model = MertonModel(
        ...     100.0, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
        ... )
        >>> assert abs(model.distance_to_default(1.0) - 0.9275742052568391) < 1e-12

        """
        ...

    def distance_to_default_with_drift(self, asset_drift: float, horizon: float) -> float:
        """
        Return physical-measure (Moody's KMV) distance to default.

        Replaces the risk-free rate with the firm's expected physical asset
        return, giving the KMV/EDF construction. Pair it with
        :meth:`kmv_default_point` to reproduce the KMV default-point
        convention when building the model.

        Parameters
        ----------
        asset_drift : float
            Expected physical total return on the firm's assets, continuously
            compounded and expressed as a decimal (``0.09`` is 9% per annum).
            The model's ``payout_rate`` is still subtracted.
        horizon : float
            Positive finite horizon in years for terminal GBM.

        Returns
        -------
        float
            Physical-measure distance-to-default (standard-deviation units).

        Raises
        ------
        ValueError
            For a nonfinite drift or horizon, an unrepresentable distance or
            compensated drift, or driftless CreditGrades dynamics.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> model = MertonModel(
        ...     100.0, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
        ... )
        >>> assert abs(model.distance_to_default_with_drift(0.09, 1.0) - 1.1275742052568392) < 1e-12
        >>> assert abs(model.distance_to_default(1.0) - 0.9275742052568391) < 1e-12

        """
        ...

    def default_probability(self, horizon: float) -> float:
        """
        Return cumulative default probability over ``horizon`` years.

        Uses the pricing (Q-measure) law or the native driftless CreditGrades
        approximation. Neither is an empirical default frequency.

        Parameters
        ----------
        horizon : float
            Finite nonnegative model years. Zero tests initial touch or breach
            except for CreditGrades, which retains its native origin mass.

        Returns
        -------
        float
            Default probability in ``[0, 1]``.

        Raises
        ------
        ValueError
            If a horizon is non-finite (or negative for CreditGrades), a Gaussian variate
            is undefined, the log drift is unrepresentable or the active jump mixture
            exceeds the requested term budget.
        RuntimeError
            If the structural model cannot resolve a finite probability.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> model = MertonModel(
        ...     100.0, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
        ... )
        >>> assert abs(model.default_probability(1.0) - 0.17681424160118214) < 1e-12

        """
        ...

    def default_probabilities(self, horizons: list[float]) -> LabeledSeries:
        """
        Cumulative default probabilities over several horizons.

        Each horizon follows :meth:`default_probability`, including the
        origin rule for CreditGrades.

        Parameters
        ----------
        horizons : list[float]
            Horizons in years.

        Returns
        -------
        LabeledSeries
            Series named ``default_probability`` indexed by ``horizon`` labels
            (``str(horizon)``), in input order.

        Raises
        ------
        ValueError
            If a horizon is non-finite (or negative for CreditGrades), a
            Gaussian variate is undefined or the log drift is unrepresentable.
        RuntimeError
            If the structural model cannot resolve a finite probability.
        """
        ...

    def default_probability_with_drift(self, asset_drift: float, horizon: float) -> float:
        """
        Return the physical-measure model default probability.

        Identical dispatch to :meth:`default_probability`, with the firm's
        expected physical asset return substituted for the risk-free rate.
        For jumps, supply physical jump parameters at construction.
        Moody's published EDF applies a further proprietary empirical mapping
        from distance-to-default to observed default frequency, which is not
        reproduced here.

        Parameters
        ----------
        asset_drift : float
            Expected physical total return on the firm's assets, continuously
            compounded and expressed as a decimal (``0.09`` is 9% per annum).
        horizon : float
            Nonnegative finite model years. Zero tests the initial barrier.

        Returns
        -------
        float
            Physical-measure default probability in ``[0, 1]``.

        Raises
        ------
        ValueError
            If drift or horizon is non-finite, a Gaussian variate is undefined,
            the active jump mixture exceeds the requested term budget or the model uses
            driftless CreditGrades dynamics.
        RuntimeError
            If the structural model cannot resolve a finite probability.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> model = MertonModel(
        ...     100.0, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
        ... )
        >>> assert abs(model.default_probability_with_drift(0.11, 5.0) - 0.1348979425035056) < 1e-12
        >>> assert abs(model.default_probability(5.0) - 0.31652666126117135) < 1e-12

        """
        ...

    def implied_spread(self, horizon: float, recovery: float) -> float:
        """
        Return the zero-coupon bond credit spread with exogenous recovery.

        This is the continuously compounded spread of a risky discount bond
        whose recovery is a fixed fraction of face value paid at maturity. It
        is neither the Merton endogenous spread (:meth:`debt_spread`) nor a CDS
        par spread proxy (:meth:`cds_proxy_spread`). CreditGrades retains its
        native cumulative default probability, including any origin mass.

        Parameters
        ----------
        horizon : float
            Bond maturity in years; must be finite and positive.
        recovery : float
            Assumed recovery rate as a decimal in ``[0, 1]`` (not basis
            points), paid at maturity and independent of the CreditGrades
            barrier mean recovery.

        Returns
        -------
        float
            Zero-coupon spread as a decimal (e.g. ``0.012`` for 120 bp).

        Raises
        ------
        ValueError
            If ``horizon`` or ``recovery`` are invalid, the price factor
            is non-positive, or the spread cannot be represented.
        RuntimeError
            If the CreditGrades probability tails cannot be resolved.

        Sources
        -------
        See ``docs/REFERENCES.md#o-kane-2008`` for CDS spread conventions.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> model = MertonModel(
        ...     100.0, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
        ... )
        >>> assert abs(model.implied_spread(5.0, 0.40) - 0.04212346579703017) < 1e-12

        """
        ...

    def debt_spread(self, horizon: float) -> float:
        """
        Return the Merton (1974) endogenous credit spread on the firm's debt.

        Recovery is endogenous: debt holders receive ``min(V_T, B)``. The
        spread uses this capped payoff relative to risk-free face value,
        retaining the complementary put loss near par. This is typically
        well below :meth:`implied_spread` at a 40% exogenous recovery.

        Parameters
        ----------
        horizon : float
            Maturity of the firm's debt in years; must be finite and positive.

        Returns
        -------
        float
            Endogenous debt spread as a decimal (e.g. ``0.004`` for 40 bp).

        Raises
        ------
        ValueError
            If ``horizon`` is not finite and positive, the barrier type is
            not terminal, or the model cannot represent terminal coordinates,
            a positive price factor or a finite spread.
        RuntimeError
            If the terminal loss or mixture cannot be resolved.

        Examples
        --------
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> model = MertonModel(
        ...     100.0, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
        ... )
        >>> # The debt spread reference uses a QuantLib put on the firm's assets.
        >>> assert abs(model.debt_spread(5.0) - 0.01831777929883718) < 1e-12
        >>> assert abs(model.implied_spread(5.0, 0.40) - 0.04212346579703017) < 1e-12

        """
        ...

    def cds_proxy_spread(self, maturity: float, recovery: float, intervals: int, survival_basis: str) -> float:
        """
        Estimate a time-only CDS spread with midpoint protection and half-period accrual on default.

        Parameters
        ----------
        maturity : float
            Positive elapsed ACT/365F years.
        recovery : float
            Obligation recovery in [0,1], independent of CreditGrades barrier recovery.
        intervals : int
            Positive number of uniform premium intervals with ACT/360 accrual.
        survival_basis : str
            Use ``terminal_proxy`` for sampled terminal probabilities, ``unconditional``
            for first passage or atom-free CreditGrades, or ``alive_conditional``
            for CreditGrades conditional on survival at the origin.

        Returns
        -------
        float
            Annual proxy spread in decimal units discounted at the flat risk-free rate.

        Raises
        ------
        ValueError
            For invalid terms, incompatible survival basis, increasing survival,
            or an unresolved spread.
        RuntimeError
            If a survival tail cannot be resolved.

        Examples
        --------
        >>> from finstack_quant.models.credit import MertonModel, MertonBarrierType, AssetDynamics
        >>> model = MertonModel(
        ...     100.0, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
        ... )
        >>> assert abs(model.cds_proxy_spread(5.0, 0.40, 20, "terminal_proxy") - 0.05141992454779549) < 1e-12
        """
        ...

    def implied_equity(self, horizon: float) -> tuple[float, float]:
        """
        Return implied equity value and equity volatility at ``horizon`` years.

        The equity claim is a European call for a terminal default barrier
        and geometric Brownian assets.

        Parameters
        ----------
        horizon : float
            Time horizon in years (positive, finite).

        Returns
        -------
        tuple[float, float]
            ``(equity_value, equity_vol)`` implied by the structural model.

        Raises
        ------
        ValueError
            When ``horizon`` is nonpositive or nonfinite, the model is not
            terminal GBM or its dynamics do not support this claim.
        RuntimeError
            If the price, delta or equity volatility cannot be resolved.
        """
        ...

    def to_hazard_curve(
        self,
        id: str,
        base_date: datetime.date,
        tenors: list[float],
        recovery: float,
        day_count: DayCount | str,
        terms: MertonHazardTerms,
    ) -> tuple[HazardCurve, float]:
        """
        Bootstrap a piecewise-constant hazard curve from structural default probabilities.

        Uses the risk-neutral survival law, or the native driftless law for
        CreditGrades. The unconditional curve cannot carry a default atom at
        the origin.

        Parameters
        ----------
        id : str
            Curve identifier, used as the lookup key in a market context.
        base_date : datetime.date
            Valuation date the curve's year fractions are measured from.
        tenors : list[float]
            Non-empty grid of positive, finite, distinct tenors in years.
            Supply all tenors in strictly increasing order.
        recovery : float
            Obligation recovery as a decimal in ``[0, 1]``, independent of
            the CreditGrades barrier mean recovery.
        day_count : DayCount | str
            Source clock used to map dates to model years, e.g. "act_365f".
        terms : MertonHazardTerms
            Required ``survival_basis`` as in ``cds_proxy_spread`` and
            ``calendar_id`` when the source clock requires a registered calendar.

        Returns
        -------
        tuple[HazardCurve, float]
            Piecewise-constant hazard curve and raw origin default probability.

        Raises
        ------
        ValueError
            If the tenors or day-count convention are invalid, recovery is out
            of range, the selected survival basis is incompatible, or the required
            survival curve is inadmissible.
        RuntimeError
            If a required CreditGrades survival tail cannot be resolved.
        """
        ...

    def simulate_paths(
        self,
        num_paths: int,
        num_steps: int,
        horizon: float,
        seed: int,
        stream: int,
        antithetic: bool,
    ) -> SimulatedPaths:
        """
        Simulate asset value paths using Monte Carlo.

        Parameters
        ----------
        num_paths : int
            Positive physical path count.
        num_steps : int
            Number of time steps per path (must be >= 1).
        horizon : float
            Simulation horizon in years (must be > 0).
        seed : int
            Unsigned 64-bit seed for the Rust PCG64 generator. Replay requires
            the same model, arguments, generator and numerical build. Zero
            intensity or identically zero log jumps consume no jump draws.
        stream : int
            Unsigned 64-bit PCG stream identifier.
        antithetic : bool
            Pair successive paths using negated normals and reflected count
            uniforms. Requires an even path count.

        Returns
        -------
        SimulatedPaths
            Time grid and simulated asset paths.

        Raises
        ------
        ValueError
            If the step count or horizon is nonpositive, the horizon is nonfinite,
            the time knots do not strictly increase, workspace exceeds 512,000,000
            bytes, or the log drift or positive path values are unrepresentable.
        RuntimeError
            If the Poisson jump count cannot be resolved.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Reconstruct this value for ``pickle`` through its canonical JSON form.

        Returns
        -------
        tuple[Any, tuple[str]]
            The bound ``from_json`` reconstruction callable and its JSON payload.

        Raises
        ------
        ValueError
            If serialization fails or the JSON payload cannot reconstruct the
            stored value, including non-finite floats unsupported by its schema.
        """
        ...
