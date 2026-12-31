"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/monte_carlo/results.rs``."""

from __future__ import annotations

from finstack_quant.models.capture import PricingCapture

from collections.abc import Sequence
from typing import Any
import numpy as np
from numpy.typing import NDArray
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.models import PathSimulationSpec, Sampling
from finstack_quant.core.money import Money
from finstack_quant.core.table import ArrowTable
from finstack_quant.reporting.accessors import LsmcResultPlots, PathSummaryPlots

class ExerciseBoundaryPoint(_FactoryOnly):
    """Interior Longstaff–Schwartz exercise diagnostics for one date.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import LsmcPricer
    >>> pricer = LsmcPricer({
    ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 4},
    ...     "exercise_at_start": True,
    ...     "training_paths": 128,
    ...     "num_paths": 128,
    ...     "seed": "0",
    ...     "antithetic": True,
    ...     "use_parallel": False,
    ...     "basis_degree": 2,
    ...     "rank_tolerance": 1e-10,
    ...     "max_iterations": 100,
    ...     "currency": "USD",
    ... })
    >>> result = pricer.price_american({
    ...     "spot": 100.0,
    ...     "strike": 100.0,
    ...     "rate": 0.05,
    ...     "dividend_yield": 0.0,
    ...     "volatility": 0.2,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "put",
    ... })
    >>> first = result.exercise_boundary[0]
    >>> first.step
    1
    """

    @staticmethod
    def from_json(json: str) -> ExerciseBoundaryPoint:
        """Restore one LSMC exercise-boundary point from its canonical JSON.

        Parameters
        ----------
        json : str
            Canonical JSON document produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        ExerciseBoundaryPoint
            The restored value with its original fields and units.

        Raises
        ------
        ValueError
            If the document is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import ExerciseBoundaryPoint
        >>> ExerciseBoundaryPoint.from_json(
        ...     '{"step":1,"time":0.5,"critical_spot":null,"itm_paths":0,"itm_groups":0,"exercised_paths":0,'
        ...     '"continue_only":true,"column_scales":[],"response_scale":null,"rank_ratio":null,"continuation_coeffs":[]}'
        ... ).time
        0.5
        """
        ...

    def to_json(self) -> str:
        """Serialize one LSMC exercise-boundary point to its canonical JSON document.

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
    def step(self) -> int:
        """Read the exercise step.

        Returns
        -------
        int
            Interior step index on the simulation grid.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def time(self) -> float:
        """Read exercise time.

        Returns
        -------
        float
            Elapsed model years at this exercise step.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def critical_spot(self) -> float | None:
        """Read the estimated exercise threshold.

        Returns
        -------
        float | None
            Strike-adjacent crossing in spot units, or None without a bracket.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def itm_paths(self) -> int:
        """Read the in-the-money sample size.

        Returns
        -------
        int
            Number of training paths in the money at this step.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def exercised_paths(self) -> int:
        """Read the immediate-exercise sample size.

        Returns
        -------
        int
            Number of training paths exercised at this backward step, before earlier dates are considered.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def continuation_coeffs(self) -> list[float]:
        """Read continuation regression weights.

        Returns
        -------
        list[float]
            Weights on scaled strike-centered powers in ascending order, empty for a skipped fit.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def itm_groups(self) -> int:
        """Read the independent training count.

        Returns
        -------
        int
            Groups with at least one in-the-money leg at this date.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def continue_only(self) -> bool:
        """Check whether the date is skipped.

        Returns
        -------
        bool
            True when too few independent groups were eligible to fit.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def column_scales(self) -> list[float]:
        """Read the fitted feature scales.

        Returns
        -------
        list[float]
            Maximum absolute training values in ascending power order, empty on sparse dates.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def response_scale(self) -> float | None:
        """Read the scale of the continuation targets.

        Returns
        -------
        float | None
            Maximum absolute training response, one for the intercept-only fit or None on sparse dates.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rank_ratio(self) -> float | None:
        """Read the scaled singular-value ratio.

        Returns
        -------
        float | None
            Smallest singular value divided by the largest, or None without an SVD.

        Notes
        -----
        This accessor does not raise.
        """
        ...

class LsmcResult(_FactoryOnly):
    """Longstaff–Schwartz value and training-path exercise diagnostics.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import LsmcPricer
    >>> pricer = LsmcPricer({
    ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 4},
    ...     "exercise_at_start": True,
    ...     "training_paths": 128,
    ...     "num_paths": 128,
    ...     "seed": "0",
    ...     "antithetic": True,
    ...     "use_parallel": False,
    ...     "basis_degree": 2,
    ...     "rank_tolerance": 1e-10,
    ...     "max_iterations": 100,
    ...     "currency": "USD",
    ... })
    >>> result = pricer.price_american({
    ...     "spot": 100.0,
    ...     "strike": 100.0,
    ...     "rate": 0.05,
    ...     "dividend_yield": 0.0,
    ...     "volatility": 0.2,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "put",
    ... })
    >>> result.estimate.num_paths
    128
    """

    @staticmethod
    def from_json(json: str) -> LsmcResult:
        """Restore an LSMC valuation from its canonical JSON.

        Parameters
        ----------
        json : str
            Canonical JSON document produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        LsmcResult
            The restored value with its original fields and units.

        Raises
        ------
        ValueError
            If the document is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import LsmcResult
        >>> LsmcResult.from_json("{}")
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def to_json(self) -> str:
        """Serialize an LSMC valuation to its canonical JSON document.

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
    def plot(self) -> LsmcResultPlots:
        """
        Charts of this result.

        ``result.plot()`` draws the fitted exercise boundary.
        See :class:`~finstack_quant.reporting.accessors.LsmcResultPlots`.

        Returns
        -------
        LsmcResultPlots
            Chart helper bound to this result.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def capture(self) -> PricingCapture | None:
        """Inspect the fitted policy on the held-out pricing paths.

        Returns
        -------
        PricingCapture | None
            Observed continuation, exercise and settlement data, or None when
            disabled. Training diagnostics remain in ``exercise_boundary``.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def estimate(self) -> MoneyEstimate:
        """Read the discounted Monte Carlo price estimate.

        Returns
        -------
        MoneyEstimate
            Money estimate, sampling errors and confidence interval.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def exercise_boundary(self) -> list[ExerciseBoundaryPoint]:
        """Read the diagnostics of the fitted policy.

        Returns
        -------
        list[ExerciseBoundaryPoint]
            Interior-date diagnostics in ascending exercise-step order.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def training_groups(self) -> int:
        """Read the actual training size.

        Returns
        -------
        int
            Independent groups used to select the policy, zero when no training was needed.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def training_simulated_paths(self) -> int:
        """Count physical training paths.

        Returns
        -------
        int
            Individual trajectories used to fit the policy, including antithetic partners.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def exercised_at_start(self) -> bool:
        """Check the policy decision at inception.

        Returns
        -------
        bool
            True when the holder exercises at the opening spot.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def deterministic_step(self) -> int | None:
        """Read the known exercise date.

        Returns
        -------
        int | None
            Grid index of a deterministic exercise, or None for a simulated pricing sample.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def pricing_start(self) -> int | None:
        """Read the first pricing stream identifier.

        Returns
        -------
        int | None
            Unsigned group ID, or None if pricing required no simulation.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def basis_degree(self) -> int:
        """Read the requested polynomial degree.

        Returns
        -------
        int
            Maximum power of the strike-centered training feature.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def rank_tolerance(self) -> float:
        """Read the regression admission threshold.

        Returns
        -------
        float
            Strict lower bound on the ratio of smallest to largest singular value.

        Notes
        -----
        This accessor does not raise.
        """
        ...

class MoneyEstimate(_FactoryOnly):
    """
    Discounted price with money units, sampling design and optional inference.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> r = (
    ...     EuropeanPricer(10_000, seed=42, use_parallel=False, antithetic=False)
    ...     .price_gbm(
    ...         {
    ...             "spot": 100,
    ...             "strike": 100,
    ...             "rate": 0.05,
    ...             "dividend_yield": 0.0,
    ...             "volatility": 0.2,
    ...             "time_to_expiry": 1.0,
    ...             "option_type": "call",
    ...         },
    ...         {"type": "times", "times": [0.0, 1.0]},
    ...         currency="USD",
    ...     )
    ...     .estimate
    ... )
    >>> r.num_paths
    10000
    """

    @staticmethod
    def from_json(json: str) -> MoneyEstimate:
        """
        Deserialize a ``MoneyEstimate`` from JSON.

        Parameters
        ----------
        json : str
            JSON string produced by :meth:`to_json`.

        Returns
        -------
        MoneyEstimate
            Parsed ``MoneyEstimate`` instance.

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not satisfy the serialized schema.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer, MoneyEstimate
        >>> priced = (
        ...     EuropeanPricer(10_000, seed=42, use_parallel=False, antithetic=False)
        ...     .price_gbm(
        ...         {
        ...             "spot": 100,
        ...             "strike": 100,
        ...             "rate": 0.05,
        ...             "dividend_yield": 0.0,
        ...             "volatility": 0.2,
        ...             "time_to_expiry": 1.0,
        ...             "option_type": "call",
        ...         },
        ...         {"type": "times", "times": [0.0, 1.0]},
        ...         currency="USD",
        ...     )
        ...     .estimate
        ... )
        >>> MoneyEstimate.from_json(priced.to_json()).num_paths
        10000
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON.

        Returns
        -------
        str
            Compact JSON string.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def mean(self) -> Money:
        """
        Discounted mean present value.

        Returns
        -------
        Money
            Mean PV with currency tag.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> pricer = EuropeanPricer(1000, seed=42, use_parallel=False, antithetic=False)
        >>> pricer.price_gbm(
        ...     {
        ...         "spot": 100,
        ...         "strike": 100,
        ...         "rate": 0.05,
        ...         "dividend_yield": 0.0,
        ...         "volatility": 0.2,
        ...         "time_to_expiry": 1.0,
        ...         "option_type": "call",
        ...     },
        ...     {"type": "times", "times": [0.0, 1.0]},
        ...     currency="USD",
        ... ).estimate.mean.amount > 0
        True
        """
        ...

    @property
    def sampling(self) -> Sampling:
        """Identify which observations contribute to the estimate.

        Returns
        -------
        Sampling
            Independent paths, antithetic pairs, deterministic pricing or
            Sobol blocks. Sobol includes the input profile, grid in years,
            execution mode and descriptive sample standard deviation of
            replicate means in price units. This accessor does not raise.
        """
        ...

    @property
    def stderr(self) -> float | None:
        """
        Standard error of the discounted mean.

        Returns
        -------
        float or None
            Standard error in price units, or None for Sobol and deterministic pricing.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> pricer = EuropeanPricer(1000, seed=42, use_parallel=False, antithetic=False)
        >>> pricer.price_gbm(
        ...     {
        ...         "spot": 100,
        ...         "strike": 100,
        ...         "rate": 0.05,
        ...         "dividend_yield": 0.0,
        ...         "volatility": 0.2,
        ...         "time_to_expiry": 1.0,
        ...         "option_type": "call",
        ...     },
        ...     {"type": "times", "times": [0.0, 1.0]},
        ...     currency="USD",
        ... ).estimate.stderr >= 0
        True
        """
        ...

    @property
    def std_dev(self) -> float | None:
        """
        Sample standard deviation of independent discounted estimates.

        Returns
        -------
        float or None
            Uses pair averages for antithetic sampling. Returns ``None`` when
            unavailable, including deterministic and Sobol estimates.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ci_lower(self) -> Money | None:
        """
        Lower bound of the 95% confidence interval for the mean.

        Returns
        -------
        Money or None
            Lower CI bound, or None for Sobol and deterministic pricing.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> r = (
        ...     EuropeanPricer(2000, seed=42, use_parallel=False, antithetic=False)
        ...     .price_gbm(
        ...         {
        ...             "spot": 100,
        ...             "strike": 100,
        ...             "rate": 0.05,
        ...             "dividend_yield": 0.0,
        ...             "volatility": 0.2,
        ...             "time_to_expiry": 1.0,
        ...             "option_type": "call",
        ...         },
        ...         {"type": "times", "times": [0.0, 1.0]},
        ...         currency="USD",
        ...     )
        ...     .estimate
        ... )
        >>> assert abs(r.ci_lower.amount - 10.291082860867846) < 1e-9
        """
        ...

    @property
    def ci_upper(self) -> Money | None:
        """
        Upper bound of the 95% confidence interval for the mean.

        Returns
        -------
        Money or None
            Upper CI bound, or None for Sobol and deterministic pricing.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> r = (
        ...     EuropeanPricer(2000, seed=42, use_parallel=False, antithetic=False)
        ...     .price_gbm(
        ...         {
        ...             "spot": 100,
        ...             "strike": 100,
        ...             "rate": 0.05,
        ...             "dividend_yield": 0.0,
        ...             "volatility": 0.2,
        ...             "time_to_expiry": 1.0,
        ...             "option_type": "call",
        ...         },
        ...         {"type": "times", "times": [0.0, 1.0]},
        ...         currency="USD",
        ...     )
        ...     .estimate
        ... )
        >>> assert abs(r.ci_upper.amount - 11.615299568696074) < 1e-9
        """
        ...

    @property
    def num_paths(self) -> int:
        """
        Number of Philox observations (pairs count once), Sobol replicate
        means or zero for deterministic pricing.

        Returns
        -------
        int
            Path-estimator count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> EuropeanPricer(1234, seed=42, use_parallel=False, antithetic=False).price_gbm(
        ...     {
        ...         "spot": 100,
        ...         "strike": 100,
        ...         "rate": 0.05,
        ...         "dividend_yield": 0.0,
        ...         "volatility": 0.2,
        ...         "time_to_expiry": 1.0,
        ...         "option_type": "call",
        ...     },
        ...     {"type": "times", "times": [0.0, 1.0]},
        ...     currency="USD",
        ... ).estimate.num_paths
        1234
        """
        ...

    @property
    def num_simulated_paths(self) -> int:
        """
        Total number of simulated sample paths driving the estimator.

        Counts both paths in each antithetic pair and all points across
        Sobol replicates. Deterministic pricing contributes no paths.

        Returns
        -------
        int
            Count of simulated sample paths.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def relative_stderr(self) -> float | None:
        """
        Relative standard error (stderr divided by absolute mean amount).

        Returns
        -------
        float or None
            Dimensionless ratio, or None for zero mean, unavailable standard
            error or an unrepresentable ratio.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> pricer = EuropeanPricer(5000, seed=42, use_parallel=False, antithetic=False)
        >>> pricer.price_gbm(
        ...     {
        ...         "spot": 100,
        ...         "strike": 100,
        ...         "rate": 0.05,
        ...         "dividend_yield": 0.0,
        ...         "volatility": 0.2,
        ...         "time_to_expiry": 1.0,
        ...         "option_type": "call",
        ...     },
        ...     {"type": "times", "times": [0.0, 1.0]},
        ...     currency="USD",
        ... ).estimate.relative_stderr() >= 0
        True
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

class Estimate(_FactoryOnly):
    """
    Scalar Monte Carlo estimate without currency tagging.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import Estimate
    >>> estimate = Estimate.from_json(
    ...     '{"mean":1.5,"stderr":0.02,"ci_95":[1.46,1.54],"num_paths":10000,"num_simulated_paths":20000}'
    ... )
    >>> estimate.ci_lower, estimate.mean, estimate.ci_upper
    (1.46, 1.5, 1.54)
    >>> estimate.num_paths, estimate.num_simulated_paths
    (10000, 20000)
    """

    @staticmethod
    def from_json(json: str) -> Estimate:
        """
        Deserialize an ``Estimate`` from JSON.

        Parameters
        ----------
        json : str
            JSON string produced by :meth:`to_json`.

        Returns
        -------
        Estimate
            Parsed ``Estimate`` instance.

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not satisfy the serialized schema.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import Estimate
        >>> payload = '{"mean":1.5,"stderr":0.02,"ci_95":[1.46,1.54],"num_paths":10000,"num_simulated_paths":10000}'
        >>> Estimate.from_json(payload).ci_lower
        1.46
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON.

        Returns
        -------
        str
            Compact JSON string.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def mean(self) -> float:
        """
        Sample-mean present value across the simulated paths.

        Returns
        -------
        float
            Mean sample value.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def stderr(self) -> float:
        """
        Standard error of the mean.

        Returns
        -------
        float
            Standard error.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def std_dev(self) -> float | None:
        """
        Sample standard deviation of independent discounted estimates.

        Returns
        -------
        float or None
            Uses pair averages for antithetic sampling. Returns ``None``
            when the sample deviation was omitted.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ci_lower(self) -> float:
        """
        Lower 95% confidence bound.

        Returns
        -------
        float
            Lower bound.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def ci_upper(self) -> float:
        """
        Upper 95% confidence bound.

        Returns
        -------
        float
            Upper bound.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def num_paths(self) -> int:
        """
        Number of independent path estimators contributing to the estimate.

        Equals the configured ``num_paths`` when antithetic variates are off,
        or half the number of simulated paths when antithetic pairing is on.

        Returns
        -------
        int
            Path-estimator count.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def num_simulated_paths(self) -> int:
        """
        Total number of simulated sample paths driving the estimator.

        Equals :attr:`num_paths` without variance reduction, or
        ``2 * num_paths`` when antithetic variates are enabled.

        Returns
        -------
        int
            Count of simulated sample paths.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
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

class LrmGreeks(_FactoryOnly):
    """
    Monte Carlo price with likelihood-ratio delta and vega from the same paths.

    Returned by :meth:`PathDependentPricer.price_with_lrm_greeks`. Each Greek
    is a sample mean of ``discounted payoff x score``, so it carries its own
    standard error and 95% confidence interval. The three estimates share one
    set of paths and are correlated.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import PathDependentPricer
    >>> pricer = PathDependentPricer(2000, 7, use_parallel=False, antithetic=False)
    >>> greeks = pricer.price_with_lrm_greeks(
    ...     {
    ...         "spot": 100,
    ...         "strike": 100,
    ...         "rate": 0.04,
    ...         "dividend_yield": 0.01,
    ...         "volatility": 0.25,
    ...         "time_to_expiry": 1.0,
    ...         "option_type": "call",
    ...     },
    ...     settings={
    ...         "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 12},
    ...         "averaging": "arithmetic",
    ...         "fixings": [{"step": i, "multiplier": 1.0} for i in range(1, 13)],
    ...         "history": [],
    ...     },
    ...     currency="USD",
    ... )
    >>> (greeks.price.num_paths, greeks.delta.num_paths, greeks.vega.num_paths)
    (2000, 2000, 2000)
    >>> list(greeks.to_pandas().index)
    ['price', 'delta', 'vega']
    """

    @staticmethod
    def from_json(json: str) -> LrmGreeks:
        """
        Deserialize an ``LrmGreeks`` from JSON.

        Parameters
        ----------
        json : str
            JSON string produced by :meth:`to_json`.

        Returns
        -------
        LrmGreeks
            Parsed ``LrmGreeks`` instance.

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not satisfy the serialized schema.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import LrmGreeks, PathDependentPricer
        >>> pricer = PathDependentPricer(2000, 7, use_parallel=False, antithetic=False)
        >>> greeks = pricer.price_with_lrm_greeks(
        ...     {
        ...         "spot": 100,
        ...         "strike": 100,
        ...         "rate": 0.04,
        ...         "dividend_yield": 0.01,
        ...         "volatility": 0.25,
        ...         "time_to_expiry": 1.0,
        ...         "option_type": "put",
        ...     },
        ...     settings={
        ...         "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 12},
        ...         "averaging": "arithmetic",
        ...         "fixings": [{"step": i, "multiplier": 1.0} for i in range(1, 13)],
        ...         "history": [],
        ...     },
        ...     currency="USD",
        ... )
        >>> LrmGreeks.from_json(greeks.to_json()).delta.mean == greeks.delta.mean
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON.

        Returns
        -------
        str
            Compact JSON string with the ``price``, ``delta`` and ``vega``
            estimates.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def run(self) -> dict[str, Any]:
        """Return the Philox execution metadata shared by price, delta and vega.

        Returns
        -------
        dict[str, Any]
            Exact decimal seed, pairing, parallel execution, chunk size, interval count and
            the full ``times`` grid in years including the zero origin.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def price_distribution(self) -> dict[str, Any]:
        """Summarize the entire likelihood-ratio pricing population.

        Returns
        -------
        dict[str, Any]
            R7 quartiles, extrema, count and currency of estimator-group
            prices. An antithetic pair contributes its average value once.

        Notes
        -----
        This property does not raise.
        """
        ...

    @property
    def price(self) -> MoneyEstimate:
        """
        Discounted price estimate in the payoff currency.

        Returns
        -------
        MoneyEstimate
            Mean, standard error and 95% confidence interval of the price.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def delta(self) -> Estimate:
        """
        Likelihood-ratio delta.

        Returns
        -------
        Estimate
            Change in price per unit change in the initial spot, with its
            standard error and 95% confidence interval.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def vega(self) -> Estimate:
        """
        Likelihood-ratio vega.

        Returns
        -------
        Estimate
            Change in price per 1.0 of annualized decimal volatility, with its standard error and 95% confidence interval.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Tabulate the three estimates as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Three rows (``"price"``, ``"delta"``, ``"vega"``) with string
            column ``metric`` and float64 columns ``mean``, ``stderr``,
            ``ci_lower``, ``ci_upper``. The price row is in units of the price
            currency.

        Raises
        ------
        ValueError
            If the Arrow table cannot be constructed.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Tabulate the three estimates as a pandas ``DataFrame`` (lazily imports ``pandas``).

        Returns
        -------
        pd.DataFrame
            Three rows indexed ``["price", "delta", "vega"]`` with float64
            columns ``mean``, ``stderr``, ``ci_lower`` and ``ci_upper`` (the
            95% confidence interval). The price row is in units of the price
            currency.

        Raises
        ------
        ImportError
            If pandas is not installed.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import PathDependentPricer
        >>> pricer = PathDependentPricer(2000, 7, use_parallel=False, antithetic=False)
        >>> frame = pricer.price_with_lrm_greeks(
        ...     {
        ...         "spot": 100,
        ...         "strike": 100,
        ...         "rate": 0.04,
        ...         "dividend_yield": 0.01,
        ...         "volatility": 0.25,
        ...         "time_to_expiry": 1.0,
        ...         "option_type": "call",
        ...     },
        ...     settings={
        ...         "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 12},
        ...         "averaging": "arithmetic",
        ...         "fixings": [{"step": i, "multiplier": 1.0} for i in range(1, 13)],
        ...         "history": [],
        ...     },
        ...     currency="USD",
        ... ).to_pandas()
        >>> list(frame.columns)
        ['mean', 'stderr', 'ci_lower', 'ci_upper']
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Tabulate the three estimates as a Polars ``DataFrame`` (lazily imports ``polars``).

        Returns
        -------
        polars.DataFrame
            Three rows with string column ``metric`` and float64 columns
            ``mean``, ``stderr``, ``ci_lower`` and ``ci_upper``. The price row
            is in units of the price currency.

        Raises
        ------
        ImportError
            If polars is not installed.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Tabulate the three estimates as a ``pyarrow.Table`` (lazily imports ``pyarrow``).

        Returns
        -------
        pyarrow.Table
            Three rows with string column ``metric`` and float64 columns
            ``mean``, ``stderr``, ``ci_lower`` and ``ci_upper``. The price row
            is in units of the price currency.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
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

class PathSummary(_FactoryOnly):
    """
    Simulated paths of one built-in process on a shared time grid.

    Returned by :func:`simulate_paths`. ``values`` holds every state in
    row-major ``[path][time][factor]`` order; :meth:`to_arrow` / :meth:`to_pandas` reshapes it
    into one row per path and time.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import simulate_paths
    >>> spec = {
    ...     "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.2},
    ...     "scheme": "exact",
    ...     "use_parallel": False,
    ...     "antithetic": False,
    ...     "initial_state": [100.0],
    ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 2},
    ...     "num_paths": 3,
    ...     "seed": "7",
    ... }
    >>> paths = simulate_paths(spec)
    >>> (paths.num_simulated_paths, paths.times, paths.factor_names)
    (3, [0.0, 0.5, 1.0], ['spot'])
    >>> paths.to_pandas().shape
    (9, 1)
    """

    @property
    def replay(self) -> PathSimulationSpec:
        """Return the complete request that generated these raw trajectories.

        Returns
        -------
        PathSimulationSpec
            Model parameters, named transition, initial state, grid, stream count,
            unsigned seed as decimal text, pairing and execution mode.

        Raises
        ------
        ValueError
            If a stored parameter cannot be represented by the wire codec.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PathSummary:
        """
        Deserialize a ``PathSummary`` from JSON.

        Parameters
        ----------
        json : str
            JSON string produced by :meth:`to_json`.

        Returns
        -------
        PathSummary
            Parsed ``PathSummary`` instance.

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not satisfy the serialized schema.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import PathSummary, simulate_paths
        >>> spec = {
        ...     "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.2},
        ...     "scheme": "exact",
        ...     "use_parallel": False,
        ...     "antithetic": False,
        ...     "initial_state": [100.0],
        ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 2},
        ...     "num_paths": 3,
        ...     "seed": "7",
        ... }
        >>> paths = simulate_paths(spec)
        >>> PathSummary.from_json(paths.to_json()).values == paths.values
        True
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON.

        Returns
        -------
        str
            Compact JSON string.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @property
    def plot(self) -> PathSummaryPlots:
        """
        Charts of this simulation.

        ``paths.plot()`` traces one state variable along each path. Others include
        ``paths.plot.state_distribution()`` and ``paths.plot.state_phase(x, y)``.
        See :class:`~finstack_quant.reporting.accessors.PathSummaryPlots`.

        Returns
        -------
        PathSummaryPlots
            Chart helper bound to this simulation.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def num_paths(self) -> int:
        """
        Number of independent random streams requested.

        Returns
        -------
        int
            The ``num_paths`` of the simulation spec.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def num_simulated_paths(self) -> int:
        """
        Number of stored paths.

        Returns
        -------
        int
            ``num_paths``, or ``2 * num_paths`` with antithetic sampling, where
            stored paths ``2k`` and ``2k + 1`` are stream ``k`` and its
            antithetic partner.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def dim(self) -> int:
        """
        State dimension of the process.

        Returns
        -------
        int
            Number of state components; equals ``len(factor_names)``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def times(self) -> list[float]:
        """
        Simulation times in year fractions, starting at zero.

        Returns
        -------
        list[float]
            Shared time grid in years; its length is the step count plus one.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factor_names(self) -> list[str]:
        """
        Name of each state component, in state-vector order.

        Returns
        -------
        list[str]
            For example ``["spot"]`` for GBM, ``["spot", "variance"]`` for
            Heston and ``["short_rate"]`` for the short-rate models.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def values(self) -> list[float]:
        """
        Simulated states in row-major ``[path][time][factor]`` order.

        Returns
        -------
        list[float]
            Flat list of ``num_simulated_paths * len(times) * dim`` states: the
            value of factor ``f`` on stored path ``p`` at ``times[s]`` is
            ``values[(p * len(times) + s) * dim + f]``. Reshape with
            ``numpy.asarray(values).reshape(num_simulated_paths, len(times), dim)``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_numpy(self) -> NDArray[np.float64]:
        """Return the simulated states as an independent float64 array.

        Returns
        -------
        numpy.ndarray
            Shape (stored paths, time points, state factors), including the initial state.

        Raises
        ------
        ValueError
            If the stored values do not match the result dimensions.
        """
        ...

    def terminal_values(self, factor: int | str | None = None) -> NDArray[np.float64]:
        """Return one factor's last stored value per path.

        Parameters
        ----------
        factor : int | str | None
            Zero-based factor index or exact factor name. Omit to use the first factor.

        Returns
        -------
        numpy.ndarray
            One float64 per stored path, in simulation order.

        Raises
        ------
        ValueError
            If the stored path dimensions are inconsistent.
        IndexError
            If a factor index lies outside the state dimension.
        KeyError
            If no factor matches a supplied name.
        TypeError
            If the factor is neither an integer nor a string.
        """
        ...

    def statistics(self, quantiles: Sequence[float]) -> ArrowTable:
        """Cross-sectional statistics of every factor at every simulation time.

        One row per factor and time, over all stored paths. Two running
        columns read the paths up to and including each time, so a factor's
        last row summarizes the whole simulation: ``min_to_date`` is the
        lowest value any path has reached, and ``share_below_zero_to_date``
        the share of paths that have gone below zero at least once.

        Parameters
        ----------
        quantiles : Sequence[float]
            Probabilities in ``[0, 1]`` of the cross-sectional quantiles to
            add, each as a column named ``q`` plus its percentage (``0.25``
            gives ``q25``, ``0.025`` gives ``q2.5``). Quantiles interpolate
            linearly between order statistics. Pass an empty sequence for
            none.

        Returns
        -------
        ArrowTable
            Columns ``factor``, ``time``, ``count`` (paths observed),
            ``mean``, ``std_dev`` (sample standard deviation, null with one
            stored path), ``min``, ``max``, ``share_below_zero``,
            ``min_to_date``, ``share_below_zero_to_date`` and one column per
            quantile.

        Raises
        ------
        ValueError
            If the stored values do not match the result dimensions, a
            quantile is outside ``[0, 1]`` or repeated, or a value is not
            finite.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import simulate_paths
        >>> paths = simulate_paths({
        ...     "process": {"type": "brownian", "mu": 0.0, "sigma": 1.0},
        ...     "scheme": "exact",
        ...     "use_parallel": False,
        ...     "antithetic": False,
        ...     "initial_state": [0.0],
        ...     "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 4},
        ...     "num_paths": 256,
        ...     "seed": "7",
        ... })
        >>> stats = paths.statistics([0.25, 0.75]).to_pandas()
        >>> list(stats.columns[-2:]), len(stats)
        (['q25', 'q75'], 5)
        """
        ...

    def strong_error(self, reference: PathSummary, factor: int | str | None = None) -> float:
        """Strong (pathwise) error at the horizon against a reference simulation.

        The root mean square over stored paths of the difference between this
        run's and the reference run's final value of one factor,
        ``sqrt(mean((X(T) - X_ref(T)) ** 2))``. It measures a discretization
        scheme's error path by path, so both runs must share their random
        numbers. The caller must ensure the same innovation order and internal
        integration knots in addition to the checked seed, pairing and layout.

        Parameters
        ----------
        reference : PathSummary
            Simulation of the same paths on the same time grid with the same
            factors, in the same stored-path order.
        factor : int | str | None
            Zero-based factor index or exact factor name. Omit to use the first factor.

        Returns
        -------
        float
            Root-mean-square terminal difference, in the factor's units.

        Raises
        ------
        ValueError
            If either summary's dimensions are inconsistent, or the two differ in
            seed, pairing, stored-path count, time grid or factor names.
        IndexError
            If a factor index lies outside the state dimension.
        KeyError
            If no factor matches a supplied name.
        TypeError
            If the factor is neither an integer nor a string.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import simulate_paths
        >>> def gbm() -> dict:
        ...     return {
        ...         "process": {"type": "gbm", "r": 0.05, "q": 0.0, "sigma": 0.20},
        ...         "scheme": "exact",
        ...         "use_parallel": False,
        ...         "antithetic": False,
        ...         "initial_state": [100.0],
        ...         "time_grid": {"type": "uniform", "expiry": 1.0, "num_steps": 16},
        ...         "num_paths": 256,
        ...         "seed": "7",
        ...     }
        >>> exact = simulate_paths(gbm())
        >>> exact.strong_error(simulate_paths(gbm()))
        0.0
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the paths as a long :class:`~finstack_quant.core.table.ArrowTable`.

        One row per stored path and time in the order Rust produced, with
        integer column ``path``, float64 column ``time``, and one float64
        column per entry of ``factor_names``.

        Returns
        -------
        ArrowTable
            ``num_simulated_paths * len(times)`` rows and ``2 + dim`` columns.

        Raises
        ------
        ValueError
            If ``values`` does not hold ``num_simulated_paths * len(times) *
            len(factor_names)`` entries, which is only possible for a summary
            rebuilt from inconsistent JSON.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the paths as a long pandas ``DataFrame`` (lazily imports ``pandas``).

        One row per stored path and time, indexed by a ``(path, time)``
        ``MultiIndex`` in the order Rust produced (``path`` is the zero-based
        stored-path number, ``time`` the year fraction), with one float64
        column per entry of ``factor_names``. Use
        ``frame["spot"].unstack("path")`` for the time-by-path table of one
        factor.

        Returns
        -------
        pd.DataFrame
            ``num_simulated_paths * len(times)`` rows and ``dim`` columns.

        Raises
        ------
        ImportError
            If pandas is not installed.
        ValueError
            If ``values`` does not hold ``num_simulated_paths * len(times) *
            len(factor_names)`` entries, which is only possible for a summary
            rebuilt from inconsistent JSON.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the paths as a long Polars ``DataFrame`` (lazily imports ``polars``).

        One row per stored path and time, with integer column ``path``,
        float64 column ``time``, and one float64 column per entry of
        ``factor_names``.

        Returns
        -------
        polars.DataFrame
            ``num_simulated_paths * len(times)`` rows and ``2 + dim`` columns.

        Raises
        ------
        ImportError
            If polars is not installed.
        ValueError
            If ``values`` does not hold ``num_simulated_paths * len(times) *
            len(factor_names)`` entries.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the paths as a long ``pyarrow.Table`` (lazily imports ``pyarrow``).

        One row per stored path and time, with integer column ``path``,
        float64 column ``time``, and one float64 column per entry of
        ``factor_names``.

        Returns
        -------
        pyarrow.Table
            ``num_simulated_paths * len(times)`` rows and ``2 + dim`` columns.

        Raises
        ------
        ImportError
            If pyarrow is not installed.
        ValueError
            If ``values`` does not hold ``num_simulated_paths * len(times) *
            len(factor_names)`` entries.
        """
        ...

    def __arrow_c_stream__(self, requested_schema: object | None = None) -> object: ...
    def __arrow_c_schema__(self) -> object: ...
    def _repr_html_(self) -> str | None: ...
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

class MonteCarloResult(_FactoryOnly):
    """Full-run price, replay metadata and optional diagnostics.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import EuropeanPricer
    >>> market = dict(
    ...     spot=100, strike=100, rate=0.03, dividend_yield=0, volatility=0.2, time_to_expiry=1.0, option_type="call"
    ... )
    >>> grid = {"type": "times", "times": [0.0, 1.0]}
    >>> result = EuropeanPricer(8, 1, False, False).price_gbm(market, grid, capture={"mode": "all"}, currency="USD")
    >>> from finstack_quant.models.monte_carlo import MonteCarloResult
    >>> MonteCarloResult.from_json(result.to_json()).estimate.num_paths
    8
    """

    @staticmethod
    def from_json(json: str) -> MonteCarloResult:
        """Restore a validated MonteCarloResult from its canonical wire document.

        Parameters
        ----------
        json : str
            Canonical JSON generated by to_json.

        Returns
        -------
        MonteCarloResult
            Reconstructed data with original identifiers and numerical units.

        Raises
        ------
        ValueError
            If the document is malformed or its fields are inconsistent.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import EuropeanPricer
        >>> market = dict(
        ...     spot=100,
        ...     strike=100,
        ...     rate=0.03,
        ...     dividend_yield=0,
        ...     volatility=0.2,
        ...     time_to_expiry=1.0,
        ...     option_type="call",
        ... )
        >>> grid = {"type": "times", "times": [0.0, 1.0]}
        >>> result = EuropeanPricer(8, 1, False, False).price_gbm(market, grid, capture={"mode": "all"}, currency="USD")
        >>> from finstack_quant.models.monte_carlo import MonteCarloResult
        >>> MonteCarloResult.from_json(result.to_json()).estimate.num_paths
        8
        """
        ...

    def to_json(self) -> str:
        """Serialize this MonteCarloResult as canonical JSON.

        Returns
        -------
        str
            Document suitable for persistence and restoration by from_json.

        Raises
        ------
        ValueError
            If the numerical payload cannot be represented.
        """
        ...

    def __reduce__(self) -> tuple[object, tuple[str]]:
        """Prepare the reconstruction recipe used by pickle.

        Returns
        -------
        tuple[object, tuple[str]]
            Checked JSON loader and the serialized pricing data.

        Raises
        ------
        ValueError
            If the numerical payload cannot be represented.
        """
        ...

    @property
    def estimate(self) -> MoneyEstimate:
        """Read the complete pricing estimate.

        Returns
        -------
        MoneyEstimate
            Full-run monetary price and sampling uncertainty, independent of capture.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def capture(self) -> PricingCapture | None:
        """Read optional path observations.

        Returns
        -------
        PricingCapture | None
            Diagnostics for the pricing run, or None when capture was disabled.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def replay(self) -> dict[str, Any]:
        """Read the built-in pricing inputs needed to reproduce this contract.

        Returns
        -------
        dict[str, Any]
            The type selects exact GBM European, exact GBM Asian or QE-M
            Heston European pricing and carries the market and payoff inputs.
            Use the grid and seed in run and the counts, sampling profile and
            currency in estimate. Generic Rust callbacks report unavailable.

        Raises
        ------
        ValueError
            If the replay inputs cannot be serialized.
        """
        ...

    @property
    def run(self) -> dict[str, Any] | None:
        """Read the execution metadata for this price.

        Returns
        -------
        dict[str, Any] | None
            Effective decimal seed when available, pairing, exact year-fraction knots,
            step count, chunk size and execution mode for a simulated price.

        Notes
        -----
        This accessor does not raise.
        """
        ...
