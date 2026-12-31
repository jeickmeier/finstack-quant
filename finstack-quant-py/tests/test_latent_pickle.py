"""Constructor-backed pickle checks for concrete latent correlation models."""

from __future__ import annotations

import pickle

import pytest

from finstack_quant.models.correlation import LatentSingleFactor, LatentTwoFactor


def test_single_factor_pickle_preserves_zero_volatility_on_restore() -> None:
    """The reconstructed model keeps its explicit static scale."""
    original = LatentSingleFactor(0.0)
    restored = pickle.loads(pickle.dumps(original))  # noqa: S301
    assert type(restored) is LatentSingleFactor
    assert (restored.volatility, restored.num_factors) == (0.0, 1)


@pytest.mark.parametrize("correlation", [-1.0, 0.35, 1.0])
def test_two_factor_pickle_recomputes_cholesky(correlation: float) -> None:
    """Rebuild the model through validation, including singular correlation endpoints."""
    original = LatentTwoFactor(0.15, 0.25, correlation)
    restored = pickle.loads(pickle.dumps(original))  # noqa: S301
    assert type(restored) is LatentTwoFactor
    assert (restored.prepay_vol, restored.credit_vol, restored.correlation) == (0.15, 0.25, correlation)
    assert (restored.cholesky_l10, restored.cholesky_l11) == (original.cholesky_l10, original.cholesky_l11)
