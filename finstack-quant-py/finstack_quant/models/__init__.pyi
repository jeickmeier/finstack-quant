"""Reusable analytical, numerical, volatility, Fourier, and stochastic models.

The root namespace contains model-family functions and classes. Correlation,
credit, Monte Carlo, and rates APIs are grouped under the matching submodules.

Examples
--------
>>> from finstack_quant.models import bs_price
>>> premium = bs_price(
...     dict(
...         spot=100.0,
...         strike=100.0,
...         rate=0.05,
...         dividend_yield=0.0,
...         volatility=0.2,
...         time_to_expiry=1.0,
...         option_type="call",
...     )
... )
>>> assert abs(premium - 10.450583572185565) < 1e-10
"""

from finstack_quant.models import capture as capture
from finstack_quant.models import correlation as correlation
from finstack_quant.models import credit as credit
from finstack_quant.models import factor as factor
from finstack_quant.models import liquidity as liquidity
from finstack_quant.models import monte_carlo as monte_carlo
from finstack_quant.models import rates as rates
from finstack_quant.models import volatility as volatility
from finstack_quant.models._closed_form import (
    BsGreeks as BsGreeks,
    DeltaHedgeLedger as DeltaHedgeLedger,
    DeltaHedgeRow as DeltaHedgeRow,
    ForwardGreeks as ForwardGreeks,
    OptionCalculationResult as OptionCalculationResult,
    OptionContractParams as OptionContractParams,
    HestonParams as HestonParams,
    OptionMarketParams as OptionMarketParams,
    asian_option_price as asian_option_price,
    bachelier_greeks as bachelier_greeks,
    bachelier_price as bachelier_price,
    barrier_option_price as barrier_option_price,
    black76_greeks as black76_greeks,
    black76_price as black76_price,
    black_shifted_price as black_shifted_price,
    black_shifted_greeks as black_shifted_greeks,
    bs_greeks as bs_greeks,
    implied_vol as implied_vol,
    bs_price as bs_price,
    bs_price_many as bs_price_many,
    bs_greeks_many as bs_greeks_many,
    delta_hedge as delta_hedge,
    heston_price as heston_price,
    satisfies_feller as satisfies_feller,
    lookback_option_price as lookback_option_price,
    option_calculation as option_calculation,
    quanto_option_price as quanto_option_price,
    vanilla_expiry_payoff as vanilla_expiry_payoff,
    vanilla_expiry_payoff_curve as vanilla_expiry_payoff_curve,
)
from finstack_quant.models._fourier import (
    bs_cos_price as bs_cos_price,
    merton_jump_cos_price as merton_jump_cos_price,
    vg_cos_price as vg_cos_price,
)

__all__ = [
    "BsGreeks",
    "DeltaHedgeLedger",
    "DeltaHedgeRow",
    "ForwardGreeks",
    "OptionCalculationResult",
    "OptionContractParams",
    "HestonParams",
    "OptionMarketParams",
    "asian_option_price",
    "bachelier_greeks",
    "bachelier_price",
    "barrier_option_price",
    "black76_greeks",
    "black76_price",
    "black_shifted_price",
    "black_shifted_greeks",
    "bs_cos_price",
    "bs_greeks",
    "implied_vol",
    "bs_price",
    "bs_price_many",
    "bs_greeks_many",
    "capture",
    "correlation",
    "credit",
    "delta_hedge",
    "factor",
    "heston_price",
    "satisfies_feller",
    "liquidity",
    "lookback_option_price",
    "merton_jump_cos_price",
    "monte_carlo",
    "option_calculation",
    "quanto_option_price",
    "rates",
    "vanilla_expiry_payoff",
    "vanilla_expiry_payoff_curve",
    "vg_cos_price",
    "volatility",
]
