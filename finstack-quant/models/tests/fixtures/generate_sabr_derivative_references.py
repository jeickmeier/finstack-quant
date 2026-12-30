"""Generate independent SABR derivative pins with 80-digit Decimal differences.

These references differentiate the exact CEV distance with Hagan midpoint
correction selected by MODELS-ANALYTIC-13. They do not import production
code or use its analytic derivatives. Interior derivatives use central
h=1e-25 differences; fit-bound derivatives use inward h=1e-18 differences.
Run with PYTHONPATH=. uv run --no-sync python <this file> from the repo root.
"""

from collections.abc import Callable
from decimal import Decimal, localcontext
from itertools import product
import json
from pathlib import Path
from typing import Any

from goldens.generators.academic.sabr_smile_reference import chi, sabr_vol

UNIT_PANELS = Path(__file__).resolve().parents[2] / "src/volatility/tests"
type JsonRow = list[Any]


def ratio(z: Decimal, rho: Decimal) -> Decimal:
    """Evaluate the single skew ratio for all quote conventions."""
    return z / chi(z, rho)


def vol(alpha: Decimal, beta: Decimal, nu: Decimal, rho: Decimal, forward: Decimal, strike: Decimal) -> Decimal:
    """Evaluate a two-year SABR volatility at fixed forward and strike."""
    # The reference grid samples Normal at beta zero and Black elsewhere.
    return sabr_vol((alpha, beta, nu, rho), forward, strike, 2, normal=beta == 0)


GradientCase = list[float | list[float]]


def gradient_case(values: list[Decimal], *, inward: bool = False) -> GradientCase | None:
    """Differentiate valid volatility cases; return alpha/nu/rho partials."""
    if vol(*values) <= 0:
        return None
    derivatives = []
    for index in [0, 2, 3]:
        step = Decimal("1e-18" if inward and index != 0 else "1e-25")
        up = list(values)
        down = list(values)
        if inward and index != 0:
            if (index == 2 and values[index] == 2) or (index == 3 and values[index] > 0):
                step = -step
            up[index] += step
            derivative = (vol(*up) - vol(*values)) / step
        else:
            up[index] += step
            down[index] -= step
            derivative = (vol(*up) - vol(*down)) / (2 * step)
        derivatives.append(float(derivative))
    return [*[float(value) for value in values], derivatives]


def seam_references() -> tuple[list[list[float]], list[list[float]]]:
    """Retain samples around the retired branch seams to test continuity."""
    h = Decimal("1e-25")
    chi_rows: list[list[float]] = []
    ratio_rows: list[list[float]] = []
    for cutoff, side, sign, correlation in product(
        ["1e-6", "1e-5", "1e-3"], ["0.99999999", "1.00000001"], [-1, 1], ["-0.99", "0", "0.99"]
    ):
        z = Decimal(cutoff) * Decimal(side) * sign
        rho = Decimal(correlation)
        if cutoff != "1e-6":
            chi_rows.append([
                float(z),
                float(rho),
                float((chi(z + h, rho) - chi(z - h, rho)) / (2 * h)),
                float((chi(z, rho + h) - chi(z, rho - h)) / (2 * h)),
            ])
        ratio_rows.append([
            float(z),
            float(rho),
            float((ratio(z + h, rho) - ratio(z - h, rho)) / (2 * h)),
            float((ratio(z, rho + h) - ratio(z, rho - h)) / (2 * h)),
        ])
    return chi_rows, ratio_rows


def gradient_references() -> tuple[list[GradientCase], list[GradientCase]]:
    """Cover beta limits, small nu, ATM wings, and inward parameter bounds."""
    grid: list[GradientCase] = []
    boundaries: list[GradientCase] = []
    for strings in product(
        ["0", "0.00005", "0.0001", "0.5", "0.99995", "1"],
        ["0.02", "0.3"],
        ["0.0011", "0.5", "1.999"],
        ["-0.989", "-0.3", "0", "0.989"],
        ["-0.5", "-1e-4", "-1e-7", "0", "1e-7", "1e-4", "0.5"],
    ):
        beta, alpha, nu, rho, relative = map(Decimal, strings)
        case = gradient_case([alpha, beta, nu, rho, Decimal("0.02"), Decimal("0.02") * (1 + relative)])
        if case is not None:
            grid.append(case)
    for strings in product(["0", "0.5", "1"], ["0.001", "2"], ["-0.99", "0.99"], ["0.005", "0.01", "0.02"]):
        beta, nu, rho, strike = map(Decimal, strings)
        case = gradient_case([Decimal("0.1"), beta, nu, rho, Decimal("0.01"), strike], inward=True)
        if case is not None:
            boundaries.append(case)
    return grid, boundaries


def write_unit_panel(name: str, transform: Callable[[JsonRow], JsonRow | None]) -> None:
    """Replace only independently calculated targets, retaining the panel's inputs."""
    path = UNIT_PANELS / f"sabr_{name}.json"
    rows = (transform(row) for row in json.loads(path.read_text()))
    path.write_text("[\n" + ",\n".join(json.dumps(row, separators=(",", ":")) for row in rows) + "\n]\n")


def optional_vol(
    parameters: tuple[float, float, float, float], forward: float, strike: float, expiry: float, shift: float = 0
) -> float | None:
    """Record a null when a coordinate or the time bracket is inadmissible."""
    try:
        q = sabr_vol(parameters, forward, strike, expiry, shift=shift, normal=parameters[1] == 0)
    except ValueError:
        return None
    return float(q) if q > 0 else None


def write_unit_panels() -> None:
    """Recalculate fixed prepared, gradient, fit and transformed Jacobian targets."""

    def prepared(row: JsonRow) -> JsonRow:
        a, b, n, r, raw, displaced = row
        for f, shift, panel in [(0.02, 0, raw), (-0.01, 0.03, displaced)]:
            k = float(panel[0])
            panel[1] = [optional_vol((a, b, n, r), f, k, t, shift) for t in (0.01, 1, 10)]
        return row

    def stability(row: JsonRow) -> JsonRow:
        b, shift, f, k, t, _ = row
        row[-1] = optional_vol((0.03, b, 0.45, -0.25), f, k, t, shift or 0)
        return row

    def fits(row: JsonRow) -> JsonRow:
        beta, alpha, shift, forward, observed, off_grid = row
        for panel in (observed, off_grid):
            for quote in panel:
                quote[1] = optional_vol((alpha, beta, 0.5, -0.3), forward, quote[0], 2, shift or 0)
        return row

    def jacobians(row: JsonRow) -> JsonRow:
        beta, x, _ = row
        h = Decimal("1e-20")
        m, maximum, bound = map(Decimal, ("0.001", "2", "0.99"))

        def transformed(x: list[Decimal], strike: str) -> Decimal:
            a, n, r = (v.exp() for v in x)
            n = m + (maximum - m) * n / (1 + n)
            r = -bound + 2 * bound * r / (1 + r)
            return vol(a, Decimal(beta), n, r, Decimal("0.01"), Decimal(strike))

        x = list(map(Decimal, x))
        derivatives = []
        for strike, weight in zip(
            ("0.005", "0.009999999", "0.01", "0.010000001", "0.02"), (0.25, 0.5, 1, 0.5, 0.25), strict=True
        ):
            if transformed(x, strike) <= 0:
                return [beta, row[1], None]
            for index in range(3):
                up, down = x.copy(), x.copy()
                up[index] += h
                down[index] -= h
                derivatives.append(
                    float(Decimal(weight) * (transformed(up, strike) - transformed(down, strike)) / (2 * h))
                )
        return [beta, row[1], derivatives]

    for name, generate_row in [
        ("prepared", prepared),
        ("stability", stability),
        ("fits", fits),
        ("jacobians", jacobians),
        ("gradients", lambda row: gradient_case(list(map(Decimal, row[:6])))),
        (
            "seams",
            lambda row: [
                *row[:2],
                float(chi(*map(Decimal, row[:2]))),
                float(1 / (1 - 2 * Decimal(row[0]) * Decimal(row[1]) + Decimal(row[0]) ** 2).sqrt()),
            ],
        ),
    ]:
        write_unit_panel(name, generate_row)


def generate() -> dict[str, object]:
    """Build reproducible derivative fixtures without production code imports."""
    with localcontext() as context:
        context.prec = 80
        chi_rows, ratio_rows = seam_references()
        grid, boundaries = gradient_references()
        return {
            "precision_digits": 80,
            "central_step": "1e-25",
            "inward_step": "1e-18",
            "chi": chi_rows,
            "ratio": ratio_rows,
            "grid": grid,
            "boundaries": boundaries,
        }


if __name__ == "__main__":
    destination = Path(__file__).with_name("sabr_derivative_references.json")
    destination.write_text(json.dumps(generate(), indent=2) + "\n")
    with localcontext() as context:
        context.prec = 80
        write_unit_panels()
