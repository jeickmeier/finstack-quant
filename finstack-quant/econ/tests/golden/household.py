"""Offline NumPy reference with direct bisection and an explicit joint transition matrix."""

import sys

import numpy as np


def _emit(*values: object) -> None:
    sys.stdout.write(" ".join(map(str, values)) + "\n")


np.set_printoptions(precision=15)
P = np.array([[0.82, 0.18], [0.02, 0.98]])
Y = np.array([0.4, 1.4])
R = 0.02
BETA = 0.9
GRID = np.array([0.0, 0.25, 0.5, 1.0, 2.0, 4.0, 8.0])


def _decisions(
    c_next: np.ndarray, r: float, r_next: float, transition: np.ndarray, y: np.ndarray
) -> tuple[np.ndarray, np.ndarray]:
    """Bisect on the full savings interval, evaluating the Euler gap at every trial."""
    cash = (1 + r) * GRID + y[:, None]
    low = np.zeros_like(cash)
    high = np.minimum(cash, GRID[-1])
    for _ in range(60):
        trial = (low + high) / 2
        expected = np.stack([
            sum(p * np.interp(trial[i], GRID, c**-2) for p, c in zip(row, c_next, strict=True))
            for i, row in enumerate(transition)
        ])
        more = BETA * (1 + r_next) * expected * (cash - trial) ** 2 > 1
        low = np.where(more, trial, low)
        high = np.where(more, high, trial)
    return cash - low, low


def _joint(policy: np.ndarray, transition: np.ndarray) -> np.ndarray:
    """Mix the rows of an identity matrix by linear interpolation at chosen assets."""
    n = GRID.size
    basis = np.eye(n)
    return np.block([
        [p * np.stack([np.interp(x, GRID, row) for row in basis], axis=1) for p in prob]
        for x, prob in zip(policy, transition, strict=True)
    ])


def _stationary(rate: float) -> tuple[np.ndarray, np.ndarray, np.ndarray]:
    c = Y[:, None] + GRID
    for _ in range(1000):
        updated, a = _decisions(c, rate, rate, P, Y)
        if np.max(abs(updated - c)) < 2e-14:
            break
        c = updated
    else:
        raise RuntimeError("unresolved Euler equation")
    q = _joint(a, P)
    mass = np.linalg.solve(np.eye(q.shape[0]) - q.T + np.ones_like(q), np.ones(q.shape[0]))
    return c, a, mass


C, A, M = _stationary(R)
_emit("Stationary", M @ C.ravel(), M @ A.ravel())
_emit(C, A, M)
matrix = _joint(A, P)
dense = np.full(M.size, 1 / M.size)
for _ in range(1_000):
    dense = dense @ matrix
_emit("Direct matrix iteration", dense, "max discrepancy against dense solve", np.max(abs(M - dense)))


def _path(r: np.ndarray | list[float], f: np.ndarray | list[float], transfer: np.ndarray | list[float]) -> np.ndarray:
    # At the terminal date the last endogenous return is paid on inherited
    # assets. Subsequent returns and continuation policies revert to stationarity.
    c, _ = _decisions(C, r[-1], R, P, Y)
    policies = []
    for t in reversed(range(len(f))):
        prob = P + np.array([[-f[t], f[t]], [0, 0]])
        c, a = _decisions(c, r[t], r[t + 1], prob, Y + transfer[t])
        policies.append((c, a, _joint(a, prob)))
    mass = M
    result = []
    for c, a, transition in reversed(policies):
        result.append((mass @ c.ravel(), mass @ a.ravel()))
        mass = mass @ transition
    return np.array(result)


for k in range(3):
    jac = []
    for s in range(3):
        levels = [np.full(4, R), np.zeros(3), np.zeros(3)]
        levels[k][s] += 1e-5
        up = _path(*levels)
        levels[k][s] -= 2e-5
        jac.append((up - _path(*levels)) / 2e-5)
    _emit("Derivatives", k, np.stack(jac, axis=1))

_emit("Transition", _path([R, R + 0.01, R, R], [0, 0, 0.03], [0.02, 0, 0]))

for r in [-0.01, 0.04]:
    fixed_c, fixed_a, m = _stationary(r)
    _emit(r, m @ fixed_a.ravel())


def _cleared(amplitude: float) -> np.ndarray:
    def excess(returns: np.ndarray) -> np.ndarray:
        return _path([R, *returns], [0, 0], [0.005 * amplitude, 0])[:, 1] - 0.4369306699115098

    tail = np.full(2, R)
    for _ in range(6):
        errors = excess(tail)
        if np.max(abs(errors)) < 1e-14:
            break
        columns = [(excess(tail + 1e-6 * unit) - excess(tail - 1e-6 * unit)) / 2e-6 for unit in np.eye(2)]
        tail -= np.linalg.solve(np.column_stack(columns), errors)
    else:
        raise RuntimeError("dated bond market did not clear")
    path = _path([R, *tail], [0, 0], [0.005 * amplitude, 0])
    _emit("Equilibrium", amplitude, tail, excess(tail), path)
    return path


_cleared(1.0)
_emit("Market curvature", (_cleared(0.1) - 2 * _cleared(0.0) + _cleared(-0.1)) / 0.02)


def _direction(s: float) -> np.ndarray:
    return _path([R, R + s * 0.01, R, R], [0, 0, s * 0.03], [s * 0.02, 0, 0])


_emit("Curvature", (_direction(0.01) - 2 * _direction(0) + _direction(-0.01)) / 0.0002)


def _search_path(news: np.ndarray, rigidity: float, elasticity: float = 0.0) -> np.ndarray:
    cost = 0.09 / 0.208
    norm = 0.9 + 0.5 * cost
    continuation = cost / 0.18
    wage, finding, separation = [], [], []
    for bump in reversed(news):
        wage0 = rigidity * norm + (1 - rigidity) * (0.9 + 0.5 * bump)
        slope = (1 - rigidity) * 0.5 * cost
        sep = 0.02 * np.exp(-elasticity * bump)
        separation.insert(0, sep)
        root = max(np.roots([slope, cost / 0.18, wage0 - 1.4 - bump - BETA * (1 - sep) * continuation]))
        continuation = cost / 0.18 * root
        wage.insert(0, wage0 + slope * root**2)
        finding.insert(0, 0.18 * root)
    c0, _, mass = _stationary(R)
    c = c0
    policies = []
    for w, f, sep in reversed(list(zip(wage, finding, separation, strict=True))):
        transition = np.array([[1 - f, f], [sep, 1 - sep]])
        c, a = _decisions(c, R, R, transition, np.array([0.4, w]))
        policies.append((c, a, _joint(a, transition)))
    result = []
    for c, a, q in reversed(policies):
        result.append((mass @ c.ravel(), mass @ a.ravel()))
        mass = mass @ q
    return np.array(result)


Y = np.array([0.4, 1.1163461538461539])
for rigidity in [0.0, 1.0, 0.8]:
    for unit in np.eye(2):
        _emit(rigidity, unit, (_search_path(unit * 1e-5, rigidity) - _search_path(-unit * 1e-5, rigidity)) / 2e-5)
unit = np.array([1.0, 0.0])
_emit("Cyclical separations", (_search_path(unit * 1e-5, 0.8, 1.5) - _search_path(-unit * 1e-5, 0.8, 1.5)) / 2e-5)
_emit("Cyclical hiring shock", _search_path(unit * 0.1, 0.8, 1.5))
Y = np.array([0.4, 1.4])
for rigidity in [0, 1, 0.8]:
    cost = 0.09 / 0.208
    w = 0.9 + 0.5 * cost
    j = cost / 0.18
    coefficients = [0.5 * cost * (1 - rigidity), j, rigidity * w + (1 - rigidity) * 0.95 - 1.5 - 0.882 * j]
    root = max(np.roots(coefficients))
    _emit(
        "Search",
        rigidity,
        cost,
        w,
        j,
        "vacancies",
        0.1 * root**2,
        "finding",
        0.18 * root,
        "wage",
        rigidity * w + (1 - rigidity) * (0.95 + 0.5 * cost * root**2),
    )
for _ in range(6):
    c, a, m = _stationary(R)
    mid = (GRID[1:] + GRID[:-1]) / 2
    residual = []
    for i in range(2):
        chosen = np.interp(mid, GRID, a[i])
        euler = 1 - BETA * (1 + R) * np.interp(mid, GRID, c[i]) ** 2 * np.interp(chosen, GRID, P[i] @ c**-2)
        residual.append(np.where(chosen == 0, np.maximum(-euler, 0), abs(euler)))
    gap = np.max(residual, axis=0)
    _emit("Refinement", GRID, gap.max(), m @ a.ravel())
    GRID = np.sort(np.r_[GRID, mid[gap >= gap.max() / 4]])
