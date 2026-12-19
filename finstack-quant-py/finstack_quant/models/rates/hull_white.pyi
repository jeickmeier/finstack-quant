"""Hull-White one-factor parameters and closed-form pricing kernels.

Product-independent equations of the Hull-White (1990) one-factor short-rate
model: the parameter set (:class:`HullWhiteParams`) and the scalar kernels for
convexity adjustments, bond-price volatility, zero-coupon bond options, the
caplet normal-vol proxy and cap/floor pricing. Quote preparation and fitting
live in :mod:`finstack_quant.calibration`.

Units: ``kappa`` is a mean-reversion speed in inverse years; ``sigma`` is a
short-rate volatility in absolute rate units per square-root year (``0.01`` =
100 bp/sqrt(yr)); times are year fractions; strikes are decimal rates.

Examples
--------
>>> from finstack_quant.models.rates.hull_white import hw_bond_vol
>>> assert abs(hw_bond_vol(0.05, 0.01, 0.0, 1.0, 2.0) - 0.009515267115656556) < 1e-12
"""

from __future__ import annotations

from typing import Any, Sequence

from finstack_quant.core.market_data import DiscountCurve

__all__ = [
    "HullWhiteParams",
    "hw1f_cap_floor_price",
    "hw1f_caplet_forward_rate_normal_vol",
    "hw1f_convexity_adjustment",
    "hw1f_zcb_option_price",
    "hw_bond_vol",
]

class HullWhiteParams:
    """Hull-White one-factor parameters with a piecewise-constant volatility schedule.

    Parameters
    ----------
    kappa : float
        Mean-reversion speed in inverse years; finite and non-negative.
    sigma : float
        Constant short-rate volatility in absolute rate units per
        square-root year; finite and non-negative. Use :meth:`piecewise` for a
        term structure of volatility.

    Raises
    ------
    ValueError
        If ``kappa`` or ``sigma`` is non-finite or negative.

    Examples
    --------
    >>> from finstack_quant.models.rates.hull_white import HullWhiteParams
    >>> params = HullWhiteParams(0.05, 0.01)
    >>> (params.kappa, params.get_sigma(0.5), params.get_times())
    (0.05, 0.01, [0.0])
    """

    def __init__(self, kappa: float, sigma: float) -> None: ...
    @classmethod
    def piecewise(cls, kappa: float, times: Sequence[float], values: Sequence[float]) -> HullWhiteParams:
        """Build parameters with a piecewise-constant volatility schedule.

        Parameters
        ----------
        kappa : float
            Mean-reversion speed in inverse years; finite and non-negative.
        times : Sequence[float]
            Strictly increasing knot times in years starting at ``0.0``.
        values : Sequence[float]
            Non-negative volatility per knot (absolute rate units per
            square-root year) applying from ``times[i]`` until the next knot,
            flat after the last knot.

        Returns
        -------
        HullWhiteParams
            Validated parameters.

        Raises
        ------
        ValueError
            If the schedule is empty, ragged, does not start at ``0.0``, is not
            strictly increasing, holds a negative value, or ``kappa`` is invalid.

        Examples
        --------
        >>> from finstack_quant.models.rates.hull_white import HullWhiteParams
        >>> HullWhiteParams.piecewise(0.05, [0.0, 1.0], [0.01, 0.012]).get_sigma(1.5)
        0.012
        """
        ...

    @property
    def kappa(self) -> float:
        """
        Mean-reversion speed of the short rate, in inverse years (1/y).

        Returns
        -------
        float
            The Hull-White ``kappa``; larger values pull the short rate back
            to its time-dependent mean faster (``0.05`` gives a half-life of
            approximately 13.86 years).

        Notes
        -----
        This accessor does not raise; it returns the stored value.
        """
        ...

    def get_times(self) -> list[float]:
        """
        Knot times of the piecewise-constant volatility schedule.

        Returns
        -------
        list[float]
            Strictly increasing segment starts in years from the model base date;
            ``[0.0]`` for a flat-volatility parameterisation.

        Notes
        -----
        This accessor does not raise; it returns the stored schedule.
        """
        ...

    def get_values(self) -> list[float]:
        """
        Short-rate volatility applying on each knot interval.

        Returns
        -------
        list[float]
            Absolute (normal) volatilities in rate units per square root of a
            year, aligned with :meth:`get_times`; ``0.01`` means 100 bp per
            square-root year. A single-element list for a flat schedule.

        Notes
        -----
        This accessor does not raise; it returns the stored schedule.
        """
        ...

    def get_sigma(self, t: float) -> float:
        """Return the short-rate volatility applying at time ``t``.

        Parameters
        ----------
        t : float
            Model time in years.

        Returns
        -------
        float
            Volatility in absolute rate units per square-root year.

        Raises
        ------
        ValueError
            If the model time is negative or non-finite.

        Examples
        --------
        >>> from finstack_quant.models.rates.hull_white import HullWhiteParams
        >>> HullWhiteParams(0.05, 0.01).get_sigma(3.0)
        0.01
        """
        ...

    def state_variance(self, t: float) -> float:
        """Return the variance of the centered short-rate state at ``t``.

        Parameters
        ----------
        t : float
            Model time in years.

        Returns
        -------
        float
            ``Var[x(t)]`` in rate units squared.

        Raises
        ------
        ValueError
            If the model time is negative or non-finite.
        RuntimeError
            If the integrated state variance is outside the representable range.

        Examples
        --------
        >>> from finstack_quant.models.rates.hull_white import HullWhiteParams
        >>> assert abs(HullWhiteParams(0.05, 0.01).state_variance(1.0) - 9.516258196404043e-05) < 1e-12
        """
        ...

    def state_covariance(self, left_time: float, right_time: float) -> float:
        """Return the covariance of the centered short-rate state at two times.

        Parameters
        ----------
        left_time : float
            First model time in years.
        right_time : float
            Second model time in years.

        Returns
        -------
        float
            Covariance in rate units squared; ``0.0`` when the earlier time is
            zero.

        Raises
        ------
        ValueError
            If either model time is negative or non-finite.
        RuntimeError
            If the requested covariance is outside the representable range.

        Examples
        --------
        >>> from finstack_quant.models.rates.hull_white import HullWhiteParams
        >>> HullWhiteParams(0.05, 0.01).state_covariance(0.0, 1.0)
        0.0
        """
        ...

    def bond_vol(self, t: float, expiry: float, maturity: float) -> float:
        """Return the ``maturity`` zero-coupon bond price volatility over ``[t, expiry]``.

        Parameters
        ----------
        t : float
            Valuation time in years (``>= 0``).
        expiry : float
            Option expiry in years (``>= t``).
        maturity : float
            Bond maturity in years (``>= expiry``).

        Returns
        -------
        float
            Total (not annualized) lognormal bond-price volatility.

        Raises
        ------
        ValueError
            If the time ordering ``t <= expiry <= maturity`` is violated or a
            time is negative/non-finite.
        RuntimeError
            If the requested bond volatility is outside the representable range.

        Examples
        --------
        >>> from finstack_quant.models.rates.hull_white import HullWhiteParams, hw_bond_vol
        >>> assert abs(HullWhiteParams(0.05, 0.01).bond_vol(0.0, 1.0, 2.0) - 0.009515267115656556) < 1e-14
        >>> assert abs(hw_bond_vol(0.05, 0.01, 0.0, 1.0, 2.0) - 0.009515267115656556) < 1e-14
        """
        ...

    def to_json(self) -> str:
        """Serialize to the canonical JSON wire format.

        Returns
        -------
        str
            JSON document with ``kappa`` and the ``volatility`` schedule.

        Raises
        ------
        ValueError
            If the parameters cannot be serialized to JSON (raised as
            ``"HullWhiteParams serialization failed"``).

        Examples
        --------
        >>> from finstack_quant.models.rates.hull_white import HullWhiteParams
        >>> params = HullWhiteParams(0.05, 0.01)
        >>> HullWhiteParams.from_json(params.to_json()) == params
        True
        """
        ...

    @staticmethod
    def from_json(json: str) -> HullWhiteParams:
        """Deserialize parameters produced by :meth:`to_json`.

        Parameters
        ----------
        json : str
            JSON document produced by :meth:`to_json`.

        Returns
        -------
        HullWhiteParams
            The reconstructed parameters.

        Raises
        ------
        ValueError
            If the payload is malformed or fails validation.

        Examples
        --------
        >>> from finstack_quant.models.rates.hull_white import HullWhiteParams
        >>> HullWhiteParams.from_json('{"kappa":0.05,"volatility":{"times":[0.0],"values":[0.01]}}').kappa
        0.05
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
    def __repr__(self) -> str: ...

def hw1f_convexity_adjustment(kappa: float, sigma: float, t_settle: float, t_end: float) -> float:
    """Approximate the simple-deposit futures-minus-forward bias under Hull-White.

    Parameters
    ----------
    kappa : float
        Finite non-negative mean-reversion speed in inverse years; zero uses
        the Ho-Lee limit.
    sigma : float
        Finite non-negative short-rate volatility in absolute decimal rate
        units per square-root year.
    t_settle : float
        Settlement/fixing time in years using the deposit day-count convention.
    t_end : float
        End of the accrual period on the same day-count basis; ``t_end -
        t_settle`` is the deposit accrual fraction.

    Returns
    -------
    float
        Approximate futures-minus-forward bias in decimal rate units; ``0.0``
        for non-positive fixing time or accrual. Non-finite inputs or negative
        ``kappa``/``sigma`` return ``NaN`` before degenerate-period handling.

    Notes
    -----
    This low-rate, small-variance approximation does not perform the exact
    conversion from a simple forward rate to a futures quote. The Ho-Lee
    limit is ``0.5 * sigma**2 * t_settle * (2*t_end - t_settle)``.
    This helper does not raise.

    Examples
    --------
    >>> from finstack_quant.models.rates.hull_white import hw1f_convexity_adjustment
    >>> assert abs(hw1f_convexity_adjustment(0.0, 0.01, 1.0, 2.0) - 0.00015) < 1e-12
    """
    ...

def hw_bond_vol(kappa: float, sigma: float, t: float, expiry: float, maturity: float) -> float:
    """Return the zero-coupon bond price volatility for constant Hull-White parameters.

    Parameters
    ----------
    kappa : float
        Mean-reversion speed in inverse years.
    sigma : float
        Short-rate volatility in absolute rate units per square-root year.
    t : float
        Valuation time in years.
    expiry : float
        Option expiry in years (``>= t``).
    maturity : float
        Bond maturity in years (``>= expiry``).

    Returns
    -------
    float
        Total (not annualized) lognormal bond-price volatility
        ``B(expiry, maturity) * sigma * sqrt(var)``.

    Raises
    ------
    ValueError
        If inputs are negative or nonfinite, or valuation, expiry and maturity are out of order.
    RuntimeError
        If the requested bond volatility is outside the representable range.

    Examples
    --------
    >>> from finstack_quant.models.rates.hull_white import hw_bond_vol
    >>> assert abs(hw_bond_vol(0.05, 0.01, 0.0, 1.0, 2.0) - 0.009515267115656556) < 1e-12
    """
    ...

def hw1f_zcb_option_price(
    p0_expiry: float,
    p0_maturity: float,
    strike: float,
    bond_vol: float,
    is_call: bool,
) -> float:
    """Return the Jamshidian closed-form price of a European zero-coupon bond option.

    Parameters
    ----------
    p0_expiry : float
        Positive finite discount factor to the option expiry.
    p0_maturity : float
        Positive finite discount factor to the bond maturity.
    strike : float
        Positive finite strike bond price per unit face.
    bond_vol : float
        Finite nonnegative total bond-price volatility from :func:`hw_bond_vol` or
        :meth:`HullWhiteParams.bond_vol`.
    is_call : bool
        ``True`` for a call on the bond, ``False`` for a put.

    Returns
    -------
    float
        Present value per unit face, equal to discounted intrinsic value at zero volatility.

    Raises
    ------
    ValueError
        If the discount factors or strike are nonpositive, volatility is negative or a number is nonfinite.
    RuntimeError
        If the discounted strike or premium is unrepresentable.

    Examples
    --------
    >>> from finstack_quant.models.rates.hull_white import hw1f_zcb_option_price
    >>> call = hw1f_zcb_option_price(0.98, 0.94, 0.96, 0.03, True)
    >>> put = hw1f_zcb_option_price(0.98, 0.94, 0.96, 0.03, False)
    >>> assert abs(call - 0.010859061834979415) < 1e-12
    >>> assert abs(put - 0.011659061834979426) < 1e-12
    """
    ...

def hw1f_caplet_forward_rate_normal_vol(kappa: float, sigma: float, t_fix: float, accrual: float) -> float:
    """Approximate caplet normal volatility from the annualized log bond-ratio deviation.

    Parameters
    ----------
    kappa : float
        Finite nonnegative mean-reversion speed in inverse years.
    sigma : float
        Finite nonnegative short-rate volatility in absolute rate units per square-root year.
    t_fix : float
        Finite nonnegative caplet fixing time in years.
    accrual : float
        Finite positive accrual fraction of the underlying rate in years.

    Returns
    -------
    float
        Normal volatility proxy in absolute rate units per square-root year.
        Zero fixing time or zero short-rate volatility gives ``0.0``.

    Raises
    ------
    ValueError
        If a parameter is negative or nonfinite, or the accrual fraction is zero.
    RuntimeError
        If the positive volatility is outside the representable range.

    Examples
    --------
    >>> from finstack_quant.models.rates.hull_white import hw1f_caplet_forward_rate_normal_vol
    >>> # Closed-form OU variance and three-month bond loading, evaluated at 48 digits.
    >>> vol = hw1f_caplet_forward_rate_normal_vol(0.05, 0.01, 1.0, 0.25)
    >>> assert abs(vol - 0.009694414737133921) < 1e-14
    """
    ...

def hw1f_cap_floor_price(
    params: HullWhiteParams,
    periods: Sequence[tuple[float, float, float, float, float]],
    strike: float,
    is_cap: bool,
    discount_curve: DiscountCurve,
    forward_curve: DiscountCurve,
) -> float:
    """Price a cap or floor as a sum of Hull-White caplets/floorlets.

    Parameters
    ----------
    params : HullWhiteParams
        Mean reversion and constant or piecewise constant annualized short-rate volatility.
    periods : Sequence[tuple[float, float, float, float, float]]
        One ``(fixing, start, end, payment, accrual)`` period per caplet. The four times use ACT/365F years from the discount curve base date; accrual is the index day-count fraction.
    strike : float
        Cap/floor strike as a decimal rate.
    is_cap : bool
        ``True`` prices a cap, ``False`` a floor.
    discount_curve : DiscountCurve
        Discounting curve queried at ``t_pay``.
    forward_curve : DiscountCurve
        Projection curve for forward rates. Pass ``discount_curve`` explicitly
        for single-curve pricing, or a distinct projection curve for two-curve pricing.

    Returns
    -------
    float
        Present value per unit notional. A caplet or floorlet with just time
        value rounds to zero below the binary64 rounding threshold.

    Raises
    ------
    ValueError
        If a period, strike, or curve lookup is invalid.
    RuntimeError
        If a price is nonfinite or a positive intrinsic value is lost.
    TypeError
        If either required curve is omitted, ``None``, or not a ``DiscountCurve``.

    Examples
    --------
    >>> import datetime
    >>> from finstack_quant.core.market_data import DiscountCurve
    >>> from finstack_quant.models.rates.hull_white import HullWhiteParams, hw1f_cap_floor_price
    >>> curve = DiscountCurve.flat("USD-OIS", datetime.date(2025, 1, 1), 0.03, "act_365f")
    >>> cap = hw1f_cap_floor_price(HullWhiteParams(0.05, 0.01), [(1.0, 1.0, 2.0, 2.0, 1.0)], 0.03, True, curve, curve)
    >>> floor = hw1f_cap_floor_price(
    ...     HullWhiteParams(0.05, 0.01), [(1.0, 1.0, 2.0, 2.0, 1.0)], 0.03, False, curve, curve
    ... )
    >>> # QuantLib 1.43 HullWhite bond put and call values per unit cap/floor notional.
    >>> assert abs(cap - 0.0039010163524638227) < 1e-12
    >>> assert abs(floor - 0.0034729523957318198) < 1e-12
    """
    ...
