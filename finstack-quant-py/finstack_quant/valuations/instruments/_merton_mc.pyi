"""Stub declarations mirroring ``finstack-quant-py/src/bindings/valuations/instruments/merton_mc.rs``."""

from __future__ import annotations

from finstack_quant.models.capture import PricingCapture

from typing import Any, Literal
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.models.credit import (
    AssetDynamics,
    DynamicRecoverySpec,
    EndogenousHazardSpec,
    MertonBarrierType,
    MertonModel,
    ToggleExerciseModel,
)

class BarrierCrossing(_FactoryOnly):
    """
    Barrier-crossing detection policy for first-passage default simulation.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import BarrierCrossing
    >>> BarrierCrossing.BROWNIAN_BRIDGE.to_json()
    '"brownian_bridge"'
    """

    DISCRETE: BarrierCrossing
    """Discrete monitoring at simulation grid points."""
    BROWNIAN_BRIDGE: BarrierCrossing
    """Brownian-bridge correction for continuous monitoring between grid points."""

    @staticmethod
    def from_json(json: str) -> BarrierCrossing:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON-encoded barrier-crossing policy.

        Returns
        -------
        BarrierCrossing
            The decoded policy.

        Raises
        ------
        ValueError
            If ``json`` is not valid JSON for a barrier-crossing policy.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import BarrierCrossing
        >>> BarrierCrossing.from_json('"discrete"').to_json()
        '"discrete"'
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON.

        Returns
        -------
        str
            JSON-encoded barrier-crossing policy.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __repr__(self) -> str:
        """Return a Python-style constructor form of this value.

        Returns
        -------
        str
            ``BarrierCrossing.BROWNIAN_BRIDGE`` text.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[()]]:
        """Support ``pickle`` through the variant factory method.

        Returns
        -------
        tuple[Any, tuple[()]]
            Reconstruction callable and empty argument tuple.
        """
        ...

class MertonMcCalibrationSpec:
    """
    Market calibration of a Merton Monte Carlo configuration.

    Set on a configuration with :meth:`MertonMcConfig.calibration`. The
    ``merton_mc`` pricing model (``price_instrument(bond, ..., model="merton_mc")`` with
    the configuration in the bond's
    ``bond.merton_mc_config``) first
    solves ``parameter`` by low-path bisection so the cash base-case price
    matches ``target``, then re-prices with full paths and reports the solved
    value as the ``calibrated_debt_barrier`` / ``calibrated_asset_vol``
    measures. ``Bond.price_merton_mc`` prices the configuration as given and
    does not calibrate.

    Parameters
    ----------
    target : dict[str, float]
        Market quote to match, as a ``BondQuoteInput`` dict
        with one key: ``clean_price_pct`` (percent of par),
        ``dirty_price_currency``, ``ytm``, ``ytw``, ``z_spread``,
        ``discount_margin``, ``oas``, ``asw_market`` ... Spreads and
        yields are decimals (``0.02`` = 200bp).
    parameter : {"debt_barrier", "asset_vol"}
        Structural parameter solved for.
    low_paths : int
        Independent MC estimators per calibration iteration.
    max_iterations : int
        Maximum bisection iterations.
    tolerance_pv : float
        Absolute tolerance on the PV residual in currency units at the
        valuation date.
    bracket : tuple[float, float], optional
        ``(low, high)`` search bracket for ``parameter``; ``None``
        auto-brackets from the parameter type.
    seed : int, optional
        Seed override for the calibration run; ``None`` uses the pricing
        seed.

    Raises
    ------
    ValueError
        If ``target`` is not a ``BondQuoteInput`` or ``parameter`` is not
        ``"debt_barrier"`` or ``"asset_vol"``.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import MertonMcCalibrationSpec
    >>> spec = MertonMcCalibrationSpec({"z_spread": 0.03}, "asset_vol", 500, 40, 1e-4)
    >>> spec.parameter, spec.low_paths, spec.max_iterations, spec.target
    ('asset_vol', 500, 40, {'z_spread': 0.03})
    """

    def __init__(
        self,
        target: dict[str, float],
        parameter: Literal["debt_barrier", "asset_vol"],
        low_paths: int,
        max_iterations: int,
        tolerance_pv: float,
        bracket: tuple[float, float] | None = None,
        seed: int | None = None,
    ) -> None:
        """
        Create a calibration specification with explicit solver controls.

        Parameters
        ----------
        target : dict[str, float]
            Market quote to match, as a ``BondQuoteInput`` dict
            with one key: ``clean_price_pct`` (percent of par),
            ``dirty_price_currency``, ``ytm``, ``ytw``, ``z_spread``,
            ``discount_margin``, ``oas``, ``asw_par``, ``asw_market`` ... Spreads and
            yields are decimals (``0.02`` = 200bp).
        parameter : {"debt_barrier", "asset_vol"}
            Structural parameter solved for.
        low_paths : int
            Independent MC estimators per calibration iteration.
        max_iterations : int
            Maximum bisection iterations.
        tolerance_pv : float
            Absolute tolerance on the PV residual in currency units at the
            valuation date.
        bracket : tuple[float, float], optional
            ``(low, high)`` search bracket for ``parameter``; ``None``
            auto-brackets from the parameter type.
        seed : int, optional
            Seed override for the calibration run; ``None`` uses the pricing
            seed.

        Raises
        ------
        ValueError
            If ``target`` is not a ``BondQuoteInput`` or ``parameter`` is not
            ``"debt_barrier"`` or ``"asset_vol"``.
        """
        ...

    @property
    def target(self) -> dict[str, float]:
        """
        Market quote to match as its ``BondQuoteInput`` dict.

        Returns
        -------
        dict[str, float]
            One-key dict such as ``{"z_spread": 0.03}``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def parameter(self) -> str:
        """
        Structural parameter solved for.

        Returns
        -------
        str
            ``"debt_barrier"`` or ``"asset_vol"``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def low_paths(self) -> int:
        """
        Independent MC estimators per calibration iteration.

        Returns
        -------
        int
            The estimator count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def max_iterations(self) -> int:
        """
        Maximum bisection iterations.

        Returns
        -------
        int
            The iteration cap.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tolerance_pv(self) -> float:
        """
        Absolute tolerance on the PV residual.

        Returns
        -------
        float
            Tolerance in currency units at the valuation date.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def bracket(self) -> tuple[float, float] | None:
        """
        Search bracket for the calibrated parameter.

        Returns
        -------
        tuple[float, float] | None
            ``(low, high)``, or ``None`` to auto-bracket.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def seed(self) -> int | None:
        """
        Seed override for the calibration run.

        Returns
        -------
        int | None
            The seed, or ``None`` to use the pricing seed.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @staticmethod
    def from_json(json: str) -> MertonMcCalibrationSpec:
        """
        Deserialize from the JSON produced by ``to_json``.

        Parameters
        ----------
        json : str
            JSON-encoded ``MertonMcCalibrationSpec`` (the shape ``to_json`` writes).

        Returns
        -------
        MertonMcCalibrationSpec
            The decoded value.

        Raises
        ------
        ValueError
            If ``json`` is malformed or carries unknown fields.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import MertonMcCalibrationSpec
        >>> try:
        ...     MertonMcCalibrationSpec.from_json("{}")
        ... except ValueError:
        ...     print("rejected")
        rejected
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the JSON shape ``from_json`` accepts.

        Returns
        -------
        str
            JSON-encoded ``MertonMcCalibrationSpec``.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """
        Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            ``(MertonMcCalibrationSpec.from_json, (json,))``.

        Raises
        ------
        ValueError
            If serialization fails.
        """
        ...

    def __repr__(self) -> str:
        """
        Return ``repr(self)``.

        Returns
        -------
        str
            A one-line summary of the value.
        """
        ...

class MertonMcConfig:
    """
    Configuration for Merton Monte Carlo PIK bond pricing.

    Carries the structural model, PIK schedule, recovery and time grid. The
    independent-estimator count, antithetic flag and seed label come from the
    bond's ``instrument_pricing_overrides.model_config`` (``mc_paths``,
    ``mc_antithetic``, ``mc_seed_scenario``).

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import MertonMcConfig, PikMode, PikSchedule
    >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
    >>> config = MertonMcConfig(
    ...     MertonModel(100.0, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()),
    ...     0.40,
    ...     24,
    ... )
    >>> isinstance(config.pik_schedule(PikSchedule.uniform(PikMode.cash())), MertonMcConfig)
    True
    """

    def __init__(self, merton: MertonModel, recovery_rate: float, steps_per_year: int) -> None:
        """
        Create a configuration with explicit structural, recovery, and time-grid controls.

        Parameters
        ----------
        merton : MertonModel
            Structural credit model driving asset dynamics and default.
        recovery_rate : float
            Required recovery on default as a decimal fraction in ``[0, 1]``.
        steps_per_year : int
            Strictly positive simulation grid density (time steps per ACT/365F year).

        Raises
        ------
        ValueError
            If ``recovery_rate`` is non-finite or outside ``[0, 1]``, or if
            ``steps_per_year`` is zero.
        """
        ...

    def pik_schedule(self, s: PikSchedule) -> MertonMcConfig:
        """
        Set the payment-in-kind schedule for the Merton MC config.

        Parameters
        ----------
        s : PikSchedule
            PIK schedule applied across coupon dates.

        Returns
        -------
        MertonMcConfig
            Updated configuration (fluent).

        Notes
        -----
        This method does not raise for a typed schedule.
        """
        ...

    def benchmark_pik_schedule(self, schedule: PikSchedule) -> MertonMcConfig:
        """
        Elect the no-default benchmark for toggle coupon dates.

        Parameters
        ----------
        schedule : PikSchedule
            Choose cash or PIK uniformly or in strictly increasing steps
            beginning at model year zero. Fixed coupons keep their own terms.

        Returns
        -------
        MertonMcConfig
            A copy with the benchmark set. Simulation elections are unchanged.

        Raises
        ------
        ValueError
            If the schedule contains a split or toggle, starts after or
            before zero, or has unordered or non-finite times.
        """
        ...

    def steps_per_year(self, n: int) -> MertonMcConfig:
        """
        Set simulation grid density.

        Parameters
        ----------
        n : int
            Time steps per year.

        Returns
        -------
        MertonMcConfig
            Updated configuration (fluent).

        Notes
        -----
        This method does not raise; it returns the same instance for chaining.
        """
        ...

    def barrier_crossing(self, p: BarrierCrossing) -> MertonMcConfig:
        """
        Set barrier-crossing policy for first-passage monitoring.

        Parameters
        ----------
        p : BarrierCrossing
            Discrete or Brownian-bridge policy.

        Returns
        -------
        MertonMcConfig
            Updated configuration (fluent).

        Notes
        -----
        This method does not raise; it returns the same instance for chaining.
        """
        ...

    def recovery_rate(self, r: float) -> MertonMcConfig:
        """
        Set flat recovery used when no dynamic recovery model is configured.

        Parameters
        ----------
        r : float
            Recovery rate as a decimal in ``[0, 1]``.

        Returns
        -------
        MertonMcConfig
            Updated configuration (fluent).

        Notes
        -----
        This method does not raise; it returns the same instance for chaining.
        """
        ...

    def endogenous_hazard(self, h: EndogenousHazardSpec) -> MertonMcConfig:
        """
        Set an endogenous hazard model.

        Parameters
        ----------
        h : EndogenousHazardSpec
            Endogenous hazard specification.

        Returns
        -------
        MertonMcConfig
            Updated configuration (fluent).

        Notes
        -----
        This method does not raise; it returns the same instance for chaining.
        """
        ...

    def dynamic_recovery(self, r: DynamicRecoverySpec) -> MertonMcConfig:
        """
        Set a dynamic recovery model.

        Parameters
        ----------
        r : DynamicRecoverySpec
            Dynamic recovery specification.

        Returns
        -------
        MertonMcConfig
            Updated configuration (fluent).

        Notes
        -----
        This method does not raise; it returns the same instance for chaining.
        """
        ...

    def toggle_model(self, t: ToggleExerciseModel) -> MertonMcConfig:
        """
        Set toggle exercise model for PIK/cash decisions.

        Parameters
        ----------
        t : ToggleExerciseModel
            Toggle exercise model.

        Returns
        -------
        MertonMcConfig
            Updated configuration (fluent).

        Notes
        -----
        This method does not raise; it returns the same instance for chaining.
        """
        ...

    def calibration(self, spec: MertonMcCalibrationSpec) -> MertonMcConfig:
        """
        Set the market-calibration specification.

        Honoured by the ``merton_mc`` pricing model (``price_instrument(bond, ...,
        model="merton_mc")`` with this configuration in the bond's
        ``bond.merton_mc_config``), which
        solves the structural parameter to the target quote before the
        full-path price. ``Bond.price_merton_mc`` prices the configuration as
        given and does not calibrate.

        Parameters
        ----------
        spec : MertonMcCalibrationSpec
            Calibration target, solved parameter and solver settings.

        Returns
        -------
        MertonMcConfig
            A new configuration; the receiver is unchanged.

        Notes
        -----
        This method does not raise; it returns a new configuration.
        """
        ...

    def calibration_validation_tolerance_pv(self, tolerance_pv: float) -> MertonMcConfig:
        """
        Set the explicit absolute PV tolerance for out-of-sample cash validation after calibration.

        Parameters
        ----------
        tolerance_pv : float
            Finite strictly positive absolute PV tolerance in native bond currency.

        Returns
        -------
        MertonMcConfig
            A new configuration; the receiver is unchanged.

        Raises
        ------
        ValueError
            If ``tolerance_pv`` is non-finite or non-positive.
        """
        ...

    def effective_spread_bracket(self, lo: float, hi: float) -> MertonMcConfig:
        """
        Set the explicit decimal spread bracket ``(lo, hi)`` required to solve ``effective_spread_bp``.

        Parameters
        ----------
        lo : float
            Finite lower decimal spread bound (for example ``-0.10`` for -1000 bp).
        hi : float
            Finite upper decimal spread bound strictly greater than ``lo``
            (for example ``1.00`` for +10000 bp).

        Returns
        -------
        MertonMcConfig
            A new configuration; the receiver is unchanged.

        Raises
        ------
        ValueError
            If either bound is non-finite or ``lo >= hi``.
        """
        ...

    def cashflow_dfs(self, dfs: list[tuple[float, float]]) -> MertonMcConfig:
        """
        Set term-structure discount factors for cashflow discounting.

        Cashflows are then discounted by log-linear interpolation of these
        factors. The Merton model's own risk-free rate drives the
        risk-neutral asset drift. The ``merton_mc`` pricing model
        fills them from the discount curve when they are not set.

        Parameters
        ----------
        dfs : list[tuple[float, float]]
            ``(year_fraction, discount_factor)`` pairs sorted by time, with
            year fractions measured from the valuation date.

        Returns
        -------
        MertonMcConfig
            A new configuration; the receiver is unchanged.

        Raises
        ------
        TypeError
            If ``dfs`` is not a sequence of float pairs.
        """
        ...

    @staticmethod
    def from_json(json: str) -> MertonMcConfig:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON-encoded configuration.

        Returns
        -------
        MertonMcConfig
            The decoded configuration.

        Raises
        ------
        ValueError
            If ``json`` is not valid JSON for a Merton MC configuration or
            the recovery rate lies outside the decimal fraction range ``[0, 1]``.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import MertonMcConfig
        >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
        >>> config = MertonMcConfig(
        ...     MertonModel(
        ...         100.0, 0.25, 80.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
        ...     ),
        ...     0.40,
        ...     24,
        ... )
        >>> MertonMcConfig.from_json(config.to_json()).to_json() == config.to_json()
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON.

        Returns
        -------
        str
            JSON-encoded configuration.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __repr__(self) -> str:
        """Return a Python-style constructor form of this value.

        Returns
        -------
        str
            ``MertonMcConfig(steps_per_year=12, barrier_crossing=..., recovery_rate=0.4, ...)`` text.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...

class MertonMcResult(_FactoryOnly):
    """
    Result from Merton Monte Carlo PIK bond pricing.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.dates import StubKind
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.core.types import Rate
    >>> from finstack_quant.valuations.instruments import (
    ...     BarrierCrossing,
    ...     Bond,
    ...     MertonMcConfig,
    ...     PikMode,
    ...     PikSchedule,
    ... )
    >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
    >>> config = (
    ...     MertonMcConfig(
    ...         MertonModel(
    ...             100.0, 0.25, 60.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
    ...         ),
    ...         0.40,
    ...         12,
    ...     )
    ...     .pik_schedule(PikSchedule.uniform(PikMode.pik()))
    ...     .barrier_crossing(BarrierCrossing.DISCRETE)
    ... )
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("PIK-1")
    ...     .notional(Money(100.0, Currency("USD")))
    ...     .issue_date(datetime.date(2024, 1, 15))
    ...     .maturity(datetime.date(2029, 1, 15))
    ...     .discount_curve_id("USD-OIS")
    ...     .instrument_pricing_overrides({
    ...         "model_config": {"mc_paths": 64, "mc_antithetic": True, "mc_seed_scenario": "base"}
    ...     })
    ...     .build()
    ... )
    >>> bond.price_merton_mc(config, 0.04, datetime.date(2024, 1, 15)).dirty_price_pct > 0.0
    True
    """

    @staticmethod
    def from_json(json: str) -> MertonMcResult:
        """Restore a Merton bond Monte Carlo valuation from its canonical JSON.

        Parameters
        ----------
        json : str
            Canonical JSON document produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        MertonMcResult
            The restored value with its original fields and units.

        Raises
        ------
        ValueError
            If the document is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import MertonMcResult
        >>> MertonMcResult.from_json("{}")
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def to_json(self) -> str:
        """Serialize a Merton bond Monte Carlo valuation to its canonical JSON document.

        Returns
        -------
        str
            Compact JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Supply the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and the encoded arguments it accepts.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    @property
    def capture(self) -> PricingCapture | None:
        """Inspect asset, debt and default-barrier trajectories.

        Returns
        -------
        PricingCapture | None
            Selected paths with dirty PVs in bond currency, or None when disabled.
            The quoted clean and dirty prices on the result are percentages of par.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def clean_price_pct(self) -> float | None:
        """
        Clean price as a percentage of par when a qualified same-day settlement quote bridge applies.

        Returns
        -------
        float | None
            :attr:`dirty_price_pct` less accrued interest at ``as_of`` when
            ``settlement_date == as_of``, or ``None`` when valuing a holder
            claim without a qualified settlement clean/accrued bridge.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def dirty_price_pct(self) -> float:
        """
        Dirty price as a percentage of par.

        Returns
        -------
        float
            Mean discounted path value divided by notional, times 100, at the
            valuation date. The simulation pays every remaining coupon in full,
            so this includes accrued interest; :attr:`clean_price_pct` removes it.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expected_loss(self) -> float | None:
        """
        Expected loss as a fraction of PIK-aware risk-free PV.

        Returns
        -------
        float or None
            ``1 - mean_mc_pv / risk_free_pv``, so ``0.03`` is a 3% credit
            haircut. The benchmark PV accretes notional under the configured
            PIK schedule, and the value turns negative when the simulated PV
            exceeds that benchmark. Returns ``None`` without a positive
            no-default PV or explicit benchmark elections for toggle dates.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def path_pv_dispersion_fraction(self) -> float:
        """
        Sample dispersion of individual path present values relative to face.

        Returns
        -------
        float
            Sample standard deviation across all physical legs divided by
            initial face. A value of ``0.05`` means 5% of face. Each member
            of an antithetic pair contributes a separate observation.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expected_shortfall_95(self) -> float | None:
        """
        Mean signed benchmark loss over exactly the worst 5% of path mass.

        Returns
        -------
        float or None
            Average ``(benchmark_pv - path_pv) / initial_face`` on the
            worst physical legs, weighting the boundary leg fractionally.
            Negative values denote gains. Returns ``None`` without a positive
            no-default PV or explicit benchmark elections for toggle dates.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def average_pik_fraction(self) -> float:
        """
        Average PIK fraction across coupon dates and paths.

        Returns
        -------
        float
            PIK elections divided by simulated coupon periods, in ``[0, 1]``.
            Counts whole elections, so a 50/50 split coupon still registers as
            one election. Identical to
            ``path_statistics.pik_exercise_rate``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def effective_spread_bp(self) -> float | None:
        """
        Effective spread in basis points versus risk-free PV.

        Returns
        -------
        float or None
            Constant spread ``s``, on the bond's ``quote_compounding``, that
            makes ``risk_free_pv`` equal the mean simulated PV when it is added
            to each payment's zero rate. Solved on whichever discount basis
            priced the bond, so curve shape stays out of the spread. Returns ``None`` when
            the no-default benchmark is unavailable.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def path_statistics(self) -> PathStatistics:
        """
        Path-level simulation statistics.

        Returns
        -------
        PathStatistics
            Default frequency, timing, recovery, and PIK-election diagnostics
            for the same run that produced these prices.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def num_paths(self) -> int:
        """
        Number of independent Monte Carlo estimators used.

        Returns
        -------
        int
            The resolved ``model_config.mc_paths`` count. With antithetic
            sampling each estimator simulates a mirrored pair, so twice as many
            paths are simulated.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def num_simulated_paths(self) -> int:
        """Read the number of physical trajectories priced.

        Returns
        -------
        int
            Full population before capture sampling, counting both legs of each antithetic pair.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def standard_error(self) -> float:
        """
        Standard error of the clean price (percentage of par).

        Returns
        -------
        float
            Sampling error of :attr:`clean_price_pct` in the same
            percent-of-par units, so 1.96 of these brackets a 95% interval
            either side of the price. With antithetic variates the estimate
            comes from pair averages, which keeps the negatively correlated
            legs from understating it.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the headline results as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Columns ``clean_price_pct``, ``dirty_price_pct``, ``expected_loss``,
            ``path_pv_dispersion_fraction``, ``expected_shortfall_95``,
            ``average_pik_fraction``, ``effective_spread_bp``, ``num_paths``,
            ``num_simulated_paths``, ``standard_error``, ``default_rate``, ``avg_default_time``,
            ``avg_terminal_notional``, ``avg_recovery_rate`` and
            ``pik_exercise_rate``.

        Raises
        ------
        ValueError
            If the result cannot be serialized into an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the headline results as a single-row pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            Columns ``clean_price_pct``, ``dirty_price_pct``, ``expected_loss``,
            ``path_pv_dispersion_fraction``, ``expected_shortfall_95``,
            ``average_pik_fraction``, ``effective_spread_bp``, ``num_paths``,
            ``num_simulated_paths``, ``standard_error``, ``default_rate``, ``avg_default_time``,
            ``avg_terminal_notional``, ``avg_recovery_rate`` and
            ``pik_exercise_rate``.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be serialized into a table.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the headline results as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One-row DataFrame with the columns documented on :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be serialized into a table.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the headline results as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One-row table with the columns documented on :meth:`to_arrow`.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the result cannot be serialized into a table.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...

class PathStatistics(_FactoryOnly):
    """
    Path-level statistics from a Merton Monte Carlo simulation.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.currency import Currency
    >>> from finstack_quant.core.dates import StubKind
    >>> from finstack_quant.core.money import Money
    >>> from finstack_quant.core.types import Rate
    >>> from finstack_quant.valuations.instruments import (
    ...     BarrierCrossing,
    ...     Bond,
    ...     MertonMcConfig,
    ...     PikMode,
    ...     PikSchedule,
    ... )
    >>> from finstack_quant.models.credit import AssetDynamics, MertonBarrierType, MertonModel
    >>> config = (
    ...     MertonMcConfig(
    ...         MertonModel(
    ...             100.0, 0.25, 60.0, 0.04, 0.0, MertonBarrierType.terminal(), AssetDynamics.geometric_brownian()
    ...         ),
    ...         0.40,
    ...         12,
    ...     )
    ...     .pik_schedule(PikSchedule.uniform(PikMode.pik()))
    ...     .barrier_crossing(BarrierCrossing.DISCRETE)
    ... )
    >>> bond = (
    ...     Bond
    ...     .example()
    ...     .to_builder()
    ...     .id("PIK-1")
    ...     .notional(Money(100.0, Currency("USD")))
    ...     .issue_date(datetime.date(2024, 1, 15))
    ...     .maturity(datetime.date(2029, 1, 15))
    ...     .discount_curve_id("USD-OIS")
    ...     .instrument_pricing_overrides({
    ...         "model_config": {"mc_paths": 64, "mc_antithetic": True, "mc_seed_scenario": "base"}
    ...     })
    ...     .build()
    ... )
    >>> 0.0 <= bond.price_merton_mc(config, 0.04, datetime.date(2024, 1, 15)).path_statistics.default_rate <= 1.0
    True
    """

    @staticmethod
    def from_json(json: str) -> PathStatistics:
        """Restore Merton bond Monte Carlo diagnostics from its canonical JSON.

        Parameters
        ----------
        json : str
            Canonical JSON document produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        PathStatistics
            The restored value with its original fields and units.

        Raises
        ------
        ValueError
            If the document is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import PathStatistics
        >>> PathStatistics.from_json(
        ...     '{"default_rate":0.01,"defaulted_paths":10,"surviving_paths":990,'
        ...     '"avg_default_time":0.5,"avg_terminal_notional":100.0,'
        ...     '"avg_recovery_rate":0.4,"pik_exercise_rate":0.2,'
        ...     '"pik_event_count":200,"eligible_coupon_event_count":1000}'
        ... ).default_rate
        0.01
        """
        ...

    def to_json(self) -> str:
        """Serialize Merton bond Monte Carlo diagnostics to its canonical JSON document.

        Returns
        -------
        str
            Compact JSON accepted by :meth:`from_json`.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Supply the reconstruction recipe for pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            The class's JSON loader and the encoded arguments it accepts.

        Raises
        ------
        ValueError
            If the value cannot be serialized.
        """
        ...

    @property
    def default_rate(self) -> float:
        """
        Fraction of paths that defaulted.

        Returns
        -------
        float
            Defaulted paths divided by simulated paths, in ``[0, 1]``. This is
            a cumulative default probability to maturity, not an annualised
            hazard rate.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def defaulted_paths(self) -> int:
        """
        Number of physical paths that defaulted.

        Returns
        -------
        int
            Count of defaulted physical trajectories (denominator of
            :attr:`avg_default_time` and :attr:`avg_recovery_rate`).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def surviving_paths(self) -> int:
        """
        Number of physical paths that survived to maturity.

        Returns
        -------
        int
            Count of surviving physical trajectories (denominator of
            :attr:`avg_terminal_notional`).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def avg_default_time(self) -> float | None:
        """
        Average default time in years among defaulted paths, or ``None`` if no path defaulted.

        Returns
        -------
        float or None
            Mean time from the valuation date to the barrier crossing,
            averaged over defaulted paths only, or ``None`` when no path defaulted.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def avg_terminal_notional(self) -> float | None:
        """
        Average terminal notional reflecting PIK accretion among surviving paths, or ``None`` if all defaulted.

        Returns
        -------
        float or None
            Currency-unit notional at maturity averaged over surviving paths,
            or ``None`` when every path defaulted.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def avg_recovery_rate(self) -> float | None:
        """
        Average recovery rate among defaulted paths, or ``None`` if no path defaulted.

        Returns
        -------
        float or None
            Decimal fraction (``0.40`` = 40% recovery on accreted notional at
            default), averaged over defaulted paths, or ``None`` when no path defaulted.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def pik_exercise_rate(self) -> float:
        """
        Fraction of coupon dates where PIK was elected.

        Returns
        -------
        float
            Same quantity as ``MertonMcResult.average_pik_fraction``, in
            ``[0, 1]``: a uniform cash schedule pins it to ``0.0`` and a
            uniform PIK schedule to ``1.0``, so only toggle and split
            schedules put it in between.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def pik_event_count(self) -> int:
        """
        Number of eligible coupon-parent events with positive PIK capitalization.

        Returns
        -------
        int
            Count of coupon events across all physical paths where positive PIK
            capitalization occurred.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def eligible_coupon_event_count(self) -> int:
        """
        Total eligible coupon-parent events reached prior to default across all physical paths.

        Returns
        -------
        int
            Denominator of :attr:`pik_exercise_rate` across all physical trajectories.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

class PikMode(_FactoryOnly):
    """
    Per-coupon PIK behavior for the Merton Monte Carlo engine.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import PikMode
    >>> PikMode.cash().to_json()
    '"cash"'
    """

    @staticmethod
    def cash() -> PikMode:
        """
        Coupon paid entirely in cash.

        Returns
        -------
        PikMode
            Cash mode, the default a schedule falls back to before its first
            step.

        Notes
        -----
        This factory does not raise; it returns a new instance with the documented defaults.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import PikMode
        >>> PikMode.cash().to_json()
        '"cash"'
        """
        ...

    @staticmethod
    def pik() -> PikMode:
        """
        Coupon accreted to notional.

        Returns
        -------
        PikMode
            Payment-in-kind mode: the coupon pays no cash and instead raises
            the notional that later coupons and recovery are computed on.

        Notes
        -----
        This method does not raise; it returns a fixed instance.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import PikMode
        >>> PikMode.pik().to_json()
        '"pik"'
        """
        ...

    @staticmethod
    def split(cash_fraction: Any) -> PikMode:
        """
        Coupon split between cash and PIK using an exact decimal cash fraction.

        The capitalized PIK share is the exact complement ``1 - cash_fraction``.

        Parameters
        ----------
        cash_fraction : Decimal | float | int | str
            Exact fraction paid in cash as a decimal in ``[0, 1]``.

        Returns
        -------
        PikMode
            Split PIK mode with the stated cash fraction.

        Raises
        ------
        ValueError
            If ``cash_fraction`` is outside ``[0, 1]`` or cannot be parsed as a decimal.
        TypeError
            If ``cash_fraction`` is Boolean or an unsupported type.

        Examples
        --------
        >>> from decimal import Decimal
        >>> from finstack_quant.valuations.instruments import PikMode
        >>> PikMode.split(Decimal("0.5")).to_json()
        '{"split":{"cash_fraction":"0.5"}}'
        """
        ...

    @staticmethod
    def toggle(cash_rate: float, pik_rate: float) -> PikMode:
        """Authorize cash and PIK alternatives for an exercise rule.

        Parameters
        ----------
        cash_rate : float
            Nonnegative annual decimal rate if paid in cash.
        pik_rate : float
            Nonnegative annual decimal rate if added to principal.

        Returns
        -------
        PikMode
            The two rates replace the scheduled coupon rate at toggle dates.
            The Merton configuration requires an explicit exercise rule.

        Raises
        ------
        ValueError
            If either rate is negative or non-finite.
        TypeError
            If a rate is Boolean or not a real number.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import PikMode
        >>> PikMode.toggle(0.08, 0.1).to_json()
        '{"toggle":{"cash_rate":0.08,"pik_rate":0.1}}'
        """
        ...

    @staticmethod
    def from_json(json: str) -> PikMode:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON-encoded PIK mode.

        Returns
        -------
        PikMode
            The decoded mode.

        Raises
        ------
        ValueError
            If ``json`` is not valid JSON for a PIK mode.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import PikMode
        >>> PikMode.from_json('"pik"').to_json()
        '"pik"'
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON.

        Returns
        -------
        str
            JSON-encoded PIK mode.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __repr__(self) -> str:
        """Return a Python-style constructor form of this value.

        Returns
        -------
        str
            ``PikMode.split(cash_fraction=0.5, pik_fraction=0.5)`` text.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...

class PikSchedule(_FactoryOnly):
    """
    Time-varying PIK schedule for the Merton Monte Carlo engine.

    Examples
    --------
    >>> from finstack_quant.valuations.instruments import PikMode, PikSchedule
    >>> PikSchedule.uniform(PikMode.pik()).mode_at(1.0).to_json()
    '"pik"'
    """

    @staticmethod
    def uniform(mode: PikMode) -> PikSchedule:
        """
        Apply the same PIK mode at every coupon date.

        Parameters
        ----------
        mode : PikMode
            PIK mode applied uniformly.

        Returns
        -------
        PikSchedule
            Uniform schedule; every coupon date resolves to ``mode`` for the
            whole life of the bond.

        Notes
        -----
        This method does not raise; it returns a fixed instance.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import PikMode, PikSchedule
        >>> PikSchedule.uniform(PikMode.pik()).mode_at(1.0).to_json()
        '"pik"'
        """
        ...

    @staticmethod
    def stepped(steps: list[tuple[float, PikMode]]) -> PikSchedule:
        """
        Step-function PIK schedule keyed by year fraction.

        Parameters
        ----------
        steps : list[tuple[float, PikMode]]
            ``(year_fraction, mode)`` pairs sorted by time ascending.

        Returns
        -------
        PikSchedule
            Stepped schedule in which each entry stays in force from its year
            fraction until the next one. Coupons before the first step fall
            back to cash, so start the list at ``0.0`` to control them.

        Raises
        ------
        ValueError
            If step times are non-finite or fail to increase strictly.
        TypeError
            If an entry is malformed or a time is Boolean or not a real number.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import PikMode, PikSchedule
        >>> schedule = PikSchedule.stepped([(0.0, PikMode.pik()), (2.0, PikMode.cash())])
        >>> schedule.mode_at(2.5).to_json()
        '"cash"'
        """
        ...

    def mode_at(self, t: float) -> PikMode:
        """
        Look up the active PIK mode at time ``t``.

        Parameters
        ----------
        t : float
            Time in years from the valuation date.

        Returns
        -------
        PikMode
            Active mode at the requested time, with cash before the first step.

        Raises
        ------
        ValueError
            If the query time is non-finite.
        TypeError
            If the query time is Boolean or not a real number.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PikSchedule:
        """
        Deserialize from canonical JSON.

        Parameters
        ----------
        json : str
            JSON-encoded PIK schedule.

        Returns
        -------
        PikSchedule
            The decoded schedule.

        Raises
        ------
        ValueError
            If ``json`` is not valid JSON for a PIK schedule.

        Examples
        --------
        >>> from finstack_quant.valuations.instruments import PikMode, PikSchedule
        >>> PikSchedule.from_json('{"stepped":[[0.0,"pik"],[2.0,"cash"]]}').mode_at(0.5).to_json()
        '"pik"'
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON.

        Returns
        -------
        str
            JSON-encoded PIK schedule.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def __repr__(self) -> str:
        """Return a Python-style constructor form of this value.

        Returns
        -------
        str
            ``PikSchedule.uniform(PikMode.pik())`` text.
        """
        ...

    def __reduce__(self) -> tuple[Any, tuple[str]]:
        """Support ``pickle`` through the ``to_json`` / ``from_json`` round-trip.

        Returns
        -------
        tuple[Any, tuple[str]]
            Reconstruction callable and canonical JSON arguments.

        Raises
        ------
        ValueError
            If serialization of the stored value fails.
        """
        ...
