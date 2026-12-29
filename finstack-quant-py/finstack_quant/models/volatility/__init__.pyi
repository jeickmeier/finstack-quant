"""Product-independent volatility models, evaluators, fitting, and convention conversion.

FX delta-quoted smiles are stored as
:class:`finstack_quant.core.market_data.FxDeltaVolSurface` and evaluated with
:func:`get_fx_delta_vol` or :func:`materialize_fx_delta_surface`. Quote
construction from ATM / risk-reversal / butterfly rows is a Rust-only
``FxVolSurfaceBuilder``; Python callers construct the quote artifact directly.

Examples
--------
>>> from finstack_quant.models.volatility import SabrParameters
>>> SabrParameters.rates_default().beta
0.5
"""

from __future__ import annotations

from collections.abc import Sequence
from typing import Any, Literal
import pandas as pd
import polars as pl
from finstack_quant._factory_only import _FactoryOnly
from finstack_quant.core.market_data import FxDeltaVolSurface, VolCube, VolCubeExpirySlice, VolSurface
from finstack_quant.core.table import ArrowTable
from finstack_quant.models.volatility._volatility_arbitrage import (
    ArbitrageReport as ArbitrageReport,
    check_surface as check_surface,
)
from finstack_quant.reporting.accessors import SabrSmilePlots

__all__ = [
    "ArbitrageReport",
    "LocalVolSurface",
    "SabrCalibrator",
    "SabrCalibrationOutcome",
    "SabrParameters",
    "SabrSmile",
    "SviParams",
    "calibrate_svi",
    "check_surface",
    "convert_atm_volatility",
    "delta_to_strike",
    "get_cube_expiry_slice_vol",
    "get_cube_expiry_slice_vol_clamped",
    "get_cube_vol",
    "get_cube_vol_clamped",
    "get_fx_delta_pillar_vols",
    "get_fx_delta_vol",
    "get_surface_vol",
    "get_surface_vol_clamped",
    "materialize_cube_expiry_slice",
    "materialize_cube_tenor_slice",
    "materialize_fx_delta_surface",
    "strike_to_delta",
]

# SABR volatility smile

_SabrQuoteType = Literal["normal", "black_lognormal", "shifted_black_lognormal"]

class SabrParameters:
    """
    SABR parameters ``(alpha, beta, nu, rho)`` with optional ``shift``.

    Enforces ``alpha > 0``, ``beta in [0, 1]``, ``nu >= 0``, ``rho in
    (-1, 1)``, and finite signed displacement when supplied.

    Sources
    -------
    - Hagan SABR (2002): see docs/REFERENCES.md#hagan-2002-sabr

    Examples
    --------
    >>> from finstack_quant.models.volatility import SabrParameters
    >>> params = SabrParameters(0.2, 0.5, 0.3, -0.2)
    >>> (params.alpha, params.beta, params.nu, params.rho, params.is_shifted())
    (0.2, 0.5, 0.3, -0.2, False)

    """

    def __init__(
        self,
        alpha: float,
        beta: float,
        nu: float,
        rho: float,
        shift: float | None = None,
    ) -> None:
        """
        Create a validated SABR volatility-smile parameter set.

        Parameters
        ----------
        alpha : float
            Positive initial CEV coefficient in forward units raised to
            ``1 - beta`` per square root year.
        beta : float
            CEV elasticity constrained to the closed interval ``[0, 1]``.
        nu : float
            Non-negative volatility-of-volatility parameter per square-root year.
        rho : float
            Instantaneous forward/volatility correlation in ``(-1, 1)``.
        shift : float or None, default None
            Optional finite signed displacement in the forward's
            rate units (``0.03`` = 3% shift) for negative-rate strikes and
            forwards; ``None`` uses the unshifted formula.

        Raises
        ------
        ValueError
            If any parameter is non-finite; ``alpha`` is non-positive;
            ``beta`` is outside ``[0, 1]``; ``nu`` is negative; ``rho`` is
            outside ``(-1, 1)``; or a supplied ``shift`` is non-finite.
        """
        ...
    @staticmethod
    def equity_default() -> SabrParameters:
        """
        Equity-standard defaults ``(alpha=0.20, beta=1.0, nu=0.30, rho=-0.20)``.

        Returns
        -------
        SabrParameters
            Default equity SABR parameters.

        Notes
        -----
        This method does not raise; it returns a fixed instance.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters
        >>> params = SabrParameters.equity_default()
        >>> (params.alpha, params.beta, params.nu, params.rho)
        (0.2, 1.0, 0.3, -0.2)
        """
        ...

    @staticmethod
    def rates_default() -> SabrParameters:
        """
        Rates-standard defaults ``(alpha=0.02, beta=0.5, nu=0.30, rho=0.0)``.

        Returns
        -------
        SabrParameters
            Default rates SABR parameters.

        Notes
        -----
        This method does not raise; it returns a fixed instance.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters
        >>> params = SabrParameters.rates_default()
        >>> (params.alpha, params.beta, params.nu, params.rho)
        (0.02, 0.5, 0.3, 0.0)
        """
        ...

    @staticmethod
    def rates_standard(alpha: float, nu: float, rho: float) -> SabrParameters:
        """
        Rates market standard SABR parameters with ``beta = 0.5``.

        Parameters
        ----------
        alpha : float
            Positive initial volatility on the ``beta = 0.5`` CEV backbone (decimal).
        nu : float
            Non-negative volatility of volatility per square-root year.
        rho : float
            Forward/volatility correlation in ``(-1, 1)``.

        Returns
        -------
        SabrParameters
            Validated parameters with ``beta = 0.5``.

        Raises
        ------
        ValueError
            If any parameter is non-finite; ``alpha`` is non-positive; ``nu``
            is negative; ``rho`` is outside ``(-1, 1)``.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters
        >>> params = SabrParameters.rates_standard(0.25, 0.3, -0.2)
        >>> (params.alpha, params.beta)
        (0.25, 0.5)
        """
        ...

    @staticmethod
    def normal(alpha: float, nu: float, rho: float) -> SabrParameters:
        """
        Normal SABR parameters with ``beta = 0`` (negative forwards allowed).

        Parameters
        ----------
        alpha : float
            Positive initial normal volatility in absolute rate units (``0.25`` here only for illustration).
        nu : float
            Non-negative volatility of volatility per square-root year.
        rho : float
            Forward/volatility correlation in ``(-1, 1)``.

        Returns
        -------
        SabrParameters
            Validated parameters with ``beta = 0.0``.

        Raises
        ------
        ValueError
            If any parameter is non-finite; ``alpha`` is non-positive; ``nu``
            is negative; ``rho`` is outside ``(-1, 1)``.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters
        >>> params = SabrParameters.normal(0.25, 0.3, -0.2)
        >>> (params.alpha, params.beta)
        (0.25, 0.0)
        """
        ...

    @staticmethod
    def lognormal(alpha: float, nu: float, rho: float) -> SabrParameters:
        """
        Lognormal SABR parameters with ``beta = 1``.

        Parameters
        ----------
        alpha : float
            Positive initial Black volatility as a decimal.
        nu : float
            Non-negative volatility of volatility per square-root year.
        rho : float
            Forward/volatility correlation in ``(-1, 1)``.

        Returns
        -------
        SabrParameters
            Validated parameters with ``beta = 1.0``.

        Raises
        ------
        ValueError
            If any parameter is non-finite; ``alpha`` is non-positive; ``nu``
            is negative; ``rho`` is outside ``(-1, 1)``.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters
        >>> params = SabrParameters.lognormal(0.25, 0.3, -0.2)
        >>> (params.alpha, params.beta)
        (0.25, 1.0)
        """
        ...

    @staticmethod
    def shifted_normal(alpha: float, nu: float, rho: float, shift: float) -> SabrParameters:
        """
        Shifted normal SABR parameters with ``beta = 0`` and a displacement.

        Parameters
        ----------
        alpha : float
            Positive initial normal volatility in absolute rate units.
        nu : float
            Non-negative volatility of volatility per square-root year.
        rho : float
            Forward/volatility correlation in ``(-1, 1)``.
        shift : float
            Finite signed displacement added to forward and strike, in the
            forward's rate units (``0.02`` = 2%).

        Returns
        -------
        SabrParameters
            Validated parameters with ``beta = 0.0`` and the given ``shift``.

        Raises
        ------
        ValueError
            If any parameter is non-finite; ``alpha`` is non-positive; ``nu``
            is negative; ``rho`` is outside ``(-1, 1)``; or ``shift`` is non-finite.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters
        >>> params = SabrParameters.shifted_normal(0.25, 0.3, -0.2, 0.02)
        >>> (params.alpha, params.beta)
        (0.25, 0.0)
        """
        ...

    @staticmethod
    def shifted_lognormal(alpha: float, nu: float, rho: float, shift: float) -> SabrParameters:
        """
        Shifted lognormal SABR parameters with ``beta = 1`` and a displacement.

        Parameters
        ----------
        alpha : float
            Positive initial Black volatility of the shifted forward ``F + shift`` (decimal).
        nu : float
            Non-negative volatility of volatility per square-root year.
        rho : float
            Forward/volatility correlation in ``(-1, 1)``.
        shift : float
            Finite signed displacement added to forward and strike, in the
            forward's rate units (``0.02`` = 2%).

        Returns
        -------
        SabrParameters
            Validated parameters with ``beta = 1.0`` and the given ``shift``.

        Raises
        ------
        ValueError
            If any parameter is non-finite; ``alpha`` is non-positive; ``nu``
            is negative; ``rho`` is outside ``(-1, 1)``; or ``shift`` is non-finite.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters
        >>> params = SabrParameters.shifted_lognormal(0.25, 0.3, -0.2, 0.02)
        >>> (params.alpha, params.beta)
        (0.25, 1.0)
        """
        ...

    @property
    def alpha(self) -> float:
        """
        SABR alpha level parameter.

        Returns
        -------
        float
            Alpha parameter value.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def beta(self) -> float:
        """
        SABR beta elasticity parameter in ``[0, 1]``.

        Returns
        -------
        float
            Beta parameter value.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def nu(self) -> float:
        """
        Volatility-of-volatility parameter.

        Returns
        -------
        float
            Nu parameter value.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rho(self) -> float:
        """
        Forward/volatility correlation parameter in ``(-1, 1)``.

        Returns
        -------
        float
            Rho parameter value.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def shift(self) -> float | None:
        """
        Optional finite signed additive model displacement.

        Returns
        -------
        float or None
            Shift value, or ``None`` if not set.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def is_shifted(self) -> bool:
        """
        ``True`` when parameters include a displacement, including explicit zero.

        Returns
        -------
        bool
            ``True`` if a displacement is present, including explicit zero.

        Notes
        -----
        This method does not raise; it returns ``True`` or ``False``.
        """
        ...

    def implied_vol(self, forward: float, strike: float, t: float, quote_type: _SabrQuoteType) -> float:
        """
        Normal or Black asymptotic quote with exact CEV distance and a Hagan midpoint correction.

        Parameters
        ----------
        forward : float
            Forward price at expiry.
        strike : float
            Strike price.
        t : float
            Time to expiry in years.
        quote_type : str
            Explicit Normal, Black, or shifted Black annualized quote type.

        Returns
        -------
        float
            Annualized Normal volatility in rate units or relative Black volatility, as selected.

        Raises
        ------
        ValueError
            If an input is non-finite, ``t`` is non-positive, unshifted
            non-normal SABR receives a non-positive forward or strike, shifted
            SABR lies outside the positive finite backbone domain. Also raised for an unknown quote type
            or a Black type inconsistent with model shift presence.
        RuntimeError
            If the time correction cannot be resolved as positive or the quote
            cannot be represented as a strictly positive finite float.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters
        >>> assert (
        ...     abs(
        ...         SabrParameters.rates_default().implied_vol(0.02, 0.02, 1.0, "black_lognormal") - 0.14251147919163878
        ...     )
        ...     < 1e-12
        ... )
        """
        ...

    def supports_negative_rates(self) -> bool:
        """
        Indicate whether the backbone or a stored displacement can support negative rates.

        Returns
        -------
        bool
            ``True`` if beta equals zero or a positive displacement is specified.

        Notes
        -----
        This method does not raise; it returns ``True`` or ``False``.
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to the Rust ``SabrParameters`` JSON wire form.

        Returns
        -------
        str
            JSON object with ``alpha``, ``beta``, ``nu``, ``rho`` and, when
            set, ``shift``. Does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> SabrParameters:
        """
        Deserialize from the Rust ``SabrParameters`` JSON wire form.

        Parameters
        ----------
        json : str
            JSON object with ``alpha``, ``beta``, ``nu``, ``rho`` and an
            optional ``shift``; unknown fields are rejected.

        Returns
        -------
        SabrParameters
            Parameters with every field range-checked on load.

        Raises
        ------
        ValueError
            On malformed JSON, an unknown field, or a parameter outside its
            domain.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters
        >>> params = SabrParameters(0.2, 0.5, 0.3, -0.2, shift=0.01)
        >>> SabrParameters.from_json(params.to_json()) == params
        True
        """
        ...

    def __eq__(self, other: object) -> bool: ...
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

class SabrSmile:
    """
    Volatility smile generator for a fixed ``(forward, t)`` pair.

    Sources
    -------
    - Hagan SABR (2002): see docs/REFERENCES.md#hagan-2002-sabr

    Examples
    --------
    >>> from finstack_quant.models.volatility import SabrParameters, SabrSmile
    >>> smile = SabrSmile(SabrParameters.equity_default(), 100.0, 1.0, "black_lognormal")
    >>> assert abs(smile.atm_vol() - 0.20081000000000004) < 1e-12
    >>> assert len(smile.generate_smile([90.0, 100.0, 110.0])) == 3

    """

    def __init__(
        self,
        params: SabrParameters,
        forward: float,
        t: float,
        quote_type: _SabrQuoteType,
    ) -> None:
        """
        Create a smile helper for one forward and expiry.

        Parameters
        ----------
        params : SabrParameters
            SABR parameter set.
        forward : float
            Forward price at expiry.
        t : float
            Time to expiry in years.
        quote_type : str
            Explicit Normal, Black, or shifted Black annualized quote type.

        Raises
        ------
        ValueError
            If the selected quote type is unknown.
        """
        ...

    def atm_vol(self) -> float:
        """
        Return the ATM implied volatility.

        Returns
        -------
        float
            Annualized Normal volatility in rate units or relative Black volatility, as selected.

        Raises
        ------
        ValueError
            If expiry or forward/model coordinates are invalid.
        RuntimeError
            If the time correction or quote is not resolved as positive and finite.
        """
        ...

    def implied_vol(self, strike: float) -> float:
        """
        Return implied volatility at ``strike``.

        Parameters
        ----------
        strike : float
            Strike price.

        Returns
        -------
        float
            Annualized Normal vol in absolute rate units or relative Black vol, as selected.

        Raises
        ------
        ValueError
            If the stored forward, ``strike``, or expiry is outside the model's
            valid domain.
        RuntimeError
            If the time correction or quote is not resolved as positive and finite.
        """
        ...

    def generate_smile(self, strikes: list[float]) -> list[float]:
        """
        Return implied volatilities for all supplied strikes.

        Parameters
        ----------
        strikes : list[float]
            Strike grid.

        Returns
        -------
        list[float]
            Annualized vols aligned with ``strikes`` in the smile's selected quote units.

        Raises
        ------
        ValueError
            If the stored forward, any supplied strike, or expiry is outside
            the model's valid domain.
        RuntimeError
            If a time correction or quote is not resolved as positive and finite.
        """
        ...

    def validate_no_arbitrage(self, strikes: list[float], price_abs_tol: float) -> ArbitrageReport:
        """Check forward call premiums against intrinsic, vertical spread and convexity bounds.

        Parameters
        ----------
        strikes : list[float]
            Finite, strictly ascending strikes with arbitrary spacing.
        price_abs_tol : float
            Nonnegative absolute tolerance in unit-forward premium.

        Returns
        -------
        ArbitrageReport
            Pass verdict, violations and counts for the sampled smile.

        Raises
        ------
        ValueError
            If the grid or tolerance is invalid or any volatility or call price
            cannot be evaluated for the supplied strike.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters, SabrSmile
        >>> smile = SabrSmile(SabrParameters.equity_default(), 100.0, 1.0, "black_lognormal")
        >>> smile.validate_no_arbitrage([80.0, 90.0, 100.0, 110.0, 120.0], 1e-8).status == "passed"
        True
        """
        ...

    def strike_from_atm_delta(self, delta: float, is_call: bool, delta_rel_tol: float) -> float:
        """
        Strike for an absolute forward delta, using the smile's ATM volatility.

        Uses Bachelier delta for Normal quotes and Black delta for Black
        quotes, applying the displacement for shifted Black. The inversion
        uses ATM volatility at every strike.

        Parameters
        ----------
        delta : float
            Absolute undiscounted forward delta strictly between 0 and 1
            (``0.25`` for a 25-delta option).
        is_call : bool
            ``True`` for call delta, ``False`` for absolute put delta.
        delta_rel_tol : float
            Relative tolerance in (0, 1) on the smaller delta tail at the returned strike.

        Returns
        -------
        float
            Strike in the forward's units.

        Raises
        ------
        ValueError
            If ``delta`` or ``delta_rel_tol`` is outside ``(0, 1)``, the expiry or forward is
            outside the model domain, or the strike is inadmissible or misses the requested tolerance.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters, SabrSmile
        >>> smile = SabrSmile(SabrParameters.equity_default(), 100.0, 1.0, "black_lognormal")
        >>> # Inverse Black forward delta at 20.081% ATM, allowing for the delta solver.
        >>> assert abs(smile.strike_from_atm_delta(0.25, True, 1e-10) - 116.83664945720558) < 2e-9
        """
        ...

    def repair_arbitrage(self, strikes: list[float], price_abs_tol: float, max_abs_reduction: float) -> list[float]:
        """Return vols for a convex sampled call grid with vertical spreads bounded by strike width.

        Parameters
        ----------
        strikes : list[float]
            At least two strictly increasing finite strikes in the model domain.
        price_abs_tol : float
            Nonnegative tolerance when checking repriced unit-forward premiums.
        max_abs_reduction : float
            Largest permitted decrease in unit-forward premium at any strike.

        Returns
        -------
        list[float]
            Repaired vols aligned with ``strikes``.

        Raises
        ------
        ValueError
            If the grid or controls are invalid, the permitted move is too small,
            or the repaired volatilities fail inversion or repricing.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters, SabrSmile
        >>> smile = SabrSmile(SabrParameters.equity_default(), 100.0, 1.0, "black_lognormal")
        >>> strikes = [80.0, 90.0, 100.0, 110.0, 120.0]
        >>> smile.repair_arbitrage(strikes, 0.0, 10) == smile.generate_smile(strikes)
        True
        """
        ...

    def to_arrow(self, strikes: list[float]) -> ArrowTable:
        """
        Tabulate the smile on a strike grid as an :class:`~finstack_quant.core.table.ArrowTable`.

        Parameters
        ----------
        strikes : list[float]
            Strikes at which to evaluate the smile.

        Returns
        -------
        ArrowTable
            Columns ``strike``, ``vol`` (relative decimal for Black or
            absolute forward units for Normal), and either ``strike_offset``
            (Normal K−F) or ``log_moneyness`` (Black, including any shift).

        Raises
        ------
        ValueError
            If any strike or the stored forward / expiry is outside the model
            domain.
        """
        ...

    def to_pandas(self, strikes: list[float]) -> pd.DataFrame:
        """
        Tabulate the smile on a strike grid as a pandas ``DataFrame``.

        Parameters
        ----------
        strikes : list[float]
            Strikes at which to evaluate the smile.

        Returns
        -------
        pandas.DataFrame
            Columns ``strike``, ``vol`` (relative decimal for Black or
            absolute forward units for Normal) and a quote-specific axis.
            Normal uses ``strike_offset`` in forward units, K−F. Black uses
            ``log_moneyness``, computed as ``ln((K + s) / (F + s))`` with
            displacement ``s``, zero when unshifted.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If any strike or the stored forward / expiry is outside the model
            domain.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrParameters, SabrSmile
        >>> smile = SabrSmile(SabrParameters.equity_default(), 100.0, 1.0, "black_lognormal")
        >>> list(smile.to_pandas([90.0, 100.0, 110.0]).columns)
        ['strike', 'vol', 'log_moneyness']
        """
        ...

    def to_polars(self, strikes: list[float]) -> pl.DataFrame:
        """
        Tabulate the smile on a strike grid as a Polars ``DataFrame``.

        Parameters
        ----------
        strikes : list[float]
            Strikes at which to evaluate the smile.

        Returns
        -------
        polars.DataFrame
            Columns ``strike``, ``vol`` and either ``strike_offset`` (Normal K−F) or ``log_moneyness`` (Black).

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If any strike or the stored forward / expiry is outside the model
            domain.
        """
        ...

    def to_pyarrow(self, strikes: list[float]) -> Any:
        """
        Tabulate the smile on a strike grid as a ``pyarrow.Table``.

        Parameters
        ----------
        strikes : list[float]
            Strikes at which to evaluate the smile.

        Returns
        -------
        pyarrow.Table
            Columns ``strike``, ``vol`` and either ``strike_offset`` (Normal K−F) or ``log_moneyness`` (Black).

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If any strike or the stored forward / expiry is outside the model
            domain.
        """
        ...

    @property
    def plot(self) -> SabrSmilePlots:
        """
        Charts of this smile.

        ``smile.plot(strikes)`` draws implied volatility across a strike grid.
        See :class:`~finstack_quant.reporting.accessors.SabrSmilePlots`.

        Returns
        -------
        SabrSmilePlots
            Chart helper bound to this smile.

        Notes
        -----
        This accessor does not raise and does not import Matplotlib. Drawing a
        chart does.
        """
        ...

    @property
    def forward(self) -> float:
        """
        Forward this smile is anchored on.

        Returns
        -------
        float
            Forward rate or price in the same units as the strikes passed to the smile; SABR vols are quoted relative to it.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def time_to_expiry(self) -> float:
        """
        Time to expiry in years this smile is anchored on.

        Returns
        -------
        float
            Year fraction from valuation to expiry (decimal years), used as the ``T`` in the SABR expansion.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

class SabrCalibrationOutcome(_FactoryOnly):
    """Calibrated SABR parameters and deterministic solver diagnostics.

    Produced by :meth:`SabrCalibrator.calibrate`; it has no public constructor.
    Property access returns Rust-owned fit results and does not raise domain errors.

    Examples
    --------
    >>> from finstack_quant.models.volatility import SabrCalibrator
    >>> strikes = [0.02, 0.03, 0.04]
    >>> # QuantLib 1.43 SABR quotes with alpha 0.02, beta 0.5, nu 0.4 and rho -0.3.
    >>> quotes = [0.17141227430837952, 0.1177656380947416, 0.11185805002773835]
    >>> fit = SabrCalibrator().calibrate(0.03, strikes, quotes, 2.0, 0.5, "black_lognormal")
    >>> assert isinstance(fit, SabrCalibrationOutcome)
    >>> assert fit.max_relative_quote_error <= 1e-4
    >>> # Check each fitted quote against the default relative error budget.
    >>> import numpy as np
    >>> fitted = [fit.parameters.implied_vol(0.03, k, 2.0, "black_lognormal") for k in strikes]
    >>> np.testing.assert_allclose(fitted, quotes, rtol=1e-4, atol=0)
    """

    @staticmethod
    def from_json(json: str) -> SabrCalibrationOutcome:
        """Restore a calibrated SABR model and solver evidence from its canonical JSON.

        Parameters
        ----------
        json : str
            Canonical JSON document produced by :meth:`to_json`. Unknown fields are rejected.

        Returns
        -------
        SabrCalibrationOutcome
            The restored value with its original fields and units.

        Raises
        ------
        ValueError
            If the document is malformed or violates the wire contract.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrCalibrationOutcome
        >>> SabrCalibrationOutcome.from_json("{}")
        Traceback (most recent call last):
        ValueError: ...
        """
        ...

    def to_json(self) -> str:
        """Serialize a calibrated SABR model and solver evidence to its canonical JSON document.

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
    def parameters(self) -> SabrParameters:
        """Calibrated parameters with the requested beta and resolved shift.

        Returns
        -------
        SabrParameters
            Calibrated parameters with the requested beta and resolved shift.

        Notes
        -----
        This accessor does not raise; it returns the stored calibration result.
        """
        ...

    @property
    def total_iterations(self) -> int:
        """Total solver iterations across all attempted starts.

        Returns
        -------
        int
            Total solver iterations across all attempted starts.

        Notes
        -----
        This accessor does not raise; it returns the stored calibration result.
        """
        ...

    @property
    def winning_iterations(self) -> int:
        """Solver iterations consumed by the selected start.

        Returns
        -------
        int
            Solver iterations consumed by the selected start.

        Notes
        -----
        This accessor does not raise; it returns the stored calibration result.
        """
        ...

    @property
    def residual_evaluations(self) -> int:
        """Actual objective residual invocations across all attempted starts, including rejected and failed attempts.

        Returns
        -------
        int
            Actual objective residual invocations across all attempted starts, including rejected and failed attempts.

        Notes
        -----
        This accessor does not raise; it returns the stored calibration result.
        """
        ...

    @property
    def winning_start(self) -> list[float]:
        """Initial alpha, nu, and rho for the selected start, in that order.

        Returns
        -------
        list[float]
            Initial alpha, nu, and rho for the selected start, in that order.

        Notes
        -----
        This accessor does not raise; it returns the stored calibration result.
        """
        ...

    @property
    def quote_errors(self) -> list[float]:
        """Signed model minus market quote errors in decimal normal or Black volatility units.

        Returns
        -------
        list[float]
            Signed model minus market quote errors in decimal normal or Black volatility units.

        Notes
        -----
        This accessor does not raise; it returns the stored calibration result.
        """
        ...

    @property
    def max_relative_quote_error(self) -> float:
        """Maximum absolute quote error divided by its positive market quote.

        Returns
        -------
        float
            Maximum absolute quote error divided by its positive market quote.

        Notes
        -----
        This accessor does not raise; it returns the stored calibration result.
        """
        ...

    @property
    def parameters_at_bounds(self) -> list[str]:
        """Names of calibrated parameters on their configured solver bounds.

        Returns
        -------
        list[str]
            Names of calibrated parameters on their configured solver bounds.

        Notes
        -----
        This accessor does not raise; it returns the stored calibration result.
        """
        ...

class SabrCalibrator:
    """
    SABR calibrator (Levenberg-Marquardt with beta fixed).

    Sources
    -------
    - Hagan SABR (2002): see docs/REFERENCES.md#hagan-2002-sabr

    Examples
    --------
    >>> from finstack_quant.models.volatility import SabrCalibrator
    >>> calibrator = SabrCalibrator()
    >>> calibrator.with_tolerance(1e-6) is calibrator
    False

    """

    def __init__(self) -> None:
        """
        Create a SABR calibrator with the library default tolerance and iteration cap.

        Use :meth:`high_precision` for a tighter production fit, or
        :meth:`with_tolerance` to override the residual tolerance.

        Notes
        -----
        Construction does not raise; arguments are stored as supplied.
        """
        ...

    @staticmethod
    def high_precision() -> SabrCalibrator:
        """
        Return a calibrator with tighter tolerance for production fits.

        Returns
        -------
        SabrCalibrator
            Calibrator with high-precision tolerance.

        Notes
        -----
        This method does not raise; it returns a fixed instance.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrCalibrator
        >>> calibrator = SabrCalibrator.high_precision()
        >>> calibrator.with_tolerance(1e-6) is calibrator
        False
        """
        ...

    def with_tolerance(self, tolerance: float) -> SabrCalibrator:
        """
        Return a copy with an overridden maximum relative quote error.

        Parameters
        ----------
        tolerance : float
            Positive finite maximum relative error of any final volatility quote;
            1e-4 permits 0.01% of each quote. Calibration raises ``ValueError``
            for invalid settings and ``RuntimeError`` when no fit meets this budget.

        Returns
        -------
        SabrCalibrator
            New calibrator instance sharing other settings.

        Notes
        -----
        This builder returns a copy with the field set and does not raise.

        """
        ...

    def with_max_iterations(self, max_iterations: int) -> SabrCalibrator:
        """
        Return a copy with an overridden solver iteration cap.

        Parameters
        ----------
        max_iterations : int
            Positive cap on Levenberg-Marquardt iterations before the fit is
            reported as non-converged.

        Returns
        -------
        SabrCalibrator
            New calibrator instance sharing other settings. Does not raise.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrCalibrator
        >>> "max_iterations=5000" in repr(SabrCalibrator().with_max_iterations(5000))
        True
        """
        ...

    def calibrate(
        self,
        forward: float,
        strikes: list[float],
        market_vols: list[float],
        t: float,
        beta: float,
        quote_type: _SabrQuoteType,
    ) -> SabrCalibrationOutcome:
        """
        Fit ``(alpha, nu, rho)`` to market vols with ``beta`` fixed.

        Parameters
        ----------
        forward : float
            Forward at expiry.
        strikes : list[float]
            Strike grid aligned with ``market_vols``.
        market_vols : list[float]
            Positive finite market volatilities in the selected quote type.
        t : float
            Expiry in years.
        beta : float
            Fixed SABR beta in ``[0, 1]``.
        quote_type : str
            Explicit Normal, Black, or shifted Black with a selected displacement.

        Returns
        -------
        SabrCalibrationOutcome
            Calibrated parameters, signed quote errors and deterministic solver diagnostics.

        Raises
        ------
        ValueError
            If inputs or settings are invalid, or no fitted candidate satisfies
            the configured per-quote error budget.
        """
        ...

    def with_shift(self, shift: float | None) -> SabrCalibrator:
        """
        Return a copy with the specified model displacement.

        Parameters
        ----------
        shift : float | None
            Finite signed displacement in the forward's units, or ``None`` to clear it.
            Shifted Black requires a number, including explicit zero. Black requires
            no displacement. Normal accepts either.

        Returns
        -------
        SabrCalibrator
            New calibrator retaining the other settings.

        Raises
        ------
        TypeError
            If ``shift`` is a boolean, a string, or another nonnumeric value.
        ValueError
            If the displacement is non-finite.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrCalibrator
        >>> SabrCalibrator().with_shift(0.02).shift
        0.02
        """
        ...

    def with_atm_pinning(self, atm_pinning: bool) -> SabrCalibrator:
        """
        Return a copy with exact ATM pinning enabled or disabled.

        Parameters
        ----------
        atm_pinning : bool
            When ``True``, ``alpha`` is solved numerically so the model
            reproduces the ATM volatility interpolated from the quotes exactly,
            and only ``nu`` and ``rho`` are fitted to the smile.

        Returns
        -------
        SabrCalibrator
            New calibrator instance sharing other settings. Does not raise.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SabrCalibrator
        >>> "atm_pinning=True" in repr(SabrCalibrator().with_atm_pinning(True))
        True
        """
        ...

    @property
    def tolerance(self) -> float:
        """
        Maximum accepted relative error of every fitted volatility quote.

        Returns
        -------
        float
            Dimensionless relative error budget (``1e-4`` = 0.01% of each quote).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def max_iterations(self) -> int:
        """
        Solver iteration cap before the fit is reported as non-converged.

        Returns
        -------
        int
            Positive Levenberg-Marquardt iteration cap.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def shift(self) -> float | None:
        """
        Signed displacement applied to the model before fitting.

        Returns
        -------
        float | None
            Displacement in the forward's units, including explicit zero, or ``None`` if absent.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def atm_pinning(self) -> bool:
        """
        Whether ``alpha`` is pinned to the interpolated ATM volatility.

        Returns
        -------
        bool
            ``True`` when only ``nu`` and ``rho`` are fitted.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

def get_surface_vol(surface: VolSurface, expiry: float, strike: float) -> float:
    """Evaluate a stored surface with checked grid bounds.

    A grid answers only inside its stored axes. A flat surface
    (``VolSurface.flat``) returns its level at any finite coordinate with a
    positive expiry. The exception follows the surface's ``is_flat`` mark, not
    its shape: a one-node grid is still refused away from its node.

    Parameters
    ----------
    surface : VolSurface
        Data-only core surface artifact: a grid or a flat surface.
    expiry : float
        Positive option expiry in years: inside the grid, or any positive
        value on a flat surface.
    strike : float
        Secondary-axis coordinate in stored units (strike or tenor, as the
        surface declares): inside the grid, or any finite value on a flat surface.

    Returns
    -------
    float
        Interpolated annualized volatility as a decimal, or the level of a
        flat surface.

    Raises
    ------
    ValueError
        If a coordinate is non-finite, lies outside the nodes of a grid, or is
        a non-positive expiry on a flat surface, or active rows have different displacements.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolSurface
    >>> from finstack_quant.models.volatility import get_surface_vol
    >>> get_surface_vol(
    ...     VolSurface(
    ...         "V",
    ...         [1.0],
    ...         [100.0],
    ...         [0.2],
    ...         secondary_axis="strike",
    ...         quote_type="black_lognormal",
    ...         interpolation_mode="vol",
    ...     ),
    ...     1.0,
    ...     100.0,
    ... )
    0.2
    """
    ...

def get_surface_vol_clamped(surface: VolSurface, expiry: float, strike: float) -> float:
    """Evaluate a stored surface with flat coordinate extrapolation.

    Parameters
    ----------
    surface : VolSurface
        Data-only core surface artifact.
    expiry : float
        Positive finite expiry in years, clamped to the stored axis.
    strike : float
        Finite secondary coordinate, clamped to the stored axis.

    Returns
    -------
    float
        Interpolated annualized volatility in the stored quote convention.

    Raises
    ------
    ValueError
        If a coordinate is non-finite, expiry is non-positive, or active rows use different displacements.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolSurface
    >>> from finstack_quant.models.volatility import get_surface_vol_clamped
    >>> get_surface_vol_clamped(
    ...     VolSurface(
    ...         "V",
    ...         [1.0],
    ...         [100.0],
    ...         [0.2],
    ...         secondary_axis="strike",
    ...         quote_type="black_lognormal",
    ...         interpolation_mode="vol",
    ...     ),
    ...     2.0,
    ...     120.0,
    ... )
    0.2
    """
    ...

_VolatilityConvention = Literal["normal", "lognormal"] | dict[str, dict[str, float]]

def get_cube_vol(cube: VolCube, expiry: float, tenor: float, strike: float, convention: _VolatilityConvention) -> float:
    """Evaluate a stored SABR cube in the requested quote convention.

    Parameters
    ----------
    cube : VolCube
        Data-only SABR parameter and forward grid.
    expiry : float
        Positive expiry in years inside the grid.
    tenor : float
        Positive underlying tenor in years inside the grid.
    strike : float
        Finite strike in the cube's forward rate units.
    convention : str or dict
        Output quote convention: ``"lognormal"`` returns decimal Black
        volatility (shifted by the cube's own SABR shifts where it stores
        them) and ``"normal"`` returns absolute Bachelier volatility in the
        cube's rate units (``0.0075`` = 75 bp on decimal rates). A
        ``{"shifted_lognormal": {"shift": s}}`` output is rejected because the
        cube already carries its own shifts.

    Returns
    -------
    float
        Annualized volatility: decimal Black for ``"lognormal"``, absolute
        rate units for ``"normal"``.

    Raises
    ------
    ValueError
        If coordinates are outside the grid, SABR evaluation fails, or
        *convention* is shifted-lognormal or not a recognized convention.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolCube
    >>> from finstack_quant.models.volatility import get_cube_vol
    >>> c = VolCube("C", [1.0], [5.0], [{"alpha": 0.03, "beta": 0.5, "rho": -0.2, "nu": 0.4}], [0.03])
    >>> # QuantLib 1.43 SABR ATM expansions in Black and Bachelier units.
    >>> assert abs(get_cube_vol(c, 1.0, 5.0, 0.03, "lognormal") - 0.17513004435677726) < 1e-12
    >>> assert abs(get_cube_vol(c, 1.0, 5.0, 0.03, "normal") - 0.005247406140174934) < 1e-14
    """
    ...

def get_cube_vol_clamped(
    cube: VolCube, expiry: float, tenor: float, strike: float, convention: _VolatilityConvention
) -> float:
    """Evaluate a SABR cube in the requested convention with coordinate clamping.

    Parameters
    ----------
    cube : VolCube
        Data-only SABR parameter and forward grid.
    expiry : float
        Finite expiry in years, clamped to the grid.
    tenor : float
        Finite tenor in years, clamped to the grid.
    strike : float
        Finite strike in the cube's forward rate units.
    convention : str or dict
        Output quote convention: ``"lognormal"`` returns decimal Black
        volatility (shifted by the cube's own SABR shifts where it stores
        them) and ``"normal"`` returns absolute Bachelier volatility in the
        cube's rate units (``0.0075`` = 75 bp on decimal rates). A
        ``{"shifted_lognormal": {"shift": s}}`` output is rejected because the
        cube already carries its own shifts.

    Returns
    -------
    float
        Annualized volatility in the selected convention.

    Raises
    ------
    ValueError
        If the coordinates or convention are invalid, or the SABR expansion is undefined.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolCube
    >>> from finstack_quant.models.volatility import get_cube_vol_clamped
    >>> c = VolCube("C", [1.0], [5.0], [{"alpha": 0.03, "beta": 0.5, "rho": -0.2, "nu": 0.4}], [0.03])
    >>> # The boundary quote is the QuantLib 1.43 one-year ATM Black expansion.
    >>> assert abs(get_cube_vol_clamped(c, 2.0, 10.0, 0.03, "lognormal") - 0.17513004435677726) < 1e-12
    """
    ...

def materialize_cube_tenor_slice(
    cube: VolCube,
    tenor: float,
    strikes: list[float],
    convention: _VolatilityConvention,
    interpolation_mode: Literal["vol", "total_variance"],
) -> VolSurface:
    """Materialize a cube tenor slice as an expiry-by-strike surface.

    Parameters
    ----------
    cube : VolCube
        Source SABR cube.
    tenor : float
        Finite tenor in years within the cube grid.
    strikes : list[float]
        Non-empty finite strike grid.
    convention : str or dict
        Output quote convention: ``"lognormal"`` returns decimal Black
        volatility (shifted by the cube's own SABR shifts where it stores
        them) and ``"normal"`` returns absolute Bachelier volatility in the
        cube's rate units (``0.0075`` = 75 bp on decimal rates). A
        ``{"shifted_lognormal": {"shift": s}}`` output is rejected because the
        cube already carries its own shifts.

    interpolation_mode : {"vol", "total_variance"}
        Output expiry interpolation, independent of the source cube mode.

    Returns
    -------
    VolSurface
        Data-only expiry-by-strike surface whose ``quote_type`` records the
        convention (``"normal"`` for normal output).

    Raises
    ------
    ValueError
        If inputs or evaluation are invalid, or *convention* is
        shifted-lognormal.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolCube
    >>> from finstack_quant.models.volatility import materialize_cube_tenor_slice
    >>> c = VolCube("C", [1.0], [5.0], [{"alpha": 0.03, "beta": 0.5, "rho": -0.2, "nu": 0.4}], [0.03])
    >>> materialize_cube_tenor_slice(c, 5.0, [0.02, 0.03], "lognormal", "vol").grid_shape
    (1, 2)
    >>> materialize_cube_tenor_slice(c, 5.0, [0.02, 0.03], "normal", "vol").quote_type
    'normal'
    """
    ...

def materialize_cube_expiry_slice(
    cube: VolCube, expiry: float, strikes: list[float], convention: _VolatilityConvention
) -> VolCubeExpirySlice:
    """Materialize a cube expiry slice as a tenor-by-strike grid.

    Parameters
    ----------
    cube : VolCube
        Source SABR cube.
    expiry : float
        Finite expiry in years within the cube grid.
    strikes : list[float]
        Non-empty finite strike grid.
    convention : str or dict
        Output quote convention: ``"lognormal"`` returns decimal Black
        volatility (shifted by the cube's own SABR shifts where it stores
        them) and ``"normal"`` returns absolute Bachelier volatility in the
        cube's rate units (``0.0075`` = 75 bp on decimal rates). A
        ``{"shifted_lognormal": {"shift": s}}`` output is rejected because the
        cube already carries its own shifts.

    Returns
    -------
    VolCubeExpirySlice
        Data-only tenor-by-strike grid retaining the fixed option expiry and,
        for shifted Black output, one displacement per tenor.

    Raises
    ------
    ValueError
        If inputs or evaluation are invalid, or *convention* is
        shifted-lognormal.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolCube
    >>> from finstack_quant.models.volatility import materialize_cube_expiry_slice
    >>> c = VolCube("C", [1.0], [5.0], [{"alpha": 0.03, "beta": 0.5, "rho": -0.2, "nu": 0.4}], [0.03])
    >>> materialize_cube_expiry_slice(c, 1.0, [0.02, 0.03], "lognormal").grid_shape
    (1, 2)
    >>> materialize_cube_expiry_slice(c, 1.0, [0.02, 0.03], "normal").quote_type
    'normal'
    """
    ...

def get_cube_expiry_slice_vol(slice: VolCubeExpirySlice, tenor: float, strike: float) -> float:
    """Evaluate a fixed-expiry volatility grid by underlying tenor and strike.

    Parameters
    ----------
    slice : VolCubeExpirySlice
        Validated grid whose option expiry and quote convention stay fixed.
    tenor : float
        Underlying tenor in years; must lie within the stored range.
    strike : float
        Strike in forward-rate units; must lie within the stored range.

    Returns
    -------
    float
        Volatility in the grid's quote convention. Coordinates interpolate only across tenor and strike.

    Raises
    ------
    ValueError
        If a coordinate is non-finite or outside the grid, the contributing
        tenors use different displacements, or interpolation fails.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolCubeExpirySlice
    >>> from finstack_quant.models.volatility import get_cube_expiry_slice_vol
    >>> grid = VolCubeExpirySlice("S", 1.0, [5.0], [0.03], [0.2], quote_type="black_lognormal")
    >>> get_cube_expiry_slice_vol(grid, 5.0, 0.03)
    0.2
    """
    ...

def get_cube_expiry_slice_vol_clamped(slice: VolCubeExpirySlice, tenor: float, strike: float) -> float:
    """Evaluate a fixed-expiry volatility grid by underlying tenor and strike.

    Parameters
    ----------
    slice : VolCubeExpirySlice
        Validated grid whose option expiry and quote convention stay fixed.
    tenor : float
        Underlying tenor in years; clamped to the stored range.
    strike : float
        Strike in forward-rate units; clamped to the stored range.

    Returns
    -------
    float
        Interpolated annualized volatility in the stored quote convention.

    Raises
    ------
    ValueError
        If a coordinate is non-finite or the contributing tenors use different displacements.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolCubeExpirySlice
    >>> from finstack_quant.models.volatility import get_cube_expiry_slice_vol_clamped
    >>> grid = VolCubeExpirySlice("S", 1.0, [5.0], [0.03], [0.2], quote_type="black_lognormal")
    >>> get_cube_expiry_slice_vol_clamped(grid, 5.0, 0.03)
    0.2
    """
    ...

def get_fx_delta_pillar_vols(
    surface: FxDeltaVolSurface, expiry_index: int
) -> tuple[float, float, float] | tuple[float, float, float, float, float]:
    """Recover ATM, 25-delta and optional 10-delta put and call volatilities.

    Parameters
    ----------
    surface : FxDeltaVolSurface
        Data-only FX delta quote artifact.
    expiry_index : int
        Zero-based stored expiry index.

    Returns
    -------
    tuple[float, float, float] | tuple[float, float, float, float, float]
        Pillar annualized decimal volatilities at ``expiry_index`` ordered as
        ``(atm, put_25d, call_25d)`` when only 25-delta quotes exist, or
        ``(atm, put_25d, call_25d, put_10d, call_10d)`` when 10-delta quotes are
        present.

    Raises
    ------
    ValueError
        If ``expiry_index`` is outside the surface.

    Examples
    --------
    >>> from finstack_quant.core.market_data import FxDeltaVolSurface
    >>> from finstack_quant.models.volatility import get_fx_delta_pillar_vols
    >>> import numpy as np
    >>> s = FxDeltaVolSurface("FX", "EUR/USD", [1.0], [0.12], [0.01], [0.002])
    >>> # ATM, put and call pillars for the quoted 1% risk reversal and 0.2% butterfly.
    >>> np.testing.assert_allclose(get_fx_delta_pillar_vols(s, 0), [0.12, 0.117, 0.127], rtol=0, atol=1e-15)
    """
    ...

def get_fx_delta_vol(surface: FxDeltaVolSurface, expiry: float, strike: float, forward: float) -> float:
    """Evaluate an FX delta-quoted surface.

    Parameters
    ----------
    surface : FxDeltaVolSurface
        Data-only FX delta quote artifact.
    expiry : float
        Positive option expiry in years.
    strike : float
        Positive strike in FX quote units.
    forward : float
        Positive FX forward in quote units.

    Returns
    -------
    float
        Interpolated annualized Black volatility.

    Raises
    ------
    ValueError
        If inputs or reconstructed wing vols are invalid.

    Examples
    --------
    >>> from finstack_quant.core.market_data import FxDeltaVolSurface
    >>> from finstack_quant.models.volatility import get_fx_delta_vol
    >>> s = FxDeltaVolSurface(
    ...     "FX",
    ...     "EUR/USD",
    ...     [1.0],
    ...     [0.12],
    ...     [0.01],
    ...     [0.002],
    ... )
    >>> # Linear strike interpolation between the 25-delta put and the delta-neutral straddle.
    >>> assert abs(get_fx_delta_vol(s, 1.0, 1.1, 1.1) - 0.1197175915318224) < 1e-12
    """
    ...

def materialize_fx_delta_surface(
    surface: FxDeltaVolSurface,
    delivery_forwards: Sequence[float],
    interpolation_mode: Literal["vol", "total_variance"],
) -> VolSurface:
    """Materialize FX delta quotes as a strike-axis surface.

    Parameters
    ----------
    surface : FxDeltaVolSurface
        Source FX delta quote artifact.
    delivery_forwards : Sequence[float]
        Positive delivery FX forward rates matching ``surface.expiries`` in
        ``surface.pair`` quote-per-base units (one forward per expiry slice).

    interpolation_mode : {"vol", "total_variance"}
        Interpolate the output grid in decimal implied volatility or total variance.

    Returns
    -------
    VolSurface
        Data-only expiry-by-strike surface.

    Raises
    ------
    ValueError
        If ``delivery_forwards`` length does not match ``surface.expiries``, any
        forward is non-positive/non-finite, smile nodes are invalid, or the interpolation mode is unknown.

    Examples
    --------
    >>> from finstack_quant.core.market_data import FxDeltaVolSurface
    >>> from finstack_quant.models.volatility import materialize_fx_delta_surface
    >>> s = FxDeltaVolSurface(
    ...     "FX",
    ...     "EUR/USD",
    ...     [1.0],
    ...     [0.12],
    ...     [0.01],
    ...     [0.002],
    ... )
    >>> materialize_fx_delta_surface(s, [1.1], "total_variance").grid_shape
    (1, 3)
    """
    ...

def delta_to_strike(
    is_call: bool,
    delta_abs: float,
    forward: float,
    vol: float,
    expiry: float,
) -> float:
    """Convert premium-unadjusted forward delta magnitude to strike.

    Parameters
    ----------
    is_call : bool
        ``True`` for a call delta, ``False`` for a put delta magnitude.
    delta_abs : float
        Forward delta magnitude in the open interval ``(0, 1)``.
    forward : float
        Positive forward in strike units.
    vol : float
        Positive annualized Black decimal volatility.
    expiry : float
        Positive option expiry in years.

    Returns
    -------
    float
        Strike in forward units.

    Raises
    ------
    ValueError
        If ``delta_abs`` is outside ``(0, 1)`` or ``forward``, ``vol``, or
        ``expiry`` is non-positive/non-finite.

    Examples
    --------
    >>> from finstack_quant.models.volatility import delta_to_strike
    >>> assert abs(delta_to_strike(True, 0.25, 1.1, 0.12, 1.0) - 1.2013536345363793) < 1e-10
    """
    ...

def strike_to_delta(
    is_call: bool,
    strike: float,
    forward: float,
    vol: float,
    expiry: float,
) -> float:
    """Convert strike to premium-unadjusted forward delta magnitude.

    Parameters
    ----------
    is_call : bool
        ``True`` for a call delta, ``False`` for a put delta magnitude.
    strike : float
        Positive strike in forward units.
    forward : float
        Positive forward in strike units.
    vol : float
        Positive annualized Black decimal volatility.
    expiry : float
        Positive option expiry in years.

    Returns
    -------
    float
        Forward call delta or put delta magnitude in ``(0, 1)``.

    Raises
    ------
    ValueError
        If ``strike``, ``forward``, ``vol``, or ``expiry`` is
        non-positive/non-finite.

    Examples
    --------
    >>> from finstack_quant.models.volatility import strike_to_delta
    >>> assert abs(strike_to_delta(True, 1.1, 1.1, 0.12, 1.0) - 0.5239221826541068) < 1e-10
    """
    ...

def convert_atm_volatility(
    vol: float,
    from_convention: _VolatilityConvention,
    to_convention: _VolatilityConvention,
    forward_rate: float,
    time_to_expiry: float,
    price_abs_tol: float,
    price_rel_tol: float,
) -> float:
    """
    Convert an ATM volatility quote between normal, lognormal and shifted-lognormal conventions.

    Prices are equated at the money (strike = forward) and the target vol is
    solved deterministically.

    Parameters
    ----------
    vol : float
        Input volatility in the source convention: decimal Black vol for
        ``"lognormal"`` / shifted-lognormal, absolute vol in the forward's rate
        units for ``"normal"`` (``0.0075`` = 75 bp on decimal rates). Nonnegative.
    from_convention : str or dict
        Convention *vol* is quoted in: ``"normal"`` (absolute/Bachelier vol),
        ``"lognormal"`` (decimal Black vol), or
        ``{"shifted_lognormal": {"shift": s}}`` with ``shift`` in the
        forward's rate units (for example ``0.03`` for a 3% shift on decimal
        rates).
    to_convention : str or dict
        Convention the result is returned in; accepts the same three forms as
        *from_convention*. Passing the same convention returns *vol*
        unchanged up to solver tolerance.
    forward_rate : float
        ATM forward rate or price used as both forward and strike; must be
        positive for lognormal conventions, ``forward + shift > 0`` for
        shifted ones.
    time_to_expiry : float
        Positive finite time to expiry in years.
    price_abs_tol : float
        Nonnegative absolute limit on repricing error in premium units.
    price_rel_tol : float
        Relative error limit strictly between zero and one. Repricing must
        satisfy both the absolute and relative limits.

    Returns
    -------
    float
        Volatility in the target convention.

    Raises
    ------
    ValueError
        If ``vol`` / ``time_to_expiry`` / a convention is invalid, or the
        forward is outside the convention domain.
    RuntimeError
        If the converted premium cannot be represented.

    Examples
    --------
    >>> from finstack_quant.models.volatility import convert_atm_volatility
    >>> ln = convert_atm_volatility(0.01, "normal", "lognormal", 0.05, 1.0, 1e-12, 1e-9)
    >>> assert abs(ln - 0.20033450506388506) < 1e-10
    >>> assert (
    ...     abs(convert_atm_volatility(0.20033450506388506, "lognormal", "normal", 0.05, 1.0, 1e-12, 1e-9) - 0.01)
    ...     < 1e-12
    ... )
    """
    ...

class LocalVolSurface:
    """
    Dupire local volatility ``sigma_loc(T, K)`` on an expiry-by-strike grid.

    The volatility of the model ``dS = (r - q) S dt + sigma_loc(t, S) S dW``
    uses the instantaneous volatility at each visited time and spot.
    :meth:`calibrate` fits the original premiums from inception for the
    ``"local_vol"`` process of
    :func:`finstack_quant.models.monte_carlo.simulate_paths` through
    ``json.loads(surface.to_json())``. Pointwise Dupire extraction provides diagnostic estimates.
    Calibrated rows apply to consecutive tenor buckets and interpolate linearly in strike.

    Examples
    --------
    >>> from finstack_quant.core.market_data import VolSurface
    >>> from finstack_quant.models.volatility import LocalVolSurface
    >>> implied = VolSurface(
    ...     "FLAT",
    ...     [0.5, 1.0],
    ...     [90.0, 100.0, 110.0],
    ...     [[0.2] * 3] * 2,
    ...     secondary_axis="strike",
    ...     quote_type="black_lognormal",
    ...     interpolation_mode="vol",
    ... )
    >>> local = LocalVolSurface.from_implied_vol(implied, [100.0, 100.0], "flat")
    >>> local.grid_shape
    (2, 3)
    >>> assert abs(local.value(0.75, 95.0) - 0.2) < 1e-10

    Sources
    -------
    - Dupire (1994): see docs/REFERENCES.md#dupire-1994
    - Gatheral (2006): see docs/REFERENCES.md#gatheral-volatility-surface
    """

    def __init__(self, expiries: list[float], strikes: list[float], local_vols: list[float]) -> None:
        """
        Build a local volatility surface from an explicit grid.

        Parameters
        ----------
        expiries : list[float]
            Expiry axis in years: at least one finite, non-negative, strictly
            increasing value.
        strikes : list[float]
            Strike axis in price units of the underlying: at least one finite,
            positive, strictly increasing value.
        local_vols : list[float]
            Local volatilities as annualized decimals, finite and
            non-negative, one per node in row-major order with the expiry as
            the slow axis (``len(expiries) * len(strikes)`` values).

        Raises
        ------
        ValueError
            If an axis is empty, non-finite or not strictly increasing, an
            expiry is negative, a strike is not positive, the value count does
            not match the grid, or a volatility is negative or non-finite.

        Examples
        --------
        >>> from finstack_quant.models.volatility import LocalVolSurface
        >>> LocalVolSurface([1.0, 2.0], [100.0, 200.0], [0.1, 0.2, 0.3, 0.4])
        LocalVolSurface(expiries=2, strikes=2)
        """
        ...

    @property
    def kind(self) -> Literal["explicit", "pointwise", "calibrated"]:
        """Identify the grid origin and its time interpolation.

        Returns
        -------
        str
            Calibrated grids contain forward tenor buckets; explicit and pointwise grids contain node values.

        Notes
        -----
        This accessor does not raise.
        """
        ...

    @staticmethod
    def calibrate(
        surface: VolSurface, spot: float, forwards: list[float], discount_factors: list[float], premium_tolerance: float
    ) -> LocalVolSurface:
        """
        Reprice original Black vanilla premiums from time zero with tenor-bucket local volatility.

        Parameters
        ----------
        surface : VolSurface
            Annualized unshifted Black quotes on cash strikes and positive expiry years.
        spot : float
            Positive inception spot in the same price units as the strikes.
        forwards : list[float]
            One positive outright forward per expiry, log-linearly interpolated from spot.
        discount_factors : list[float]
            One finite positive domestic discount factor from inception per quoted tenor.
        premium_tolerance : float
            Positive maximum discounted premium error per unit of the underlying.

        Returns
        -------
        LocalVolSurface
            Simulation grid with piecewise constant time buckets and linear strike interpolation.
            The Monte Carlo process requires the same inception spot and forwards compatible
            with its constant carry to 1e-10 in log-forward units.

        Raises
        ------
        ValueError
            If quotes, axes, forwards or tolerance are invalid, forward variance is negative,
            or a quoted premium misses the tolerance after grid refinement.
        RuntimeError
            If the numerical PDE or least-squares solve fails.

        Examples
        --------
        >>> from finstack_quant.core.market_data import VolSurface
        >>> from finstack_quant.models.volatility import LocalVolSurface
        >>> surface = VolSurface(
        ...     "TERM",
        ...     [1.0, 2.0],
        ...     [90.0, 100.0, 110.0],
        ...     [[0.2] * 3, [0.15] * 3],
        ...     secondary_axis="strike",
        ...     quote_type="black_lognormal",
        ...     interpolation_mode="vol",
        ... )
        >>> LocalVolSurface.calibrate(surface, 100.0, [100.0, 100.0], [0.98, 0.95], 0.01).value(0.0, 100.0)
        0.2
        """
        ...

    @staticmethod
    def from_implied_vol(
        surface: VolSurface, forwards: list[float], wing_policy: Literal["strict", "flat"]
    ) -> LocalVolSurface:
        """
        Extract pointwise Dupire diagnostics at the quoted tenors. Use calibrate for simulation.

        At every node of the implied grid the local variance is
        ``(dw/dT) / g`` in total variance ``w = sigma^2 T`` and log-moneyness
        ``k = ln(K / F_T)`` (Gatheral 2006, eq. 1.10), with ``dw/dT`` taken at
        fixed ``k`` by finite differences. Rates and dividends enter only
        through the forwards.

        Parameters
        ----------
        surface : VolSurface
            Unshifted Black (lognormal) implied volatilities as annualized
            decimals, on expiries in years and cash strikes in price units of
            the underlying; at least two expiries and three positive strikes.
        forwards : list[float]
            Forward price of the underlying for each surface expiry, in strike
            units and in the order of ``surface.expiries``; finite and
            positive. For a flat carry, ``F(T) = S * exp((r - q) * T)``.
        wing_policy : {"strict", "flat"}
            Require every matched strike on the observed grid or extend each implied smile flat.

        Returns
        -------
        LocalVolSurface
            Local volatility on the grid of ``surface``.

        Raises
        ------
        ValueError
            If strict matching requires an unsupported strike or the policy is unknown.
            If the surface has fewer than two expiries or three strikes, does
            not use a strike axis, holds normal or displaced quotes, has a
            non-positive strike, ``forwards`` has the wrong length or a
            non-finite or non-positive entry, or the surface is not
            arbitrage-free at a node: non-positive Dupire density (butterfly
            arbitrage) or total variance decreasing in expiry at fixed
            log-moneyness (calendar arbitrage). The message names the node.

        Examples
        --------
        >>> from finstack_quant.core.market_data import VolSurface
        >>> from finstack_quant.models.volatility import LocalVolSurface
        >>> implied = VolSurface(
        ...     "FLAT",
        ...     [0.5, 1.0],
        ...     [90.0, 100.0, 110.0],
        ...     [[0.2] * 3] * 2,
        ...     secondary_axis="strike",
        ...     quote_type="black_lognormal",
        ...     interpolation_mode="vol",
        ... )
        >>> local = LocalVolSurface.from_implied_vol(implied, [100.0, 101.0], "flat")
        >>> import numpy as np
        >>> np.testing.assert_allclose(local.local_vols, [0.2, 0.2, 0.2, 0.2, 0.2, 0.2], rtol=0, atol=1e-12)
        """
        ...

    @staticmethod
    def from_implied_vol_smoothed(
        surface: VolSurface,
        forwards: list[float],
        sigma_strikes: float,
        wing_policy: Literal["strict", "flat"],
    ) -> LocalVolSurface:
        """
        Extract local volatility after Gaussian smoothing along the strike axis.

        Each implied volatility is replaced by the Gaussian-kernel weighted
        average of its expiry row before :meth:`from_implied_vol` runs. This
        regularises the second strike derivative, the usual source of a
        non-positive Dupire density on market-calibrated grids.

        Parameters
        ----------
        surface : VolSurface
            Implied surface, as for :meth:`from_implied_vol`.
        forwards : list[float]
            One forward per surface expiry, as for :meth:`from_implied_vol`.
        sigma_strikes : float
            Standard deviation of the Gaussian kernel in strike (price) units,
            non-negative. Zero disables smoothing.
        wing_policy : {"strict", "flat"}
            Require every matched strike on the observed grid or extend each implied smile flat.

        Returns
        -------
        LocalVolSurface
            Local volatility of the smoothed surface, on the grid of
            ``surface``.

        Raises
        ------
        ValueError
            If strict matching requires an unsupported strike or the policy is unknown.
            If ``sigma_strikes`` is negative or non-finite, or for any error
            of :meth:`from_implied_vol` on the smoothed surface.

        Examples
        --------
        >>> from finstack_quant.core.market_data import VolSurface
        >>> from finstack_quant.models.volatility import LocalVolSurface
        >>> implied = VolSurface(
        ...     "FLAT",
        ...     [0.5, 1.0],
        ...     [90.0, 100.0, 110.0],
        ...     [[0.2] * 3] * 2,
        ...     secondary_axis="strike",
        ...     quote_type="black_lognormal",
        ...     interpolation_mode="vol",
        ... )
        >>> local = LocalVolSurface.from_implied_vol_smoothed(implied, [100.0, 101.0], 5.0, "flat")
        >>> assert abs(local.value(1.0, 100.0) - 0.2) < 1e-10
        """
        ...

    @staticmethod
    def from_json(json: str) -> LocalVolSurface:
        """
        Deserialize a ``LocalVolSurface`` from JSON.

        Parameters
        ----------
        json : str
            JSON string produced by :meth:`to_json`.

        Returns
        -------
        LocalVolSurface
            Parsed and validated ``LocalVolSurface`` instance.

        Raises
        ------
        ValueError
            If ``json`` is malformed, carries unknown fields, or violates the
            grid invariants of the constructor.

        Examples
        --------
        >>> from finstack_quant.models.volatility import LocalVolSurface
        >>> local = LocalVolSurface([1.0, 2.0], [100.0, 200.0], [0.1, 0.2, 0.3, 0.4])
        >>> LocalVolSurface.from_json(local.to_json()).local_vols
        [0.1, 0.2, 0.3, 0.4]
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON.

        Returns
        -------
        str
            Compact JSON object with ``expiries``, ``strikes`` and
            ``local_vols``; also the ``surface`` field of the ``"local_vol"``
            process spec.

        Raises
        ------
        ValueError
            If the value cannot be serialized to JSON.
        """
        ...

    def value(self, expiry: float, strike: float) -> float:
        """
        Return annualized local volatility at a time and underlying level.

        Calibrated rows are constant within each tenor bucket and linear in strike.
        Other grids interpolate bilinearly. All grids use flat extrapolation.

        Parameters
        ----------
        expiry : float
            Time in years from the valuation date.
        strike : float
            Level of the underlying in price units; in a simulation, the spot
            at that time.

        Returns
        -------
        float
            Local volatility as an annualized decimal; ``nan`` if either
            coordinate is ``nan``.

        Notes
        -----
        This method does not raise.

        Examples
        --------
        >>> from finstack_quant.models.volatility import LocalVolSurface
        >>> local = LocalVolSurface([1.0, 2.0], [100.0, 200.0], [0.1, 0.2, 0.3, 0.4])
        >>> assert abs(local.value(1.5, 150.0) - 0.25) < 1e-12
        >>> local.value(9.0, 50.0)
        0.3
        """
        ...

    @property
    def expiries(self) -> list[float]:
        """
        Expiry axis in years.

        Returns
        -------
        list[float]
            Strictly increasing expiries.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def strikes(self) -> list[float]:
        """
        Strike axis in price units of the underlying.

        Returns
        -------
        list[float]
            Strictly increasing positive strikes.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def local_vols(self) -> list[float]:
        """
        Local volatilities in row-major order.

        Returns
        -------
        list[float]
            Annualized decimals; the node of expiry ``i`` and strike ``j`` is
            at ``i * len(strikes) + j``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def grid_shape(self) -> tuple[int, int]:
        """
        Number of expiry rows and strike columns on the local volatility grid.

        Returns
        -------
        tuple[int, int]
            ``(len(expiries), len(strikes))``.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def to_arrow(self) -> ArrowTable:
        """
        Tabulate the local-volatility grid as a tidy :class:`~finstack_quant.core.table.ArrowTable`.

        Returns
        -------
        ArrowTable
            Tidy three-column table ``("expiry", "strike", "local_vol")`` ordered
            by expiry then strike (matching :meth:`~finstack_quant.core.market_data.VolSurface.to_arrow`).

        Raises
        ------
        ValueError
            If the grid dimensions are inconsistent.
        """
        ...

    def to_pandas(self) -> pd.DataFrame:
        """
        Tabulate the local-volatility grid as a tidy pandas ``DataFrame``.

        Returns
        -------
        pd.DataFrame
            Columns ``["expiry", "strike", "local_vol"]`` with one row per grid point.

        Raises
        ------
        ImportError
            If ``pandas`` is not installed.
        ValueError
            If the grid dimensions are inconsistent.

        Examples
        --------
        >>> from finstack_quant.models.volatility import LocalVolSurface
        >>> frame = LocalVolSurface([1.0, 2.0], [100.0, 200.0], [0.1, 0.2, 0.3, 0.4]).to_pandas()
        >>> (frame.shape, frame.columns.tolist())
        ((4, 3), ['expiry', 'strike', 'local_vol'])
        """
        ...

    def to_polars(self) -> pl.DataFrame:
        """
        Tabulate the local-volatility grid as a tidy Polars ``DataFrame``.

        Returns
        -------
        pl.DataFrame
            Columns ``["expiry", "strike", "local_vol"]`` with one row per grid point.

        Raises
        ------
        ImportError
            If ``polars`` is not installed.
        ValueError
            If the grid dimensions are inconsistent.
        """
        ...

    def to_pyarrow(self) -> Any:
        """
        Tabulate the local-volatility grid as a tidy ``pyarrow.Table``.

        Returns
        -------
        pyarrow.Table
            Columns ``["expiry", "strike", "local_vol"]`` with one row per grid point.

        Raises
        ------
        ImportError
            If ``pyarrow`` is not installed.
        ValueError
            If the grid dimensions are inconsistent.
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

class SviParams:
    """
    Gatheral SVI total-variance smile parameters.

    ``w(k) = a + b * (rho * (k - m) + sqrt((k - m)^2 + sigma^2))`` in
    log-moneyness ``k = ln(K / F)``. Construction validates the
    nonnegative minimum and the wing bounds ``b(1−rho) <= 2`` and
    ``b(1+rho) < 2``. These checks do not certify butterfly-free prices.

    Examples
    --------
    >>> from finstack_quant.models.volatility import SviParams
    >>> p = SviParams(0.04, 0.1, -0.3, 0.0, 0.2)
    >>> assert abs(p.implied_vol(0.0, 1.0) - 0.2449489742783178) < 1e-10

    Sources
    -------
    - Gatheral (2004): see docs/REFERENCES.md#gatheral-2004-svi
    - Gatheral-Jacquier (2014): see docs/REFERENCES.md#gatheral-jacquier-2014-svi
    """

    def __init__(self, a: float, b: float, rho: float, m: float, sigma: float) -> None:
        """
        Create validated SVI parameters.

        Parameters
        ----------
        a : float
            Overall total-variance level.
        b : float
            Wing slope (``>= 0``).
        rho : float
            Rotation / asymmetry in ``(-1, 1)``.
        m : float
            Log-moneyness translation of the minimum-variance point.
        sigma : float
            Vertex smoothing (``> 0``).

        Raises
        ------
        ValueError
            If a parameter is non-finite or violates the no-arbitrage
            conditions (``b >= 0``, ``sigma > 0``, ``|rho| < 1``, non-negative
            minimum variance, Roger Lee moment bound).

        Examples
        --------
        >>> from finstack_quant.models.volatility import SviParams
        >>> SviParams(0.04, 0.1, -0.3, 0.0, 0.2).b
        0.1
        """
        ...

    @property
    def a(self) -> float:
        """
        Overall total-variance level.

        Returns
        -------
        float
            SVI ``a``: the vertical shift of the total-variance curve, in total-variance units (``vol^2 * T``).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def b(self) -> float:
        """
        Wing slope of the SVI total-variance smile.

        Returns
        -------
        float
            SVI ``b`` (non-negative): controls the slope of both wings in total variance per unit log-moneyness.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def rho(self) -> float:
        """
        Rotation / asymmetry.

        Returns
        -------
        float
            SVI ``rho`` in ``(-1, 1)``: the skew parameter rotating the smile; negative values tilt variance toward low strikes.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def m(self) -> float:
        """
        Log-moneyness translation of the minimum-variance point.

        Returns
        -------
        float
            SVI ``m``: horizontal shift in log-moneyness ``k`` locating the smile minimum.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    @property
    def sigma(self) -> float:
        """
        Vertex smoothing.

        Returns
        -------
        float
            SVI ``sigma`` (positive): curvature at the vertex in log-moneyness units; larger values flatten the smile's minimum.

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def total_variance(self, k: float) -> float:
        """
        Total implied variance ``w(k) = vol^2 * T`` at log-moneyness ``k``.

        Parameters
        ----------
        k : float
            Log-moneyness ``ln(K / F)``.

        Returns
        -------
        float
            Dimensionless total variance. Does not raise.
        """
        ...

    def implied_vol(self, k: float, t: float) -> float:
        """
        Black implied volatility ``sqrt(w(k) / t)`` at log-moneyness ``k``.

        Parameters
        ----------
        k : float
            Log-moneyness ``ln(K / F)``.
        t : float
            Time to expiry in years (``> 0``).

        Returns
        -------
        float
            Annualized Black volatility as a decimal.

        Raises
        ------
        ValueError
            If ``t <= 0`` or the total variance at ``k`` is negative.
        """
        ...

    def durrleman_g(self, k: float) -> float:
        """
        Durrleman ``g(k)`` butterfly density function at log-moneyness ``k``.

        Parameters
        ----------
        k : float
            Log-moneyness ``ln(K / F)``.

        Returns
        -------
        float
            Sampled ``g(k)``, or negative infinity when variance is nonpositive.
            A negative value at positive variance indicates negative density.
            Does not raise.
        """
        ...

    def smile_table(self, strikes: Sequence[float], forward: float, t: float) -> ArrowTable:
        """
        Evaluate this slice by strike: log-moneyness, implied volatility and Durrleman's ``g``.

        Parameters
        ----------
        strikes : Sequence[float]
            Positive strikes in the forward's price units, in row order.
        forward : float
            Positive forward at the slice's expiry; each row's log-moneyness is
            ``ln(K / F)``.
        t : float
            Positive time to expiry in years.

        Returns
        -------
        ArrowTable
            One row per strike with columns ``strike``, ``log_moneyness``,
            ``vol`` (annualized Black volatility as a decimal) and
            ``durrleman_g``.

        Raises
        ------
        ValueError
            If a strike or the forward is not finite and positive, ``t`` is not
            positive, or a total variance is negative.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SviParams
        >>> table = SviParams(0.04, 0.1, -0.3, 0.0, 0.2).smile_table([100.0], 100.0, 1.0).to_pandas()
        >>> round(float(table["vol"].iloc[0]), 12), round(float(table["durrleman_g"].iloc[0]), 8)
        (0.244948974278, 1.24619375)
        """
        ...

    def to_json(self) -> str:
        """
        Serialize to compact JSON (``a, b, rho, m, sigma``).

        Returns
        -------
        str
            JSON object. Does not raise.
        """
        ...

    @staticmethod
    def from_json(json: str) -> SviParams:
        """
        Deserialize from JSON; validation runs on load.

        Parameters
        ----------
        json : str
            JSON object with ``a, b, rho, m, sigma``.

        Returns
        -------
        SviParams
            Validated parameters.

        Raises
        ------
        ValueError
            On malformed JSON or invalid parameters.

        Examples
        --------
        >>> from finstack_quant.models.volatility import SviParams
        >>> SviParams.from_json(SviParams(0.04, 0.1, -0.3, 0.0, 0.2).to_json()).a
        0.04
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

def calibrate_svi(
    strikes: list[float],
    vols: list[float],
    forward: float,
    expiry: float,
    max_vol_error: float,
) -> SviParams:
    """
    Calibrate SVI parameters to a market smile (Gatheral 2004).

    Parameters
    ----------
    strikes : list[float]
        Positive strikes (at least five).
    vols : list[float]
        Black implied vols (decimal) aligned one-for-one with ``strikes``.
    forward : float
        Positive forward at ``expiry``.
    expiry : float
        Positive time to expiry in years.
    max_vol_error : float
        Finite, nonnegative maximum absolute error at each strike in annual
        Black volatility, in decimal units (0.001 is 0.1 volatility points).

    Returns
    -------
    SviParams
        Fitted, validated parameters.

    Raises
    ------
    ValueError
        If lengths differ, fewer than five quotes are supplied, an input is
        outside its domain, the optimizer fails to converge, the fit
        violates the SVI shape constraints, a fitted volatility misses its
        quote by more than ``max_vol_error``, or the density scan is incomplete
        or samples a Durrleman factor below -1e-10. The scan covers the quoted
        log-moneyness range plus one log unit per wing; it does not certify
        the entire smile.

    Examples
    --------
    >>> from finstack_quant.models.volatility import calibrate_svi
    >>> strikes = [80.0, 90.0, 95.0, 100.0, 105.0, 110.0, 120.0]
    >>> vols = [0.30, 0.25, 0.22, 0.20, 0.21, 0.23, 0.28]
    >>> p = calibrate_svi(strikes, vols, 100.0, 1.0, 0.02)
    >>> # Independent least-squares fit of total variance by variable projection.
    >>> # Allow 1e-6 in annual volatility for differences in solver convergence.
    >>> import numpy as np
    >>> log_strikes = [
    ...     -0.2231435513142097,
    ...     -0.10536051565782628,
    ...     -0.05129329438755058,
    ...     0.0,
    ...     0.04879016416943205,
    ...     0.09531017980432493,
    ...     0.1823215567939546,
    ... ]
    >>> expected = [
    ...     0.300575891853403,
    ...     0.24781126838980036,
    ...     0.22142506592265984,
    ...     0.20102200345083263,
    ...     0.207593815513816,
    ...     0.2321314303675767,
    ...     0.2795077988200816,
    ... ]
    >>> fitted = [p.implied_vol(k, 1.0) for k in log_strikes]
    >>> np.testing.assert_allclose(fitted, expected, rtol=0, atol=1e-6)

    Sources
    -------
    - Gatheral (2004): see docs/REFERENCES.md#gatheral-2004-svi
    """
    ...
