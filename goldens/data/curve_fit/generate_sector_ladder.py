"""Recompute the expected values of ``sector_ladder.json`` from its inputs.

Run from the repository root::

    uv run --no-project --with scipy==1.18.1 python goldens/data/curve_fit/generate_sector_ladder.py

The file holds one table of synthetic spreads and four specs. For each spec the
script finds the Huber minimum without reweighting: SciPy supplies the natural
cubic basis and a first minimum, and one linear solve on the quadratic pieces and
binding rows that it identifies gives the exact one. The script then checks that
the solution stays on those pieces and that the binding rows have multipliers of
the right sign. It imports nothing from the engine.
"""

from __future__ import annotations

from dataclasses import dataclass
from itertools import pairwise
import json
import math
from pathlib import Path
from typing import Any

import numpy as np
from scipy.interpolate import CubicSpline
from scipy.linalg import block_diag, null_space
from scipy.optimize import minimize, nnls

OUT = Path(__file__).resolve().parent / "sector_ladder.json"
SECTORS = ("FIN", "TECH", "UTIL")
FITTED = ("A", "BBB")
Vector = np.ndarray


class Spline:
    """Natural cubic in its knot values, linear beyond the knots."""

    def __init__(self, knots: list[float]) -> None:
        """Set up the cardinal functions on ``knots``."""
        self.knots = np.array(knots, dtype=float)
        self.cardinal = CubicSpline(self.knots, np.eye(len(knots)), bc_type="natural")

    def rows(self, x: Any) -> Vector:
        """Design rows at ``x``."""
        x = np.atleast_1d(np.asarray(x, dtype=float))
        inside = np.clip(x, self.knots[0], self.knots[-1])
        return self.cardinal(inside) + (x - inside)[:, None] * self.cardinal(inside, 1)

    def curvature(self) -> Vector:
        """Integrated product of second derivatives, exact by two-point Gauss."""
        middle = (self.knots[1:] + self.knots[:-1]) / 2
        half = np.diff(self.knots) / 2
        total = np.zeros((len(self.knots),) * 2)
        for sign in (-1, 1):
            second = self.cardinal(middle + sign * half / math.sqrt(3), 2)
            total += second.T @ (half[:, None] * second)
        return total


@dataclass
class Cohort:
    """Rows of one rating with weights rescaled to the effective sample size."""

    x: Vector
    z: Vector
    sector: Vector
    raw: Vector
    spline: Spline

    @property
    def weight(self) -> Vector:
        """Weights that sum to the Kish effective sample size."""
        return self.raw * self.raw.sum() / (self.raw**2).sum()

    def clamp(self, x: Any) -> Vector:
        """``x`` held inside the cohort's own range."""
        return np.clip(x, self.x.min(), self.x.max())


def weighted_median(values: Vector, weights: Vector) -> float:
    """Smallest value with at least half the weight at or below it."""
    order = np.argsort(values, kind="stable")
    return float(values[order][np.searchsorted(np.cumsum(weights[order]), 0.5 * weights.sum())])


def effect_basis(sector: Vector, weights: Vector) -> Vector:
    """Orthonormal basis, by sector, of effects whose weighted mean is zero."""
    share = np.array([weights[sector == name].sum() for name in SECTORS])
    held = share > 0
    basis = np.zeros((len(SECTORS), held.sum() - 1))
    basis[held] = null_space(share[held][None, :])
    return basis


def indicator(sector: Vector) -> Vector:
    """One column per sector."""
    return np.array([[float(name == level) for level in SECTORS] for name in sector])


class Problem:
    """Cohorts fitted together, with sector effects that they share or a lone cohort's own."""

    def __init__(self, cohorts: list[Cohort], curvature: list[float], ridge: float, loss: dict[str, Any]) -> None:
        """Stack the cohorts and freeze their Huber gates."""
        self.cohorts = cohorts
        self.sizes = [len(cohort.spline.knots) for cohort in cohorts]
        self.starts = np.cumsum([0, *self.sizes])
        sector = np.concatenate([cohort.sector for cohort in cohorts])
        self.weight = np.concatenate([cohort.weight for cohort in cohorts])
        self.z = np.concatenate([cohort.z for cohort in cohorts])
        self.owner = np.repeat(np.arange(len(cohorts)), [len(cohort.x) for cohort in cohorts])
        self.basis = effect_basis(sector, self.weight)
        self.design = np.hstack([
            block_diag(*(cohort.spline.rows(cohort.x) for cohort in cohorts)),
            indicator(sector) @ self.basis,
        ])
        penalties = [amount * cohort.spline.curvature() for amount, cohort in zip(curvature, cohorts, strict=True)]
        self.penalty = block_diag(*penalties, ridge * np.eye(self.basis.shape[1]))
        self.scales, self.gates = self.burn_in(loss)

    def solve(self, robust: Vector) -> Vector:
        """Penalized weighted least squares."""
        weighted = self.design.T * (self.weight * robust)
        return np.linalg.solve(weighted @ self.design + self.penalty, weighted @ self.z)

    def burn_in(self, loss: dict[str, Any]) -> tuple[list[float], list[float]]:
        """Scale and Huber gate by cohort after the stated number of reweighted solves."""

        def scales(theta: Vector) -> list[float]:
            residual = self.z - self.design @ theta
            found = []
            for index, cohort in enumerate(self.cohorts):
                own = residual[self.owner == index]
                center = weighted_median(own, cohort.weight)
                found.append(1.4826 * weighted_median(np.abs(own - center), cohort.weight))
            return found

        def gates(found: list[float]) -> list[float]:
            return [max(loss["floor"], loss["multiple"] * scale) for scale in found]

        theta = self.solve(np.ones(len(self.z)))
        found = scales(theta)
        for _ in range(loss["burn_in"]):
            residual = np.abs(self.z - self.design @ theta)
            theta = self.solve(np.minimum(1, np.array(gates(found))[self.owner] / residual))
            found = scales(theta)
        self.start = theta
        return found, gates(found)

    def minimum(self, rows: Vector, bounds: Vector) -> tuple[Vector, Vector, Vector]:
        """Coefficients, binding rows and multipliers of the Huber minimum under ``rows @ theta >= bounds``."""
        gate = np.array(self.gates)[self.owner]

        def objective(theta: Vector) -> float:
            size = np.abs(self.z - self.design @ theta)
            loss = np.where(size <= gate, 0.5 * size**2, gate * (size - 0.5 * gate))
            return float(self.weight @ loss + 0.5 * theta @ self.penalty @ theta)

        def gradient(theta: Vector) -> Vector:
            score = np.clip(self.z - self.design @ theta, -gate, gate)
            return self.penalty @ theta - self.design.T @ (self.weight * score)

        constraints = [{"type": "ineq", "fun": lambda t: rows @ t - bounds, "jac": lambda _: rows}] if len(rows) else []
        first = minimize(
            objective,
            self.start,
            jac=gradient,
            method="SLSQP",
            constraints=constraints,
            options={"ftol": 1e-15, "maxiter": 1000},
        ).x
        binding = np.flatnonzero(rows @ first - bounds < 1e-5) if len(rows) else np.empty(0, dtype=int)
        active, theta = rows[binding], first
        for _ in range(50):
            # On fixed pieces the gradient is linear: capped rows contribute a constant.
            residual = self.z - self.design @ theta
            inside = np.abs(residual) <= gate
            weighted = self.design.T * (self.weight * inside)
            capped = self.design.T @ (self.weight * np.where(inside, 0, np.sign(residual) * gate))
            matrix = weighted @ self.design + self.penalty
            system = np.block([[matrix, active.T], [active, np.zeros((len(active),) * 2)]])
            target = np.concatenate([weighted @ self.z + capped, bounds[binding]])
            theta = np.linalg.lstsq(system, target, rcond=None)[0][: len(matrix)]
            if np.array_equal(inside, np.abs(self.z - self.design @ theta) <= gate):
                break
        else:
            raise ValueError("the quadratic pieces did not settle")
        force = gradient(theta)
        multipliers, miss = nnls(active.T, force) if len(active) else (np.empty(0), float(np.linalg.norm(force)))
        if miss > 1e-9 or (len(rows) and (rows @ theta - bounds).min() < -1e-9):
            raise ValueError(f"not the constrained minimum: {miss}")
        return theta, binding, multipliers

    def row(self, index: int, x: float, sector: str | None) -> Vector:
        """Row that serves cohort ``index`` at ``x`` with the effect of ``sector``."""
        cohort = self.cohorts[index]
        out = np.zeros(self.design.shape[1])
        out[self.starts[index] : self.starts[index + 1]] = cohort.spline.rows(cohort.clamp(x))[0]
        if sector in SECTORS:
            out[self.starts[-1] :] = self.basis[SECTORS.index(sector)]
        return out

    def freedom(self, theta: Vector) -> list[float]:
        """Trace of the weighted smoother on each cohort's coefficients and on the effects."""
        size = np.abs(self.z - self.design @ theta)
        robust = np.minimum(1, np.array(self.gates)[self.owner] / size)
        gram = (self.design.T * (self.weight * robust)) @ self.design
        diagonal = np.diag(np.linalg.solve(gram + self.penalty, gram))
        return [float(diagonal[a:b].sum()) for a, b in zip([*self.starts], [*self.starts[1:], None], strict=True)]


def stepped_union(first: Cohort, second: Cohort, step: float) -> list[float]:
    """Ends, range limits, knots and regular steps over the union of two ranges."""
    limits = [value for cohort in (first, second) for value in (cohort.x.min(), cohort.x.max())]
    low, high = min(limits), max(limits)
    marks = [*limits, *first.spline.knots, *second.spline.knots]
    marks += [low + step * count for count in range(int((high - low) / step) + 1)]
    grid: list[float] = []
    for value in sorted(float(mark) for mark in marks if low <= mark <= high):
        if not grid or value - grid[-1] > 1e-6 * (high - low):
            grid.append(value)
    return grid


def rating_constraints(problem: Problem, spec: dict[str, Any]) -> tuple[Vector, Vector, list[float]]:
    """Rows and bounds of the ladder, the rising curve and the sector premium, in that order."""
    ladder, _, premium = spec["constraints"]
    a, bbb = problem.cohorts
    step = ladder["grid"]["points"]["step"]
    union, own = stepped_union(a, bbb, step), stepped_union(a, a, step)
    at = premium["grid"]["points"]["values"][0]
    rows = [problem.row(1, x, "FIN") - problem.row(0, x, "FIN") for x in union]
    rows += [problem.row(0, high, "FIN") - problem.row(0, low, "FIN") for low, high in pairwise(own)]
    rows.append(problem.row(0, at, "UTIL") - problem.row(0, at, "TECH"))
    bounds = [ladder["gap"]] * len(union) + [0.0] * (len(own) - 1) + [premium["gap"]]
    return np.array(rows), np.array(bounds), union


def support_knots(x: Vector, rule: dict[str, Any]) -> list[float]:
    """Candidates inside the range of ``x`` whose midpoint cells hold enough rows."""
    candidates = np.array(rule["candidates"])
    cells = np.searchsorted((candidates[1:] + candidates[:-1]) / 2, x, side="right")
    counts = np.bincount(cells, minlength=len(candidates))
    kept = (counts >= rule["min_count"]) & (candidates >= x.min()) & (candidates <= x.max())
    return candidates[kept].tolist()


def controls(inputs: dict[str, Any], spec: dict[str, Any]) -> dict[str, Any]:
    """Expected values of one spec."""
    table = {column["name"]: np.array(column["data"]["values"]) for column in inputs["data"]["columns"]}
    probe = {column["name"]: column["data"]["values"] for column in inputs["probe"]["columns"]}
    rule = spec["terms"][0]["knots"]
    cohorts = []
    for name in FITTED:
        own = table["rating"] == name
        x = table["duration"][own]
        knots = rule["values"] if rule["kind"] == "fixed" else support_knots(x, rule)
        cohorts.append(Cohort(x, table["spread"][own], table["sector"][own], table["weight"][own], Spline(knots)))
    amounts = spec["search"]["values"]
    curvature = [amounts["lambda_s"]["per_cohort"][name] for name in FITTED]
    ridge = amounts["lambda_a"]["scalar"]
    joint = spec["cohort"]["mode"] == "joint"
    if joint:
        problems = [Problem(cohorts, curvature, ridge, spec["loss"])]
    else:
        problems = [
            Problem([own], [amount], ridge, spec["loss"]) for own, amount in zip(cohorts, curvature, strict=True)
        ]
    held: dict[str, Any] = {}
    solutions = []
    for problem in problems:
        rows, bounds, union = np.empty((0, problem.design.shape[1])), np.empty(0), []
        if spec["constraints"]:
            rows, bounds, union = rating_constraints(problem, spec)
        theta, binding, multipliers = problem.minimum(rows, bounds)
        if spec["constraints"]:
            held = {
                "active": [union[index] for index in binding if index < len(union)],
                "premium_mu": float(multipliers[-1]),
            }
        solutions.append(theta)

    # Problem and position of each cohort.
    places = [(problems[0], solutions[0], i) if joint else (problems[i], solutions[i], 0) for i in range(2)]

    def value(cohort: str, x: float, sector: str | None) -> float:
        problem, theta, index = places[FITTED.index(cohort)]
        return float(problem.row(index, x, sector) @ theta)

    nodes, effects, freedom = [], [], []
    for problem, theta, index in places:
        own = problem.cohorts[index]
        block = theta[problem.starts[index] : problem.starts[index + 1]]
        marks = sorted({*own.spline.knots.tolist(), float(own.x.min()), float(own.x.max())})
        nodes.append((own.spline.rows(marks) @ block).tolist())
        by_sector = problem.basis @ theta[problem.starts[-1] :]
        effects.append(by_sector[np.abs(problem.basis).sum(axis=1) > 0].tolist())
        parts = problem.freedom(theta)
        freedom.append(parts[index] if joint else sum(parts))
    result = {
        "predictions": [value(*row) for row in zip(probe["rating"], probe["duration"], probe["sector"], strict=True)],
        "scales": [scale for problem in problems for scale in problem.scales],
        "thresholds": [gate for problem in problems for gate in problem.gates],
        "nodes": nodes,
        "effects": effects,
        "df": freedom,
        "shared_df": problems[0].freedom(solutions[0])[-1] if joint else None,
    }
    if spec is inputs["specs"]["separate"]:
        result["queries"] = [value(q["cohort"], q["x"], q["levels"].get("sector")) for q in inputs["queries"]]
    return result | held


def main() -> None:
    """Recompute the expected values and keep the inputs."""
    fixture = json.loads(OUT.read_text(encoding="utf-8"))
    inputs = fixture["inputs"]
    fixture["expected"] = {style: controls(inputs, spec) for style, spec in inputs["specs"].items()}
    OUT.write_text(json.dumps(fixture, indent=1) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
