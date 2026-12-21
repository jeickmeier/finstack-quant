"""Paired Monte Carlo spot sensitivities for unit European payoffs."""

from __future__ import annotations

from finstack_quant._factory_only import _FactoryOnly
from finstack_quant._wire.models import GbmEuropeanFdSpec

class FiniteDiffEstimate(_FactoryOnly):
    """Finite spot sensitivity, conditional sampling interval and exact replay inputs.

    The interval excludes model, discretization and finite-bump errors. Constant
    realized groups give a point interval even when a rare strike crossing could
    have produced a different payoff. Exact coverage assumes independent normal
    group observations.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import FiniteDiffEstimate, finite_diff_delta
    >>> result = finite_diff_delta({
    ...     "spot": 100.0,
    ...     "strike": 100.0,
    ...     "rate": 0.0,
    ...     "dividend_yield": 0.0,
    ...     "volatility": 0.0,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "call",
    ...     "currency": "USD",
    ...     "bump_fraction": 0.01,
    ...     "num_paths": 3,
    ...     "seed": "42",
    ...     "antithetic": True,
    ...     "use_parallel": False,
    ... })
    >>> result.mean, result.ci_lower, result.ci_upper, result.num_valuations
    (0.5, 0.5, 0.5, 12)
    >>> result.independent_stderr
    0.0
    """

    @staticmethod
    def from_json(json: str) -> FiniteDiffEstimate:
        """Restore a checked finite-difference result from its wire document.

        Parameters
        ----------
        json : str
            JSON emitted by a finite-difference result, including its decimal-string seed.

        Returns
        -------
        FiniteDiffEstimate
            Reconstructed estimate with checked geometry, group counts, work totals
            and a Student-t interval consistent with the sample standard error.

        Raises
        ------
        ValueError
            If the document is malformed or its values fail validation.

        Examples
        --------
        >>> from finstack_quant.models.monte_carlo import FiniteDiffEstimate, finite_diff_gamma
        >>> result = finite_diff_gamma({
        ...     "spot": 100.0,
        ...     "strike": 100.0,
        ...     "rate": 0.0,
        ...     "dividend_yield": 0.0,
        ...     "volatility": 0.0,
        ...     "time_to_expiry": 1.0,
        ...     "option_type": "call",
        ...     "currency": "USD",
        ...     "bump_fraction": 0.01,
        ...     "num_paths": 3,
        ...     "seed": "42",
        ...     "antithetic": True,
        ...     "use_parallel": False,
        ... })
        >>> FiniteDiffEstimate.from_json(result.to_json()).num_valuations
        18
        """
        ...

    def to_json(self) -> str:
        """Serialize the sensitivity and replay metadata to compact JSON.

        Returns
        -------
        str
            JSON accepted by the checked result loader.

        Raises
        ------
        ValueError
            If the result cannot be serialized.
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
            If the result cannot be serialized.
        """
        ...

    @property
    def mean(self) -> float:
        """Read the finite sensitivity estimate.

        Returns
        -------
        float
            Mean over complete independent groups, in the reported sensitivity units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def std_dev(self) -> float:
        """Read the sample standard deviation.

        Returns
        -------
        float
            Dispersion of group sensitivities using divisor N minus one.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def stderr(self) -> float:
        """Read the paired standard error.

        Returns
        -------
        float
            Sample standard deviation divided by the square root of the group count.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def ci_lower(self) -> float:
        """Read the lower bound of the two-sided 95% Student-t interval.

        Returns
        -------
        float
            Lower sampling bound with N minus one degrees of freedom, in the
            sensitivity's units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def ci_upper(self) -> float:
        """Read the upper bound of the two-sided 95% Student-t interval.

        Returns
        -------
        float
            Upper sampling bound with N minus one degrees of freedom, in the
            sensitivity's units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def independent_stderr(self) -> float:
        """Read the standard error the same stencil would have on independent draws.

        Each spot's price is priced here on the shared draws; this is the
        stencil's standard error if every spot were instead priced on its own
        independent draws with the same group count: the stencil weights
        applied to each spot's price standard error, combined as independent.
        Its ratio to :attr:`stderr` is what the shared draws save.

        Returns
        -------
        float
            Non-negative standard error in the sensitivity's units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def num_paths(self) -> int:
        """Read the number of independent observations.

        Returns
        -------
        int
            Number of complete Philox groups used for inference.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def num_simulated_paths(self) -> int:
        """Read the physical path count per scenario.

        Returns
        -------
        int
            Includes the reflected legs when antithetic sampling is enabled.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def num_valuations(self) -> int:
        """Read total trajectory valuations across spot scenarios.

        Returns
        -------
        int
            Two scenarios for delta or three for gamma times physical paths per scenario.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def bump_fraction(self) -> float:
        """Read the requested relative bump.

        Returns
        -------
        float
            Decimal fraction applied to the initial spot before node rounding.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def down_spot(self) -> float:
        """Read the lower represented spot.

        Returns
        -------
        float
            Positive lower node in payoff price units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def initial_spot(self) -> float:
        """Read the original spot level.

        Returns
        -------
        float
            Unbumped underlying price in payoff units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def up_spot(self) -> float:
        """Read the upper represented spot.

        Returns
        -------
        float
            Upper node in payoff price units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def down_width(self) -> float:
        """Read the actual downward step.

        Returns
        -------
        float
            Initial spot less lower spot in payoff price units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def up_width(self) -> float:
        """Read the actual upward step.

        Returns
        -------
        float
            Upper spot less initial spot in payoff price units.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def currency(self) -> str:
        """Read the payoff currency.

        Returns
        -------
        str
            ISO currency code shared by all discounted legs.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def unit(self) -> str:
        """Read the sensitivity denominator.

        Returns
        -------
        str
            Either currency_per_spot for delta or currency_per_spot_squared for gamma.

        Raises
        ------
        RuntimeError
            If the canonical label cannot be encoded.
        """
        ...

    @property
    def grid(self) -> list[float]:
        """Read the simulation time grid.

        Returns
        -------
        list[float]
            Year fractions including zero and the positive expiry.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def seed(self) -> int:
        """Read the root Philox seed.

        Returns
        -------
        int
            Exact unsigned integer, encoded as a decimal string in JSON.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def antithetic(self) -> bool:
        """Check whether reflected paths were paired.

        Returns
        -------
        bool
            True when each independent observation averages two complete leg stencils.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def use_parallel(self) -> bool:
        """Check whether native parallel execution was enabled.

        Returns
        -------
        bool
            True when reduction chunks were scheduled in parallel.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @property
    def chunk_size(self) -> int:
        """Read the deterministic reduction chunk size.

        Returns
        -------
        int
            Independent groups per chunk, except for a possibly shorter final chunk.

        Notes
        -----
        This accessor does not raise.
        """
        ...

def finite_diff_delta(spec: GbmEuropeanFdSpec) -> FiniteDiffEstimate:
    """Estimate the endpoint secant of a unit GBM European payoff.

    One exact step reaches expiry. Every spot scenario shares the same draws.
    Each independent group contributes one complete stencil or the average of
    two reflected leg stencils.

    Parameters
    ----------
    spec : GbmEuropeanFdSpec
        Provide positive spot and strike in the same units, positive time_to_expiry
        in years, signed continuous annual rate and dividend_yield, nonnegative
        annual volatility, option_type "call" or "put" and ISO currency. Rates,
        yields and volatility use decimals. The relative bump_fraction must lie
        strictly between zero and one and produce distinct positive finite nodes.
        Supply num_paths from 2 through 10,000,000 independent groups, a decimal
        string seed for Philox, and explicit antithetic and use_parallel booleans.

    Returns
    -------
    FiniteDiffEstimate
        Mean in PV currency per unit of spot, paired standard error, Student-t
        interval, actual nodes and widths, work counts and execution metadata.

    Raises
    ------
    ValueError
        If market, stencil, currency or run inputs are invalid or the path fails validation.
    RuntimeError
        If sampling arithmetic cannot produce a finite result.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import FiniteDiffEstimate, finite_diff_delta
    >>> result = finite_diff_delta({
    ...     "spot": 100.0,
    ...     "strike": 100.0,
    ...     "rate": 0.0,
    ...     "dividend_yield": 0.0,
    ...     "volatility": 0.0,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "call",
    ...     "currency": "USD",
    ...     "bump_fraction": 0.01,
    ...     "num_paths": 3,
    ...     "seed": "42",
    ...     "antithetic": True,
    ...     "use_parallel": False,
    ... })
    >>> result.mean
    0.5
    """
    ...

def finite_diff_gamma(spec: GbmEuropeanFdSpec) -> FiniteDiffEstimate:
    """Estimate the three-point quadratic curvature of a unit GBM European payoff.

    One exact step reaches expiry. Every spot scenario shares the same draws.
    Each independent group contributes one complete stencil or the average of
    two reflected leg stencils.

    Parameters
    ----------
    spec : GbmEuropeanFdSpec
        Provide positive spot and strike in the same units, positive time_to_expiry
        in years, signed continuous annual rate and dividend_yield, nonnegative
        annual volatility, option_type "call" or "put" and ISO currency. Rates,
        yields and volatility use decimals. The relative bump_fraction must lie
        strictly between zero and one and produce distinct positive finite nodes.
        Supply num_paths from 2 through 10,000,000 independent groups, a decimal
        string seed for Philox, and explicit antithetic and use_parallel booleans.

    Returns
    -------
    FiniteDiffEstimate
        Mean in PV currency per squared unit of spot, paired standard error, Student-t
        interval, actual nodes and widths, work counts and execution metadata.

    Raises
    ------
    ValueError
        If market, stencil, currency or run inputs are invalid or the path fails validation.
    RuntimeError
        If sampling arithmetic cannot produce a finite result.

    Examples
    --------
    >>> from finstack_quant.models.monte_carlo import FiniteDiffEstimate, finite_diff_gamma
    >>> result = finite_diff_gamma({
    ...     "spot": 100.0,
    ...     "strike": 100.0,
    ...     "rate": 0.0,
    ...     "dividend_yield": 0.0,
    ...     "volatility": 0.0,
    ...     "time_to_expiry": 1.0,
    ...     "option_type": "call",
    ...     "currency": "USD",
    ...     "bump_fraction": 0.01,
    ...     "num_paths": 3,
    ...     "seed": "42",
    ...     "antithetic": True,
    ...     "use_parallel": False,
    ... })
    >>> result.mean
    1.0
    """
    ...
