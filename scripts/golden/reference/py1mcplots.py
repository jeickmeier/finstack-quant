"""Path-level worksheet for the Monte Carlo plot tests: sampled GBM terminals and Heston variance.

Run from the repository root with
``uv run --no-sync python -m scripts.golden.reference.py1mcplots``.
The script reads no file, imports nothing from the engine and writes nothing.

Reproduces (paths under finstack-quant-py/tests/):

- test_plots_derivatives.py:183 to :185  ``heston variance_paths`` for paths 0, 1, 2
- test_plots_derivatives.py:191  the range in the comment, ``heston histogram_edges`` first and
  last entries rounded to eight decimals
- test_plots_derivatives.py:192  ``heston histogram_counts``
- test_plots_derivatives.py:206  ``gbm paths=32 retained_path_ids``
- test_plots_derivatives.py:209  ``gbm paths=32 terminal_spots``
- test_plots_derivatives.py:213  ``gbm paths=32 histogram_counts``
- test_plots_option_diagnostics.py:191  ``gbm paths=80 retained_path_ids``
- test_plots_option_diagnostics.py:193 and :194  the three values named in the comment
  (largest payoff and the two middle payoffs)
- test_plots_option_diagnostics.py:195  ``gbm paths=80 histogram_counts``
- test_plots_option_diagnostics.py:196 and :197  ``gbm paths=80 median``

No pin was found in the plot tests for the other printed values: the 80-path terminal
spots and individual payoffs, the 32-path median and histogram edges, the interior
histogram edges, and Heston terminal variances beyond the first three paths.

What this script mirrors rather than checks. It re-implements two pieces of the
engine and therefore cannot catch an error in either:

- The Philox4x32-10 counter generator (Salmon et al., Random123), keyed by the seed
  with the step-pair index as the counter's low half and the path index as its high
  half, the mapping of two 32-bit words to a 52-bit uniform plus one half, and the
  Box-Muller transform that turns each pair of uniforms into two normals. The round
  function is checked here against the all-zero key and counter block listed in
  ``docs/decisions/financial/models-monte-carlo/02-random-streams.md``; the keying,
  counter layout and uniform mapping are the engine's choices, copied.
- The engine's capture-ranking hash (``score`` in
  ``finstack-quant/models/src/capture/request.rs``), which scores every path id and
  keeps the lowest scores. The multipliers and shifts are copied constants. The
  capture seed 17 is the ``seed`` both tests pass in their capture request.

Conventions, all written into this file:

- GBM: spot 100, drift ``0.03`` over the whole horizon (rate 5% less half of 20%
  volatility squared, total time one year, written out by hand), volatility 20%.
  The 32-path case uses seed 17, keeps 4 paths and steps of 0.125, 0.375 and 0.5
  years; its values are terminal spots. The 80-path case uses seed 42, keeps 24
  paths and eight steps of 0.125; its values are 110-strike put payoffs discounted
  by ``exp(-0.05)``. Histograms use 3 and 7 equal-width NumPy bins.
- Heston variance: 18 paths, seed 21, initial and long-run variance 0.04, mean
  reversion 1.5, volatility of variance 0.2, dates 0.125, 0.5 and 1. Each step draws
  two normals and uses the second. The update is the worksheet's quadratic scheme:
  ``psi`` from the conditional mean and variance, ``u = 1 - sqrt(1 - psi / 2)`` and
  ``v = m * (sqrt(1 - u) + sqrt(u) * z)**2``. The script stops if ``psi`` reaches 1.5.

Produced with Python 3.14.8 and NumPy 2.5.1.
"""

from math import cos, exp, log1p, sin, sqrt, tau

import numpy as np

WORD = 2**32
PHILOX_ROUNDS = 10
PHILOX_KNOWN_ANSWER = (0x6627E8D5, 0xE169C58D, 0xBC57AC4C, 0x9B00DBD8)
CAPTURE_SEED = 17
GBM_CASES = [(32, 4, 17, [0.125, 0.375, 0.5]), (80, 24, 42, [0.125] * 8)]
HESTON_PATHS = 18
HESTON_SEED = 21
HESTON_DATES = [0, 0.125, 0.5, 1]


def philox_words(block: int, stream: int, key: int) -> tuple[int, int, int, int]:
    """Philox4x32-10 output for a 64-bit ``block`` and ``stream`` counter pair and a 64-bit ``key``."""
    word0, word1, word2, word3 = block % WORD, block // WORD, stream % WORD, stream // WORD
    for round_index in range(PHILOX_ROUNDS):
        high0, low0 = divmod(word0 * 0xD2511F53, WORD)
        high1, low1 = divmod(word2 * 0xCD9E8D57, WORD)
        word0, word1, word2, word3 = (
            high1 ^ word1 ^ ((key + round_index * 0x9E3779B9) % WORD),
            low1,
            high0 ^ word3 ^ ((key // WORD + round_index * 0xBB67AE85) % WORD),
            low0,
        )
    return (word0, word1, word2, word3)


def check_philox() -> None:
    """Stop unless the zero-key, zero-counter block equals the published Random123 known answer."""
    if philox_words(0, 0, 0) != PHILOX_KNOWN_ANSWER:
        raise RuntimeError("Philox4x32-10 does not reproduce the Random123 zero-key known answer")


def normals(seed: int, path: int, count: int) -> np.ndarray:
    """First ``count`` standard normals of ``path``: Box-Muller pairs from successive Philox blocks."""
    data = []
    for block in range((count + 1) // 2):
        word0, word1, word2, word3 = philox_words(block, path, seed)
        first = (2**20 * word1 + (word0 >> 12) + 0.5) / 2**52
        second = (2**20 * word3 + (word2 >> 12) + 0.5) / 2**52
        radius = sqrt(-2 * log1p(-first))
        data.extend([radius * cos(tau * second), radius * sin(tau * second)])
    return np.asarray(data[:count])


def retained_paths(paths: int, keep: int) -> list[int]:
    """Ids of the ``keep`` paths with the lowest capture scores, in id order."""
    ids = np.arange(paths, dtype=np.uint64)
    golden = np.uint64(0x9E3779B97F4A7C15)
    score = ((ids * golden) ^ CAPTURE_SEED) * golden
    for shift, multiplier in [(16, 0x85EBCA6B), (13, 0xC2B2AE35), (16, 1)]:
        score = (score ^ (score >> shift)) * multiplier
    return np.sort(np.argsort(score)[:keep]).tolist()


def print_gbm_case(paths: int, keep: int, seed: int, steps: list[float]) -> None:
    """Print retained ids, terminal spots, plotted values, histogram and median for one GBM run."""
    ids = retained_paths(paths, keep)
    spots = 100 * np.exp(0.03 + 0.2 * np.array([normals(seed, path, len(steps)) for path in ids]) @ np.sqrt(steps))
    prefix = f"gbm paths={paths} seed={seed}"
    print(f"{prefix} retained_path_ids = {ids!r}")
    print(f"{prefix} terminal_spots (USD) = {spots.tolist()!r}")
    values = np.maximum(110 - spots, 0) * np.exp(-0.05) if paths == 80 else spots
    counts, edges = np.histogram(values, 7 if paths == 80 else 3)
    kind = "discounted 110-put payoffs" if paths == 80 else "terminal spots"
    print(f"{prefix} plotted_values ({kind}, USD) = {values.tolist()!r}")
    print(f"{prefix} histogram_counts = {counts.tolist()!r}")
    print(f"{prefix} histogram_edges (USD) = {edges.tolist()!r}")
    print(f"{prefix} median (USD) = {float(np.median(values))!r}")


def print_heston() -> None:
    """Print the first three variance paths, every terminal variance and its four-bin histogram."""
    steps = np.diff(HESTON_DATES)
    draws = np.array([normals(HESTON_SEED, path, 6) for path in range(HESTON_PATHS)]).reshape(HESTON_PATHS, 3, 2)[
        :, :, 1
    ]
    variance = np.full(HESTON_PATHS, 0.04)
    history = [variance]
    for step, draw in zip(steps, draws.T, strict=True):
        decay = exp(-1.5 * step)
        mean = 0.04 + (variance - 0.04) * decay
        psi = 0.04 / 1.5 * (variance * decay + 0.02 * (1 - decay)) * (1 - decay) / mean**2
        if not psi.max() < 1.5:
            raise RuntimeError("psi reached 1.5: the quadratic branch does not apply")
        weight = 1 - np.sqrt(1 - psi / 2)
        variance = mean * (np.sqrt(1 - weight) + np.sqrt(weight) * draw) ** 2
        history.append(variance)
    counts, edges = np.histogram(variance, 4)
    print(f"heston variance_paths (paths 0 to 2 at times 0, 0.125, 0.5, 1) = {np.column_stack(history)[:3].tolist()!r}")
    print(f"heston terminal_variance (18 paths) = {variance.tolist()!r}")
    print(f"heston histogram_counts = {counts.tolist()!r}")
    print(f"heston histogram_edges (variance) = {edges.tolist()!r}")


def main() -> None:
    """Check the generator, then print both GBM cases and the Heston block."""
    check_philox()
    for paths, keep, seed, steps in GBM_CASES:
        print_gbm_case(paths, keep, seed, steps)
    print_heston()


if __name__ == "__main__":
    main()
