"""Stub declarations mirroring ``finstack-quant-py/src/bindings/models/correlation/matrix.rs``."""

from __future__ import annotations

from typing import Any, Sequence
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.table import ArrowTable
from finstack_quant.models.correlation._copula import Copula, CopulaSpec
from finstack_quant.models.correlation._recovery import RecoverySpec
from finstack_quant.reporting.accessors import PortfolioLossResultPlots

class CreditExposure:
    """
    One name in a finite credit portfolio.

    Examples
    --------
    >>> from finstack_quant.models.correlation import CreditExposure
    >>> exposure = CreditExposure("ACME", 1_000_000.0, 0.02, 0.6, [0.3])
    >>> (exposure.id, exposure.notional, exposure.default_probability, exposure.factor_loadings)
    ('ACME', 1000000.0, 0.02, [0.3])

    """

    def __init__(
        self,
        id: str,
        notional: float,
        default_probability: float,
        lgd: float,
        factor_loadings: Sequence[float],
    ) -> None:
        """
        Create one obligor exposure for a correlated portfolio-loss simulation.

        Parameters
        ----------
        id : str
            Unique nonempty UTF-8 identifier with no surrounding whitespace. The simulator uses it to select stable default and recovery streams.
        notional : float
            Nonnegative exposure-at-default amount in the portfolio loss currency.
        default_probability : float
            Marginal default probability over the simulation horizon in ``[0, 1]``.
        lgd : float
            Constant loss-given-default fraction in ``[0, 1]`` when no recovery
            model overrides it.
        factor_loadings : Sequence[float]
            Systematic-factor sensitivities aligned with the selected copula's
            factor dimensions. The simulation requires the exact sum of the
            squared binary64 loadings to be at most one.

        Raises
        ------
        ValueError
            If any monetary amount, probability, loss fraction or loading is nonfinite.
            The simulator checks economic ranges and dimensions.
        """
        ...
    @staticmethod
    def one_factor(
        id: str,
        notional: float,
        default_probability: float,
        lgd: float,
        asset_correlation: float,
    ) -> CreditExposure:
        """
        One name loading on a single common factor with a given asset correlation.

        In the one-factor model a name's credit quality is
        ``sqrt(rho) Z + sqrt(1 - rho) e``; the single factor loading is
        ``sqrt(rho)``, so two names built with the same ``rho`` have that asset
        correlation.

        Parameters
        ----------
        id : str
            Unique nonempty identifier with no surrounding whitespace.
        notional : float
            Nonnegative exposure-at-default amount in the portfolio loss currency.
        default_probability : float
            Marginal default probability over the simulation horizon in ``[0, 1]``.
        lgd : float
            Constant loss-given-default fraction in ``[0, 1]``.
        asset_correlation : float
            Pairwise asset correlation through the common factor, a decimal in
            ``[0, 1]``.

        Returns
        -------
        CreditExposure
            The exposure with ``factor_loadings == [sqrt(asset_correlation)]``.

        Raises
        ------
        ValueError
            If ``asset_correlation`` is not finite or lies outside ``[0, 1]``, or
            another numeric input is nonfinite.

        Examples
        --------
        >>> from finstack_quant.models.correlation import CreditExposure
        >>> CreditExposure.one_factor("ACME", 1_000_000.0, 0.02, 0.6, 0.25).factor_loadings
        [0.5]
        """
        ...
    @property
    def id(self) -> str:
        """
        Stable identifier for this exposure.

        Returns
        -------
        str
            Caller-supplied exposure identifier retained on simulated losses.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def notional(self) -> float:
        """
        Exposure at default, in the portfolio currency.

        Returns
        -------
        float
            Exposure at default in portfolio currency units.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def default_probability(self) -> float:
        """
        Marginal probability of default over the horizon, in ``[0, 1]``.

        Returns
        -------
        float
            Horizon default probability as a decimal in ``[0, 1]``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def lgd(self) -> float:
        """
        Loss given default, as a fraction of notional in ``[0, 1]``.

        Returns
        -------
        float
            Loss-given-default fraction of notional in ``[0, 1]``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def factor_loadings(self) -> list[float]:
        """
        Systematic factor loadings driving correlated defaults.

        Returns
        -------
        list[float]
            Loadings onto the copula factors, one weight per factor.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize `CreditExposure` to canonical JSON.

        Returns
        -------
        str
            Canonical JSON representation of this `CreditExposure`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> CreditExposure:
        """
        Deserialize a `CreditExposure` from JSON produced by :meth:`to_json`.

        Completes the wire round-trip, which is also what makes this type
        picklable.

        Parameters
        ----------
        json : str
            Canonical JSON produced by :meth:`to_json`.

        Returns
        -------
        CreditExposure
            Validated exposure reconstructed from the canonical JSON payload.

        Examples
        --------
        >>> from finstack_quant.models.correlation import CreditExposure
        >>> exposure = CreditExposure("ACME", 1_000_000.0, 0.02, 0.6, [0.3])
        >>> CreditExposure.from_json(exposure.to_json()).id
        'ACME'

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not match the serialized schema.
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

class PortfolioLossConfig:
    """
    Settings for deterministic portfolio credit-loss simulation.

    ``num_paths`` must be in ``[1, MAX_PORTFOLIO_LOSS_PATHS]``.

    Examples
    --------
    >>> from finstack_quant.models.correlation import CopulaSpec, PortfolioLossConfig
    >>> config = PortfolioLossConfig(1000, 42, 0.99, CopulaSpec.gaussian())
    >>> (config.num_paths, config.seed, config.confidence, config.copula.is_gaussian)
    (1000, 42, 0.99, True)

    """

    def __init__(
        self,
        num_paths: int,
        seed: int,
        confidence: float,
        copula: CopulaSpec,
        recovery_factor_index: int | None = None,
    ) -> None:
        """
        Configure deterministic correlated portfolio-loss simulation.

        Parameters
        ----------
        num_paths : int
            Number of deterministic Monte Carlo paths, bounded by the library
            safety limit for finite-pool loss simulation.
        seed : int
            Random seed used to derive stable path-indexed RNG streams.
        confidence : float
            VaR and expected-shortfall confidence level in the open interval
            ``(0, 1)``.
        copula : CopulaSpec
            Gaussian or Student-t dependence model for correlated defaults.
        recovery_factor_index : int or None, default None
            Zero-based coordinate of the unscaled common Gaussian vector. Required
            for stochastic recovery with nonzero systematic loading. Omit otherwise.

        Raises
        ------
        TypeError
            If a path count, seed or recovery index is a Boolean or lacks the integer index protocol.
        OverflowError
            If a path count or recovery index exceeds the unsigned platform range,
            or the seed is outside the unsigned 64-bit range.
        ValueError
            If confidence is nonfinite. The simulator checks the path budget,
            confidence interval and compatibility with the portfolio.
        """
        ...
    @property
    def num_paths(self) -> int:
        """
        Number of simulated paths.

        Returns
        -------
        int
            Count of Monte Carlo paths used to build the loss distribution.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def seed(self) -> int:
        """
        RNG seed; the same seed reproduces the same paths exactly.

        Returns
        -------
        int
            Unsigned seed that makes the simulated loss paths reproducible.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def confidence(self) -> float:
        """
        Confidence level for VaR and expected shortfall, in ``(0, 1)``.

        Returns
        -------
        float
            VaR/ES quantile as a decimal in ``(0, 1)``, for example ``0.99``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def copula(self) -> CopulaSpec:
        """
        Dependence structure used to couple the marginal defaults.

        Returns
        -------
        CopulaSpec
            Copula specification that couples the names' default indicators.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def recovery_factor_index(self) -> int | None:
        """
        Coordinate of the common Gaussian factor driving recovery.

        Returns
        -------
        int or None
            Zero-based systematic factor index, or ``None`` for independent or
            constant severity.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize `PortfolioLossConfig` to canonical JSON.

        Returns
        -------
        str
            Canonical JSON representation of this `PortfolioLossConfig`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PortfolioLossConfig:
        """
        Deserialize a `PortfolioLossConfig` from JSON produced by :meth:`to_json`.

        Completes the wire round-trip, which is also what makes this type
        picklable.

        Parameters
        ----------
        json : str
            Canonical JSON produced by :meth:`to_json`.

        Returns
        -------
        PortfolioLossConfig
            Validated configuration reconstructed from the canonical JSON payload.

        Examples
        --------
        >>> from finstack_quant.models.correlation import CopulaSpec, PortfolioLossConfig
        >>> config = PortfolioLossConfig(1000, 42, 0.99, CopulaSpec.gaussian())
        >>> PortfolioLossConfig.from_json(config.to_json()).num_paths
        1000

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not match the serialized schema.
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

class PortfolioLossResult(_FactoryOnly):
    """
    Loss distribution and loss-positive VaR/expected shortfall.

    Examples
    --------
    >>> from finstack_quant.models.correlation import (
    ...     CopulaSpec,
    ...     CreditExposure,
    ...     PortfolioLossConfig,
    ...     simulate_portfolio_loss,
    ... )
    >>> exposures = [CreditExposure("A", 100.0, 0.05, 0.6, [0.3]), CreditExposure("B", 100.0, 0.03, 0.6, [0.3])]
    >>> config = PortfolioLossConfig(200, 42, 0.99, CopulaSpec.gaussian())
    >>> result = simulate_portfolio_loss(exposures, config)
    >>> # Independent Random123 paths give 179 zero losses, 20 losses of 60 and one loss of 120.
    >>> (len(result.losses), result.expected_loss, result.var)
    (200, 6.6, 60.0)

    """

    @staticmethod
    def from_losses(losses: list[float], confidence: float) -> PortfolioLossResult:
        """
        Aggregate a finite loss distribution under loss-positive conventions.

        The WASM ``PortfolioLossResult.fromLosses`` twin: both hosts call the
        Rust ``PortfolioLossResult::from_losses``.

        Parameters
        ----------
        losses : list[float]
            Loss-positive path losses in one caller-defined unit, one entry per
            simulated path.
        confidence : float
            Loss-positive VaR and expected-shortfall confidence strictly
            between 0 and 1.

        Returns
        -------
        PortfolioLossResult
            Losses with the nearest-rank VaR at ``confidence`` and the expected
            shortfall over exactly the worst ``1 - confidence`` probability
            mass. The rank and boundary weight use the exact stored float.
            At confidence 0.9, nine zeros and one loss of 100 give VaR and ES of 100.

        Raises
        ------
        ValueError
            If the sample is empty or exceeds ``MAX_PORTFOLIO_LOSS_PATHS``, a loss is non-finite or negative, or
            ``confidence`` is outside ``(0, 1)``.
        RuntimeError
            If allocation fails or a positive statistic cannot be represented.

        Examples
        --------
        >>> from finstack_quant.models.correlation import PortfolioLossResult
        >>> result = PortfolioLossResult.from_losses([0.0, 1.0, 2.0, 5.0, 10.0], 0.75)
        >>> (result.var, result.expected_shortfall)
        (5.0, 9.0)
        """
        ...

    @property
    def plot(self) -> PortfolioLossResultPlots:
        """
        Charts of this loss distribution.

        ``result.plot()`` counts paths by loss, and ``result.plot(kind="exceedance")``
        draws the share of paths that lose more than each level.
        See :class:`~finstack_quant.reporting.accessors.PortfolioLossResultPlots`.

        Returns
        -------
        PortfolioLossResultPlots
            Chart helper bound to this loss distribution.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def losses(self) -> list[float]:
        """
        Simulated portfolio loss per path, in the ascending path order Rust produced.

        Returns
        -------
        list[float]
            One loss amount per path, in portfolio currency, in path-id order.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expected_loss(self) -> float:
        """
        Mean simulated loss.

        Returns
        -------
        float
            Sample mean of simulated portfolio losses, in portfolio currency.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def var(self) -> float:
        """
        Value at risk at the configured confidence, loss-positive.

        Returns
        -------
        float
            Nearest-rank VaR at ``confidence``; larger values are worse.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expected_shortfall(self) -> float:
        """
        Probability-weighted mean loss in the worst ``1 - confidence`` tail.

        Returns
        -------
        float
            Loss-positive tail mean in portfolio currency, with fractional
            weight on the boundary observation when necessary.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def confidence(self) -> float:
        """
        Return the loss-positive confidence used for `var` and `expected_shortfall`.

        Returns
        -------
        float
            Tail-statistic confidence in ``(0, 1)`` recorded when this
            `PortfolioLossResult` was aggregated.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def tranche_loss_statistics(
        self,
        attach_pct: float,
        detach_pct: float,
        pool_notional: float,
    ) -> TrancheLossStatistics:
        """
        Compute tranche loss statistics over this simulated loss distribution.

        For a 0–3% equity tranche, pass ``0.0, 3.0``. The result reports
        ``attachment=0.0`` and ``detachment=0.03``. Each path's loss is
        compared with the exact boundary amounts
        ``pool_notional * attach_pct / 100`` and
        ``pool_notional * detach_pct / 100`` before rounding. Losses strictly
        above the lower boundary breach the tranche. Losses at or above
        the upper boundary fully write it down.

        Parameters
        ----------
        attach_pct : float
            Lower tranche boundary in percentage points of pool notional.
            Must be in ``[0, 100)``. A 0–3% equity tranche uses ``0.0``.
        detach_pct : float
            Upper tranche boundary in percentage points of pool notional.
            Must exceed ``attach_pct`` and be at most 100. A 0–3% equity
            tranche uses ``3.0``.
        pool_notional : float
            Total pool notional, finite and strictly positive, in the same
            scalar unit as the simulated losses.

        Returns
        -------
        TrancheLossStatistics
            Expected loss, VaR, expected shortfall, and breach probabilities
            for the requested tranche.

        Raises
        ------
        ValueError
            If a boundary lies outside ``[0, 100]``, ``attach_pct >= detach_pct``,
            the boundaries collapse as fractions, the pool is nonpositive or
            nonfinite, or a loss exceeds the pool amount.
        RuntimeError
            If a required nonzero output is unrepresentable or the sorting
            workspace cannot be allocated.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export the simulated loss distribution as an :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Single-column ``loss`` table with one row per simulated path.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export the simulated loss distribution as a pandas ``DataFrame``.

        Columns: ``loss``. Aggregate statistics live on :meth:`to_summary_table`.

        Returns
        -------
        pd.DataFrame
            One row per simulated path in deterministic path order.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export the simulated loss distribution as a Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            One row per simulated path with column ``loss``.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export the simulated loss distribution as a ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            One row per simulated path with column ``loss``.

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
    def to_summary_table(self) -> ArrowTable:
        """
        Export aggregate loss statistics as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``expected_loss``, ``var``, ``expected_shortfall``,
        ``confidence``, ``num_paths``.

        ``var`` and ``expected_shortfall`` are loss-positive, matching the Rust
        convention: a larger number is a worse outcome.

        Returns
        -------
        ArrowTable
            Single-row table of the distribution's aggregate statistics.

        Raises
        ------
        ValueError
            If the summary table cannot be constructed.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize `PortfolioLossResult` to canonical JSON.

        Returns
        -------
        str
            Canonical JSON representation of this `PortfolioLossResult`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> PortfolioLossResult:
        """
        Deserialize a `PortfolioLossResult` from JSON produced by :meth:`to_json`.

        Completes the wire round-trip, which is also what makes this type
        picklable.

        Parameters
        ----------
        json : str
            Canonical JSON produced by :meth:`to_json`.

        Returns
        -------
        PortfolioLossResult
            Validated result reconstructed from the canonical JSON payload.

        Examples
        --------
        >>> from finstack_quant.models.correlation import (
        ...     CopulaSpec,
        ...     CreditExposure,
        ...     PortfolioLossConfig,
        ...     PortfolioLossResult,
        ...     simulate_portfolio_loss,
        ... )
        >>> config = PortfolioLossConfig(1000, 42, 0.99, CopulaSpec.gaussian())
        >>> result = simulate_portfolio_loss([CreditExposure("A", 1e6, 0.02, 0.6, [0.3])], config)
        >>> PortfolioLossResult.from_json(result.to_json()).expected_loss == result.expected_loss
        True

        Raises
        ------
        ValueError
            If ``json`` is malformed, does not match the serialized schema, has
            an invalid loss or confidence, or carries aggregates that disagree
            with its losses (deserialization reruns :meth:`from_losses`).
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

class TrancheLossStatistics(_FactoryOnly):
    """
    Expected loss, tail statistics, and breach probabilities for one tranche.

    Fraction members are shares of the tranche's own notional; amount members
    are in the pool-notional unit supplied to
    :meth:`PortfolioLossResult.tranche_loss_statistics`.

    Examples
    --------
    >>> from finstack_quant.models.correlation import (
    ...     CopulaSpec,
    ...     CreditExposure,
    ...     PortfolioLossConfig,
    ...     simulate_portfolio_loss,
    ... )
    >>> exposures = [CreditExposure("A", 100.0, 0.05, 0.6, [0.3]), CreditExposure("B", 100.0, 0.03, 0.6, [0.3])]
    >>> config = PortfolioLossConfig(200, 42, 0.99, CopulaSpec.gaussian())
    >>> result = simulate_portfolio_loss(exposures, config)
    >>> statistics = result.tranche_loss_statistics(0.0, 10.0, 200.0)
    >>> (statistics.attachment, statistics.detachment, statistics.tranche_notional)
    (0.0, 0.1, 20.0)

    """

    @property
    def attachment(self) -> float:
        """
        Lower tranche boundary as a fraction of pool notional.

        Returns
        -------
        float
            Lower tranche boundary as a fraction of pool notional.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def detachment(self) -> float:
        """
        Upper tranche boundary as a fraction of pool notional.

        Returns
        -------
        float
            Upper tranche boundary as a fraction of pool notional.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def tranche_notional(self) -> float:
        """
        Tranche thickness times pool notional.

        Returns
        -------
        float
            ``(detachment - attachment) * pool_notional``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expected_loss_fraction(self) -> float:
        """
        Mean tranche loss as a share of tranche notional, in ``[0, 1]``.

        Returns
        -------
        float
            Mean tranche loss as a share of tranche notional, in ``[0, 1]``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expected_loss_amount(self) -> float:
        """
        Mean tranche loss in pool-notional units.

        Returns
        -------
        float
            Mean tranche loss in pool-notional units.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def var_fraction(self) -> float:
        """
        Nearest-rank tranche loss share at the distribution's confidence.

        Returns
        -------
        float
            Nearest-rank tranche loss share at the distribution's confidence.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def var_amount(self) -> float:
        """
        Nearest-rank tranche loss in pool-notional units.

        Returns
        -------
        float
            Nearest-rank tranche loss in pool-notional units.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expected_shortfall_fraction(self) -> float:
        """
        Mean tranche loss share in the worst `1 - confidence` probability mass, with fractional boundary weight.

        Returns
        -------
        float
            Mean tranche loss share in the worst `1 - confidence` probability mass, with fractional boundary weight.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def expected_shortfall_amount(self) -> float:
        """
        Mean tranche loss amount in the worst `1 - confidence` probability mass, with fractional boundary weight.

        Returns
        -------
        float
            Mean tranche loss amount in the worst `1 - confidence` probability mass, with fractional boundary weight.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def prob_attachment_breached(self) -> float:
        """
        Measure the frequency of a loss above the exact attachment amount.

        Returns
        -------
        float
            Share of paths whose pool loss strictly exceeds the attachment amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def prob_full_writedown(self) -> float:
        """
        Measure the frequency of a loss reaching the exact detachment amount.

        Returns
        -------
        float
            Share of paths whose pool loss reaches or exceeds the detachment amount.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Export tranche loss statistics as a single-row :class:`~finstack_quant.core.table.ArrowTable`.

        Columns: ``attachment``, ``detachment``, ``tranche_notional``,
        ``expected_loss_fraction``, ``expected_loss_amount``, ``var_fraction``,
        ``var_amount``, ``expected_shortfall_fraction``,
        ``expected_shortfall_amount``, ``prob_attachment_breached``,
        ``prob_full_writedown``.

        Returns
        -------
        ArrowTable
            Single-row table describing this tranche.

        Raises
        ------
        ValueError
            If the result cannot be represented as an Arrow table.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Export tranche loss statistics as a single-row pandas ``DataFrame``.

        Stack multiple tranches with::

            pd.concat(
                [
                    result.tranche_loss_statistics(100 * a, 100 * d, pool).to_pandas()
                    for a, d in [(0.0, 0.03), (0.03, 0.07), (0.07, 1.0)]
                ],
                ignore_index=True,
            )

        Returns
        -------
        pd.DataFrame
            Single-row frame describing this tranche.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the result cannot be represented as a pandas DataFrame.
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Export tranche loss statistics as a single-row Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            Single-row frame describing this tranche.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the result cannot be represented as a Polars DataFrame.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Export tranche loss statistics as a single-row ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Single-row table describing this tranche.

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
    def to_json(self) -> str:
        """
        Serialize `TrancheLossStatistics` to canonical JSON.

        Returns
        -------
        str
            Canonical JSON representation of this `TrancheLossStatistics`, suitable for a matching `from_json` call.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    @staticmethod
    def from_json(json: str) -> TrancheLossStatistics:
        """
        Deserialize a `TrancheLossStatistics` from JSON produced by :meth:`to_json`.

        Completes the wire round-trip, which is also what makes this type
        picklable.

        Parameters
        ----------
        json : str
            Canonical JSON produced by :meth:`to_json`.

        Returns
        -------
        TrancheLossStatistics
            Validated tranche statistics reconstructed from the canonical JSON payload.

        Examples
        --------
        >>> from finstack_quant.models.correlation import (
        ...     CopulaSpec,
        ...     CreditExposure,
        ...     PortfolioLossConfig,
        ...     TrancheLossStatistics,
        ...     simulate_portfolio_loss,
        ... )
        >>> config = PortfolioLossConfig(1000, 42, 0.99, CopulaSpec.gaussian())
        >>> result = simulate_portfolio_loss([CreditExposure("A", 1e6, 0.02, 0.6, [0.3])], config)
        >>> stats = result.tranche_loss_statistics(0.0, 3.0, 1e6)
        >>> TrancheLossStatistics.from_json(stats.to_json()).detachment
        0.03

        Raises
        ------
        ValueError
            If ``json`` is malformed or does not match the serialized schema.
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

class CorrelatedBernoulli:
    """
    Correlated Bernoulli distribution for two binary events.

    Example
    -------
    >>> from finstack_quant.models.correlation import CorrelatedBernoulli
    >>> cb = CorrelatedBernoulli(p1=0.05, p2=0.03, correlation=0.3)
    >>> cb.joint_p11  # P(both default)
    0.012653...

    Examples
    --------
    >>> from finstack_quant.models.correlation import CorrelatedBernoulli
    >>> distribution = CorrelatedBernoulli(0.05, 0.03, 0.3)
    >>> assert abs(distribution.joint_p11 - 0.01265358686701278) < 1e-12
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     distribution.joint_probabilities(),
    ...     (0.01265358686701278, 0.03734641313298722, 0.017346413132987216, 0.9326535868670128),
    ...     rtol=0,
    ...     atol=1e-12,
    ... )

    """

    def __init__(self, p1: float, p2: float, correlation: float) -> None:
        """
        Create a correlated Bernoulli distribution.

        Correlation must satisfy the Fréchet-Hoeffding bounds for the
        given marginal probabilities.

        Parameters
        ----------
        p1 : float
            Marginal probability of event 1.
        p2 : float
            Marginal probability of event 2.
        correlation : float
            Desired finite correlation in ``[-1, 1]``. Values inside that
            domain but outside the feasible Fréchet-Hoeffding interval are
            rejected. For a deterministic marginal supply zero.

        Raises
        ------
        ValueError
            If a marginal is not finite and in ``[0, 1]`` or correlation is
            outside the feasible interval for these marginals.
        """
        ...

    @property
    def p1(self) -> float:
        """
        Marginal probability of event 1.

        Returns
        -------
        float
            Marginal probability of event 1.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def p2(self) -> float:
        """
        Marginal probability of event 2.

        Returns
        -------
        float
            Marginal probability of event 2.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def correlation(self) -> float:
        """
        Feasible correlation supplied at construction.

        Returns
        -------
        float
            Feasible correlation supplied at construction.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def joint_p11(self) -> float:
        """
        Joint probability P(X₁=1, X₂=1) under the fitted Bernoulli pair.

        Returns
        -------
        float
            Model joint probability of both events occurring.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def joint_p10(self) -> float:
        """
        Joint probability P(X₁=1, X₂=0) under the fitted Bernoulli pair.

        Returns
        -------
        float
            Model joint probability of the first event only.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def joint_p01(self) -> float:
        """
        Joint probability P(X₁=0, X₂=1) under the fitted Bernoulli pair.

        Returns
        -------
        float
            Model joint probability of the second event only.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def joint_p00(self) -> float:
        """
        Joint probability P(X₁=0, X₂=0) under the fitted Bernoulli pair.

        Returns
        -------
        float
            Model joint probability of neither event occurring.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def __reduce__(self) -> tuple[type[CorrelatedBernoulli], tuple[float, float, float]]:
        """Return the pickle reconstruction tuple for this distribution.

        Returns
        -------
        tuple[type[CorrelatedBernoulli], tuple[float, float, float]]
            The validated constructor with both marginal probabilities and the
            correlation. Reconstruction recomputes the joint probabilities.

        Notes
        -----
        This method does not raise; it returns the stored constructor arguments.
        """
        ...

    def joint_probabilities(self) -> tuple[float, float, float, float]:
        """
        All four joint probabilities ``(p11, p10, p01, p00)``.

        Returns
        -------
        tuple[float, float, float, float]
            ``(p11, p10, p01, p00)`` summing to 1.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def conditional_p2_given_x1(self) -> float:
        """
        Conditional probability P(X₂=1 | X₁=1).

        Returns
        -------
        float
            Conditional probability.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def conditional_p1_given_x2(self) -> float:
        """
        Conditional probability P(X₁=1 | X₂=1).

        Returns
        -------
        float
            Conditional probability.

        Notes
        -----
        This method does not raise; it returns the stored or derived value.
        """
        ...

    def sample_from_uniform(self, u: float) -> tuple[int, int]:
        """
        Sample a pair of correlated binary outcomes from a uniform ``[0,1]`` draw.

        Parameters
        ----------
        u : float
            Uniform random variate in ``[0, 1]``.

        Returns
        -------
        tuple[int, int]
            ``(x1, x2)`` where each is 0 or 1.

        Raises
        ------
        ValueError
            If ``u`` is not finite and in ``[0, 1]``.
        """
        ...

def simulate_portfolio_loss(
    exposures: Sequence[CreditExposure] | pd.DataFrame | pl.DataFrame | Any,
    config: PortfolioLossConfig,
    recovery: RecoverySpec | None = None,
) -> PortfolioLossResult:
    """
    Simulate finite-pool losses with deterministic path-indexed RNG streams.

    Losses are positive amounts. VaR is the nearest-rank empirical quantile at
    ``config.confidence``; expected shortfall averages exactly the worst
    ``1 - config.confidence`` probability mass, with fractional boundary weight.
    Each path uses separate Philox streams for mixing, factor coordinates,
    and each literal exposure ID's default and recovery draws. Reordering rows,
    inserting a zero exposure or changing severity preserves the default draws.
    Recovery severity uses the complementary sigmoid before rounding recovery.

    Parameters
    ----------
    exposures : Sequence[CreditExposure] or pandas.DataFrame or polars.DataFrame or Any
        Obligors to simulate, each with exposure, marginal PD, LGD, and factor
        loadings compatible with ``config.copula``. The exact sum of squared
        binary64 loadings per name must be at most one. A pandas/Polars DataFrame
        or Arrow table's columns are the ``CreditExposure`` field names:
        ``id``, ``notional``, ``default_probability``, ``lgd`` and
        ``factor_loadings`` (a list per name).
    config : PortfolioLossConfig
        Path count, RNG seed, confidence level, and dependence-model settings.
    recovery : RecoverySpec or None, default None
        Common recovery model sampled for each name. Stochastic recovery with
        nonzero systematic loading uses the raw Gaussian coordinate chosen by
        ``config.recovery_factor_index``, including under a Student-t copula.

    Returns
    -------
    PortfolioLossResult
        Path losses in path-index order together with loss-positive expected
        loss, nearest-rank VaR, expected shortfall, and the configured confidence.

    Raises
    ------
    TypeError
        If ``exposures`` is neither a sequence of ``CreditExposure`` nor a
        DataFrame.
    ValueError
        If a DataFrame record does not match ``CreditExposure``; the path count or
        confidence level is invalid; the copula is not a
        supported Gaussian or Student-t model; exposure identifiers are blank, padded,
        or duplicated; notionals, probabilities, LGDs, or factor loadings are
        non-finite or outside their supported ranges; factor-loading dimensions
        differ or a loading norm exceeds one; the recovery factor index is
        missing, extraneous, or outside a nonempty pool's factor vector; or simulation cannot produce
        finite loss amounts.
    RuntimeError
        If allocation or statistical aggregation fails.

    Examples
    --------
    >>> from finstack_quant.models.correlation import (
    ...     CopulaSpec,
    ...     CreditExposure,
    ...     PortfolioLossConfig,
    ...     simulate_portfolio_loss,
    ... )
    >>> exposures = [CreditExposure("A", 100.0, 0.05, 0.6, [0.3])]
    >>> result = simulate_portfolio_loss(exposures, PortfolioLossConfig(200, 42, 0.99, CopulaSpec.gaussian()))
    >>> # Independent Random123 paths for seed 42 give 14 defaults at a loss of 60 each.
    >>> (len(result.losses), result.expected_loss)
    (200, 4.2)
    >>> import pandas as pd
    >>> frame = pd.DataFrame({
    ...     "id": ["A"],
    ...     "notional": [100.0],
    ...     "default_probability": [0.05],
    ...     "lgd": [0.6],
    ...     "factor_loadings": [[0.3]],
    ... })
    >>> simulate_portfolio_loss(
    ...     frame, PortfolioLossConfig(200, 42, 0.99, CopulaSpec.gaussian())
    ... ).losses == result.losses
    True

    """
    ...

def correlation_bounds(p1: float, p2: float) -> tuple[float, float]:
    """
    Fréchet-Hoeffding correlation bounds for two Bernoulli marginals.

    Parameters
    ----------
    p1 : float
        Marginal probability of event 1.
    p2 : float
        Marginal probability of event 2.

    Returns
    -------
    tuple[float, float]
        ``(rho_min, rho_max)`` — the feasible correlation range.

    Raises
    ------
    ValueError
        If either marginal is not finite and in ``[0, 1]``.

    Examples
    --------
    >>> from finstack_quant.models.correlation import correlation_bounds
    >>> import numpy as np
    >>> np.testing.assert_allclose(
    ...     correlation_bounds(0.05, 0.03), (-0.040345765480241574, 0.7665695441245898), rtol=0, atol=1e-12
    ... )

    """
    ...

def validate_correlation_matrix(matrix: Sequence[float] | Sequence[Sequence[float]], n: int) -> None:
    """
    Validate a correlation matrix.

    Parameters
    ----------
    matrix : Sequence[float] or Sequence[Sequence[float]]
        Flat row-major correlation matrix (length ``n * n``) or a 2-D
        ``n x n`` list/array of rows.
    n : int
        Non-negative square-matrix dimension representable as the platform's
        unsigned pointer-sized integer; ``n * n`` must also fit that range.

    Raises
    ------
    ValueError
        If ``n * n`` overflows the platform's unsigned pointer-sized integer
        range, the shape does not match ``n`` (the Rust shape check names the
        row count or the first row of the wrong width), or the matrix is
        invalid (diagonal not one, entry out of ``[-1, 1]``, not symmetric,
        not PSD).
    OverflowError
        If ``n`` is negative or exceeds the platform's unsigned
        pointer-sized integer range.
    TypeError
        If ``n`` is not an integer.

    Examples
    --------
    >>> from finstack_quant.models.correlation import validate_correlation_matrix
    >>> validate_correlation_matrix([1.0, 0.3, 0.3, 1.0], 2) is None
    True

    """
    ...

def nearest_correlation(
    matrix: Sequence[float] | Sequence[Sequence[float]],
    n: int,
    max_iter: int | None = None,
    tol: float | None = None,
) -> list[list[float]]:
    """
    Nearest correlation matrix (Higham 2002) for a near-PSD input.

    Projects a symmetric, unit-diagonal, near-PSD matrix onto the valid
    correlation matrices (symmetric, unit diagonal) whose eigenvalues are at
    least ``1e-8``, in Frobenius norm, so ``validate_correlation_matrix`` and
    ``cholesky_correlation`` with ``pivot_tolerance=0.0`` both accept the
    result. An input both already accept is returned with its diagonal set
    to one. Gross input violations raise rather than being silently
    reshaped.

    Parameters
    ----------
    matrix : Sequence[float] or Sequence[Sequence[float]]
        Flat row-major ``n x n`` input matrix, or a 2-D ``n x n`` list/array.
    n : int
        Non-negative matrix dimension representable as the platform's
        unsigned pointer-sized integer; ``n * n`` must also fit that range.
    max_iter : int or None
        Non-negative maximum alternating-projection iterations,
        representable as the platform's unsigned pointer-sized integer.
        Defaults to the Rust ``NearestCorrelationOpts::default()`` value
        (currently ``200``).
    tol : float or None
        Frobenius-norm tolerance between successive iterates. Defaults to
        the Rust ``NearestCorrelationOpts::default()`` value (currently
        ``1e-10``).

    Returns
    -------
    list[list[float]]
        The ``n x n`` correlation matrix as ``n`` rows of ``n`` entries.

    Raises
    ------
    ValueError
        If ``n * n`` overflows the platform's unsigned pointer-sized integer
        range, the input shape does not match ``n``, is grossly asymmetric,
        or the diagonal is far from 1.
    OverflowError
        If ``n`` or ``max_iter`` is negative or exceeds the platform's
        unsigned pointer-sized integer range.
    TypeError
        If ``n`` or a supplied ``max_iter`` is not an integer.
    RuntimeError
        If the projection does not converge within ``max_iter`` iterations.

    Examples
    --------
    >>> from finstack_quant.models.correlation import nearest_correlation, validate_correlation_matrix
    >>> matrix = nearest_correlation([1.0, 1.01, 1.01, 1.0], 2)
    >>> len(matrix), len(matrix[0])
    (2, 2)
    >>> validate_correlation_matrix(matrix, 2) is None
    True

    """
    ...

def cholesky_correlation(
    matrix: Sequence[float] | Sequence[Sequence[float]], n: int, pivot_tolerance: float
) -> list[list[float]]:
    """
    Pivoted Cholesky decomposition of a symmetric covariance or correlation matrix.

    Uses diagonal pivoting to handle near-singular and positive-semidefinite
    matrices gracefully.

    Parameters
    ----------
    matrix : Sequence[float] or Sequence[Sequence[float]]
        Flat row-major correlation matrix (length ``n * n``) or a 2-D
        ``n x n`` list/array of rows.
    n : int
        Non-negative square-matrix dimension representable as the platform's
        unsigned pointer-sized integer; ``n * n`` must also fit that range.

    pivot_tolerance : float
        Finite relative cutoff in [0, 1) against the largest variance. Zero
        attempts every positive pivot. A roundoff-sized residual can represent
        a null space if further factorization fails. Positive cutoffs also
        permit truncating small positive directions.

    Returns
    -------
    list[list[float]]
        Factor matrix ``L`` as ``n`` rows of ``n`` entries (original variable
        order) whose product with its transpose approximates the input. Because of pivoting, the
        unpermuted factor is **not** guaranteed to be lower triangular — it
        may contain non-zero entries above the diagonal. The effective
        numerical rank is not surfaced through this function.

    Raises
    ------
    ValueError
        If ``n * n`` overflows the platform's unsigned pointer-sized integer
        range, the matrix shape or symmetry is wrong, an entry is non-finite,
        or the relative cutoff falls outside [0, 1). The message includes the mismatched dimensions
        or the offending position and value.
    RuntimeError
        If the factorization detects an indefinite matrix or its output cannot be represented.
    OverflowError
        If ``n`` is negative or exceeds the platform's unsigned
        pointer-sized integer range.
    TypeError
        If ``n`` is not an integer.

    Examples
    --------
    >>> from finstack_quant.models.correlation import cholesky_correlation
    >>> factor = cholesky_correlation([1.0, 0.3, 0.3, 1.0], 2, 0.0)
    >>> import numpy as np
    >>> np.testing.assert_allclose(factor, [[1.0, 0.0], [0.3, 0.9539392014169457]], rtol=0, atol=1e-12)

    """
    ...
