"""Offline reference values for the six convertible-bond pricing-catalogue pins.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.convertible_reference``.
The script reads no file, writes no file and does not import the engine or
QuantLib; every input is a constant below. Arithmetic is 48-digit ``Decimal``
and each value is printed at full precision on its own labelled line.

Reproduces (test tolerance 1e-7 USD), in
``finstack-quant/valuations/tests/instruments/loan_facility_wire_keys.rs``:

- ``loan_facility_wire_keys.rs:197`` ``cb_base`` 1012.3287671232877
- ``loan_facility_wire_keys.rs:206`` ``cb_zero`` 1000.0
- ``loan_facility_wire_keys.rs:218`` ``cb_trigger`` 1079.9091590301367
- ``loan_facility_wire_keys.rs:230`` ``cb_trigger_lo`` 1111.2882211712107
- ``loan_facility_wire_keys.rs:244`` ``cb_cp100`` 1119.1994063789183
- ``loan_facility_wire_keys.rs:260`` ``cb_zero_cp`` 1069.1994063789183

Tool versions the numbers were produced with: Python 3.14.8 standard library
only (``decimal``, ``math.comb``), macOS arm64.

What is calculated, all on hard-coded inputs:

- A 200-step recombining binomial lattice for a stock starting at 1,000 with
  20% volatility over 275/365 years (ACT/365F), no drift and no discounting:
  the per-step up factor is ``u = exp(sqrt(0.2**2 * (275/365) / 200))``, the
  down factor ``1 / u`` and the up probability ``1 / (1 + u)``. Node
  probabilities are direct binomial terms, not a backward roll.
- ``cb_base`` is ``1000 + 50 * 90/365`` and ``cb_zero`` is the literal 1,000;
  neither involves the lattice.
- ``cb_cp100`` and ``cb_zero_cp`` add to 1,050 and to 1,000 the terminal
  expectation of ``stock - 1000`` over nodes strictly above 1,000, plus a
  correction ``1000 * (u*u - 1) / 12`` times the probability of the central
  terminal node.
- ``cb_trigger`` (trigger 1,300) and ``cb_trigger_lo`` (trigger 1,100) add to
  1,050 the probability-weighted terminal excess over nodes at or above the
  trigger and, at each earlier step where the lowest node at or above the
  trigger has a positive exercise gain, a two-node smoothed gain at that node
  and the one above it. The exercise gain at a node is
  ``stock - 1000 - (expected later excess) - coupon``, with coupon
  ``50 * 184/365`` from step 66 on and 50 before it. The trigger is tested
  node by node at each step, not over a rolling window of observations.

Hard-coded modelling choices, none read from the instrument or solved for:
the 200 steps, the 275, 90 and 184 day counts, the step-66 coupon switch,
the 1,050 and 50 cash amounts, the ``/12`` central-node term, and the
``/24`` two-node smoothing with slope ``min(2 * gain, gain - gain_above)``.
"""

from decimal import Decimal, getcontext
from math import comb

getcontext().prec = 48

STEPS = 200
CENTRAL_NODE = 100
PAR = 1000
COUPON_SWITCH_STEP = 66
TRIGGERS = (("cb_trigger", 1300), ("cb_trigger_lo", 1100))


def lattice() -> tuple[Decimal, Decimal]:
    """Per-step up factor and up probability of the 200-step lattice."""
    step_deviation = (Decimal(".2") ** 2 * (Decimal(275) / 365) / 200).sqrt()
    up = step_deviation.exp()
    probability = 1 / (1 + up)
    return up, probability


def terminal_stock(up: Decimal) -> list[Decimal]:
    """Stock price at each of the 201 terminal nodes, lowest first."""
    return [1000 * up ** (2 * node - 200) for node in range(201)]


def terminal_premium(up: Decimal, probability: Decimal, stock: list[Decimal], barrier: int) -> Decimal:
    """Expected terminal ``stock - 1000`` above ``barrier`` plus the central-node correction, in USD."""
    weights = [comb(200, node) * probability**node * (1 - probability) ** (200 - node) for node in range(201)]
    premium = sum(weight * (price - 1000) for price, weight in zip(stock, weights, strict=True) if price > barrier)
    if barrier == PAR:
        # Central-node terminal term at the money, coefficient 1/12.
        premium += 1000 * (up * up - 1) / 12 * weights[CENTRAL_NODE]
    return premium


def later_excess(
    probabilities: list[list[Decimal]], excess: list[tuple[int, int, Decimal]], step: int, node: int
) -> Decimal:
    """Expected value at (``step``, ``node``) of the excess entries recorded at later steps."""
    return sum(
        probabilities[later - step][target - node] * amount
        for later, target, amount in excess
        if later > step and 0 <= target - node <= later - step
    )


def triggered_value(up: Decimal, probability: Decimal, stock: list[Decimal], trigger: int) -> tuple[Decimal, int]:
    """Value in USD with exercise at or above ``trigger``, and the count of early exercise entries."""
    probabilities = [
        [comb(step, node) * probability**node * (1 - probability) ** (step - node) for node in range(step + 1)]
        for step in range(201)
    ]
    excess = [(200, node, price - 1000) for node, price in enumerate(stock) if price >= trigger]
    coupons = 50 * Decimal(184) / 365
    for step in range(199, -1, -1):
        gains = []
        for node in range(step, -1, -1):
            price = 1000 * up ** (2 * node - step)
            if price < trigger:
                break
            europe = later_excess(probabilities, excess, step, node)
            gain = price - 1000 - europe - (coupons if step >= COUPON_SWITCH_STEP else 50)
            gains.append((step, node, gain))
        if gains and gains[-1][-1] > 0:
            # Exercise at the lowest eligible node only, spread over that node
            # and the one above it with zero-mean 1/24 terms and an edge fade.
            crossing, crossing_gain = gains[-1][1:]
            if not all(row[-1] < 0 for row in gains[:-1]):
                raise RuntimeError("a node above the lowest eligible node has a non-negative exercise gain")
            gain_above = gains[-2][-1]
            theta = crossing_gain / (crossing_gain - gain_above)
            slope = min(2 * crossing_gain, crossing_gain - gain_above)
            offset = theta - Decimal(".5")
            excess.append((
                step,
                crossing,
                crossing_gain + slope * (max(Decimal(0), -offset) ** 2 / 2 - (1 - theta) / 24),
            ))
            excess.append((step, crossing + 1, slope * (max(Decimal(0), offset) ** 2 / 2 - theta / 24)))
    value = 1050 + sum(probabilities[step][node] * amount for step, node, amount in excess)
    early_entries = sum(step < STEPS and amount > 0 for step, _, amount in excess)
    return value, early_entries


def main() -> None:
    """Print every reference value, one labelled line each."""
    up, probability = lattice()
    stock = terminal_stock(up)
    print(f"cb_base PV (USD): {1000 + 50 * Decimal(90) / 365}")
    print(f"cb_zero PV (USD): {1000}")
    premium = terminal_premium(up, probability, stock, PAR)
    print(f"terminal conversion premium above barrier {PAR} (USD): {premium}")
    print(f"cb_cp100 PV (USD): {1050 + premium}")
    print(f"cb_zero_cp PV (USD): {1000 + premium}")
    for name, trigger in TRIGGERS:
        value, early_entries = triggered_value(up, probability, stock, trigger)
        print(f"{name} PV, price trigger {trigger} (USD): {value}")
        print(f"{name} early exercise entries, price trigger {trigger} (count): {early_entries}")


if __name__ == "__main__":
    main()
