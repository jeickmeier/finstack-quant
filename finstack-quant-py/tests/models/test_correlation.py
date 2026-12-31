"""Tests for correlation types: copulas, Bernoulli, factor models, bounds."""

from collections.abc import Callable
from functools import partial
import struct

import pytest

from finstack_quant.models.correlation import (
    CopulaSpec,
    CorrelatedBernoulli,
    LatentFactorSpec,
    LatentMultiFactor,
    PortfolioLossResult,
    cholesky_psd,
    correlation_bounds,
    nearest_correlation,
    validate_correlation_matrix,
)


def test_tranche_percentage_points_and_amount_boundaries() -> None:
    result = PortfolioLossResult.from_losses([30_000.0], 0.99)
    equity = result.tranche_loss_statistics(0.0, 3.0, 1_000_000.0)
    assert equity.detachment == 0.03
    assert equity.tranche_notional == 30_000.0
    assert equity.prob_full_writedown == 1.0
    with pytest.raises(ValueError, match="pool"):
        result.tranche_loss_statistics(0.0, 3.0, 29_999.0)
    below = PortfolioLossResult.from_losses([0.03], 0.99)
    assert below.tranche_loss_statistics(0.0, 3.0, 1.0).prob_full_writedown == 0.0


class TestCopulaSpec:
    """CopulaSpec construction and build round-trip."""

    def test_gaussian_builds(self) -> None:
        """Gaussian copula builds and produces a conditional default prob."""
        spec = CopulaSpec.gaussian()
        assert spec.is_gaussian
        copula = spec.build()
        assert "Gaussian" in copula.model_name
        assert copula.num_factors >= 1

    def test_gaussian_conditional_default_prob(self) -> None:
        """Conditional default prob is in [0, 1] for valid inputs."""
        copula = CopulaSpec.gaussian().build()
        p = copula.conditional_default_prob(0.05, [0.0], 0.3)
        assert 0.0 <= p <= 1.0

    def test_gaussian_extreme_correlation(self) -> None:
        """At zero correlation the marginal is recovered exactly."""
        copula = CopulaSpec.gaussian().build()
        p = copula.conditional_default_prob(0.03, [0.0], 0.0)
        assert p == 0.03

    def test_student_t_builds(self) -> None:
        """Student-t copula requires df > 2."""
        spec = CopulaSpec.student_t(5.0)
        assert spec.is_student_t
        copula = spec.build()
        # Shared-W t-copula integrates over [Z, W]: 2 quadrature factors.
        assert copula.num_factors == 2

    @pytest.mark.parametrize("df", [2.0, 1e8 + 1.0, float("nan")])
    def test_student_t_invalid_df(self, df: float) -> None:
        """Student-t rejects degrees of freedom outside its qualified range."""
        with pytest.raises(ValueError, match=r"(?i)degrees|freedom|df"):
            CopulaSpec.student_t(df)

    def test_rfl_builds(self) -> None:
        """Random Factor Loading copula builds successfully."""
        spec = CopulaSpec.random_factor_loading(0.2)
        assert spec.is_rfl
        copula = spec.build()
        assert copula.num_factors >= 1

    def test_tail_dependence(self) -> None:
        """Gaussian tail dependence at correlation 0.5 is non-negative."""
        copula = CopulaSpec.gaussian().build()
        td = copula.tail_dependence(0.5)
        assert td >= 0.0


class TestCorrelationBounds:
    """Fréchet-Hoeffding bounds for correlated Bernoulli variables."""

    def test_equal_probabilities(self) -> None:
        """When p1 == p2, rho_max should be 1.0."""
        bounds = correlation_bounds(0.5, 0.5)
        assert bounds is not None
        lo, hi = bounds
        assert hi == pytest.approx(1.0, abs=1e-6)
        assert lo <= 0.0

    def test_asymmetric_probabilities(self) -> None:
        """Bounds for (0.1, 0.9) are narrow and contain zero."""
        bounds = correlation_bounds(0.1, 0.9)
        assert bounds is not None
        lo, hi = bounds
        assert lo < 0.0
        assert hi > 0.0

    def test_degenerate_zero(self) -> None:
        """Pearson bounds do not exist when a marginal is deterministic."""
        assert correlation_bounds(0.0, 0.5) is None
        assert correlation_bounds(0.5, 1.0) is None


class TestCorrelatedBernoulli:
    """Correlated Bernoulli joint probability computations."""

    def test_joint_probabilities_sum_to_one(self) -> None:
        """The joint probabilities sum to one and recover both marginals."""
        cb = CorrelatedBernoulli(0.3, 0.5, 0.2)
        # Pearson Bernoulli joint law, ordered 11, 10, 01, 00.
        assert cb.get_joint() == pytest.approx(
            (0.1958257569495584, 0.1041742430504416, 0.3041742430504416, 0.39582575694955835), abs=1e-12
        )

    def test_zero_correlation(self) -> None:
        """At zero correlation, p11 = p1 * p2."""
        cb = CorrelatedBernoulli(0.4, 0.6, 0.0)
        assert cb.get_p11() == pytest.approx(0.24, abs=1e-8)

    def test_property_accessors(self) -> None:
        """Getters return stored marginals and correlation."""
        cb = CorrelatedBernoulli(0.2, 0.8, 0.1)
        assert cb.get_p1() == pytest.approx(0.2)
        assert cb.get_p2() == pytest.approx(0.8)
        assert cb.get_correlation() == 0.1

    def test_exact_feasibility(self) -> None:
        # CORE-NUMERICS-16, adjacent coefficients around the exact upper bound 1/3.
        pair = CorrelatedBernoulli(0.25, 0.75, 0.3333333333333333)
        assert pair.get_p10() == 3.469446951953614e-18
        with pytest.raises(ValueError, match="infeasible"):
            CorrelatedBernoulli(0.25, 0.75, 0.33333333333333337)

    def test_nullable_correlation_and_conditionals(self) -> None:
        pair = CorrelatedBernoulli(0.0, 0.75, None)
        assert pair.get_correlation() is None
        assert pair.get_p2_given_x1() is None
        assert pair.get_p1_given_x2() == 0.0
        assert pair.get_joint() == (0.0, 0.0, 0.75, 0.25)
        assert pair.get_p01() == 0.75
        assert pair.get_p00() == 0.25
        assert pair.sample(0.0) == (0, 1)
        assert pair.sample(0.75) == (0, 0)
        assert not hasattr(pair, "sample_from_uniform")
        assert not hasattr(pair, "joint_probabilities")
        with pytest.raises(TypeError):
            CorrelatedBernoulli(0.0, 0.75)
        with pytest.raises(ValueError, match="correlation"):
            CorrelatedBernoulli(0.0, 0.75, 0.0)
        with pytest.raises(ValueError, match="correlation"):
            CorrelatedBernoulli(0.25, 0.75, None)

    def test_latent_interval_survives_rounded_zero(self) -> None:
        pair = CorrelatedBernoulli(5e-324, 0.5, 0.0)
        assert pair.get_p11() == 0.0
        assert pair.get_p2_given_x1() == 0.5
        assert pair.sample(0.0) == (1, 1)

    @pytest.mark.parametrize(
        ("p", "independent_joint"),
        [(2.9103830456733704e-11, 8.470329472543003e-22), (9.094947017729282e-13, 8.271806125530277e-25)],
    )
    def test_rare_default_dependence(self, p: float, independent_joint: float) -> None:
        pair = CorrelatedBernoulli(p, p, 1.0)
        assert pair.get_p11() == p
        assert pair.get_p2_given_x1() == 1.0
        assert CorrelatedBernoulli(p, p, 0.0).get_p11() == independent_joint
        with pytest.raises(ValueError, match="infeasible"):
            CorrelatedBernoulli(p, p, -1.0)

    def test_conditional_probabilities(self) -> None:
        """Conditional P(X2=1|X1=1) = p11 / p1 when p1 > 0."""
        cb = CorrelatedBernoulli(0.5, 0.5, 0.5)
        p_cond = cb.get_p2_given_x1()
        assert p_cond == pytest.approx(0.75, abs=1e-12)

    def test_wrong_way_risk_keeps_marginal_utilization_fixed(self) -> None:
        # Conditional high utilization at default, independently evaluated
        # from the Bernoulli contingency table using 130-digit Decimal.
        independent = CorrelatedBernoulli(0.25, 0.10, 0.0)
        dependent = CorrelatedBernoulli(0.25, 0.10, 0.3)
        assert independent.get_p1() == 0.25
        assert dependent.get_p1() == 0.25
        assert independent.get_p1_given_x2() == 0.25
        assert dependent.get_p1_given_x2() == 0.6397114317029974

    @pytest.mark.parametrize("invalid", [float("nan"), float("inf"), -float("inf")])
    def test_non_finite_inputs_raise_value_error(self, invalid: float) -> None:
        with pytest.raises(ValueError, match=r"(?i)marginal p1.*finite"):
            CorrelatedBernoulli(invalid, 0.5, 0.0)
        with pytest.raises(ValueError, match=r"(?i)correlation.*finite"):
            CorrelatedBernoulli(0.5, 0.5, invalid)

    def test_invalid_uniform_raises_value_error(self) -> None:
        cb = CorrelatedBernoulli(0.5, 0.5, 0.0)
        for invalid in (-0.1, 1.0, 1.1, float("nan")):
            with pytest.raises(ValueError, match=r"(?i)uniform.*finite"):
                cb.sample(invalid)


class TestJointProbabilities:
    """Joint probabilities of the validated CorrelatedBernoulli distribution."""

    def test_free_function_is_not_exported(self) -> None:
        from finstack_quant.models import correlation

        assert not hasattr(correlation, "joint_probabilities")
        assert "joint_probabilities" not in correlation.__all__

    def test_sum_to_one(self) -> None:
        """Four-tuple sums to 1.0."""
        probabilities = CorrelatedBernoulli(0.3, 0.4, 0.1).get_joint()
        assert probabilities == pytest.approx(
            (0.14244994432064365, 0.15755005567935634, 0.2575500556793564, 0.44244994432064355), abs=1e-12
        )


class TestValidateCorrelationMatrix:
    """Validation of flattened correlation matrices."""

    def test_identity_valid(self) -> None:
        """2x2 identity is a valid correlation matrix."""
        validate_correlation_matrix([1.0, 0.0, 0.0, 1.0], 2, 1e-10)

    def test_invalid_diagonal(self) -> None:
        """Non-unity diagonal should fail."""
        with pytest.raises(ValueError, match=r"(?i)diagonal|correlation|invalid"):
            validate_correlation_matrix([2.0, 0.0, 0.0, 1.0], 2, 1e-10)


class TestLatentMultiFactor:
    """Multi-factor latent model: correlated factor generation."""

    def test_generate_correlated_factors_roundtrip(self) -> None:
        """Valid-length input returns one correlated value per factor."""
        model = LatentMultiFactor.uncorrelated(["A", "B"], 1e-10, [1.0, 1.0])
        out = model.generate_correlated_factors([0.5, -0.25])
        assert len(out) == 2

    def test_generate_correlated_factors_bad_length_raises_value_error(self) -> None:
        """Wrong-length input raises ValueError, not a Rust panic."""
        model = LatentMultiFactor.uncorrelated(["A", "B"], 1e-10, [1.0, 1.0])
        with pytest.raises(ValueError, match=r"(?i)expected 2 \(one per factor\)"):
            model.generate_correlated_factors([0.5])
        with pytest.raises(ValueError, match=r"(?i)expected 2 \(one per factor\)"):
            model.generate_correlated_factors([0.5, 0.1, -0.7])

    def test_credit_first_pair_reports_named_outputs(self) -> None:
        pair = LatentFactorSpec.two_factor(3.0, 5.0, -1.0).build()
        assert pair.factor_names == ["Prepayment", "Credit"]
        assert pair.generate_correlated_factors([2.0, 4.0]) == [-6.0, 10.0]
        assert pair.systematic_variance([1.0, 2.0]) == 1.0

    def test_latent_factor_kind_is_rust_canonical_name(self) -> None:
        """LatentFactorSpec.build() returns the Rust-canonical LatentFactorKind."""
        built = LatentFactorSpec.single_factor(0.2).build()
        assert type(built).__name__ == "LatentFactorKind"
        assert built.num_factors == 1


class TestCholeskyDecompose:
    """Cholesky decomposition of flattened correlation matrices."""

    def test_identity(self) -> None:
        """Cholesky of 2x2 identity is identity."""
        lower = cholesky_psd([1.0, 0.0, 0.0, 1.0], 2, 0.0)
        assert lower == [[1.0, 0.0], [0.0, 1.0]]

    def test_covariance_truncation_requires_positive_tolerance(self) -> None:
        covariance = [10_000.0, 0.0, 0.0, 1e-8]
        assert cholesky_psd(covariance, 2, 0.0)[1][1] == pytest.approx(0.0001)
        assert cholesky_psd(covariance, 2, 1e-10)[1][1] == 0.0

    def test_correlated(self) -> None:
        """Factor matrix for [[1, 0.5], [0.5, 1]] satisfies A A^T = R."""
        lower = cholesky_psd([1.0, 0.5, 0.5, 1.0], 2, 0.0)
        assert len(lower) == 2
        assert lower[0] == pytest.approx([1.0, 0.0], abs=1e-8)
        assert lower[1] == pytest.approx([0.5, 0.8660254037844386], abs=1e-8)


def test_copula_spec_student_t_keyword_repr_and_pickle() -> None:
    """``student_t`` mirrors the Rust field name and specs are value types."""
    import pickle

    from finstack_quant.models.correlation import CopulaSpec, RecoverySpec

    spec = CopulaSpec.student_t(degrees_of_freedom=5.0)
    assert spec == CopulaSpec.student_t(5.0)
    assert repr(spec) == 'CopulaSpec(degrees_of_freedom=5.0, type="student_t")'
    assert pickle.loads(pickle.dumps(spec)) == spec  # noqa: S301
    recovery = RecoverySpec.constant(0.4)
    assert repr(recovery) == 'RecoverySpec(rate=0.4, type="constant")'
    assert RecoverySpec.from_json(recovery.to_json()) == recovery


def test_matrix_helpers_accept_two_dimensional_input() -> None:
    """2-D rows are accepted and shape mismatches name the rows found."""
    import pytest

    from finstack_quant.models.correlation import (
        cholesky_psd,
        nearest_correlation,
        validate_correlation_matrix,
    )

    rows = [[1.0, 0.3], [0.3, 1.0]]
    assert validate_correlation_matrix(rows, 2, 1e-10) is None
    assert cholesky_psd(rows, 2, 0.0) == cholesky_psd([1.0, 0.3, 0.3, 1.0], 2, 0.0)
    assert nearest_correlation(
        rows,
        2,
        {
            "tolerance": 1e-12,
            "max_iterations": 200,
            "eigen_epsilon": 1e-15,
            "eigen_max_iterations": 1000,
            "pivot_tolerance": 1e-10,
            "max_distance": 0.25,
        },
    ) == [pytest.approx([1.0, 0.3]), pytest.approx([0.3, 1.0])]
    # The Rust `flatten_square_matrix` owns the nested-shape check.
    with pytest.raises(ValueError, match="matrix must have 3 rows, got 2"):
        validate_correlation_matrix(rows, 3, 1e-10)
    with pytest.raises(ValueError, match="expected 3×3 entries, got 4"):
        validate_correlation_matrix([1.0, 0.0, 0.0, 1.0], 3, 1e-10)


@pytest.mark.parametrize(
    "operation",
    [
        partial(validate_correlation_matrix, pivot_tolerance=1e-10),
        partial(
            nearest_correlation,
            options={
                "tolerance": 1e-12,
                "max_iterations": 200,
                "eigen_epsilon": 1e-15,
                "eigen_max_iterations": 1000,
                "pivot_tolerance": 1e-10,
                "max_distance": 0.25,
            },
        ),
        partial(cholesky_psd, pivot_tolerance=0.0),
    ],
)
@pytest.mark.parametrize("matrix", [[], [[]]])
def test_matrix_helpers_reject_dimension_product_overflow(
    operation: Callable[..., object], matrix: list[object]
) -> None:
    """Oversized dimensions raise ValueError before Rust can panic or allocate.

    ``n * n`` overflows ``usize``; the Rust shape checks (``flatten_square_matrix``
    and the flat-length checks) reject the input by naming the requested size.
    """
    n = 1 << (struct.calcsize("P") * 4)
    with pytest.raises(ValueError, match=rf"matrix must have {n} rows, got 1|expected {n}[×x]{n}(?: entries)?, got 0"):
        operation(matrix, n)


def test_simulate_portfolio_loss_accepts_dataframe() -> None:
    import pandas as pd

    from finstack_quant.models.correlation import (
        CopulaSpec,
        CreditExposure,
        PortfolioLossConfig,
        simulate_portfolio_loss,
    )

    config = PortfolioLossConfig(100, 7, 0.95, CopulaSpec.gaussian())
    typed = simulate_portfolio_loss([CreditExposure("A", 100.0, 0.05, 0.6, [0.3])], config)
    # Columns are the CreditExposure field names; loadings are one list per name.
    frame = pd.DataFrame({
        "id": ["A"],
        "notional": [100.0],
        "default_probability": [0.05],
        "lgd": [0.6],
        "factor_loadings": [[0.3]],
    })
    assert simulate_portfolio_loss(frame, config).losses == typed.losses
    with pytest.raises(ValueError, match="default_probability"):
        simulate_portfolio_loss(frame.rename(columns={"default_probability": "pd"}), config)


def test_copula_spec_from_json_validates_parameters() -> None:
    from finstack_quant.models.correlation import CopulaSpec

    with pytest.raises(ValueError, match="degrees of freedom"):
        CopulaSpec.from_json('{"type":"student_t","degrees_of_freedom":2.0}')
    with pytest.raises(ValueError, match="loading_volatility"):
        CopulaSpec.from_json('{"type":"random_factor_loading","loading_volatility":0.75}')
    with pytest.raises(ValueError, match="loading_volatility"):
        CopulaSpec.from_json('{"type":"random_factor_loading","loading_volatility":-0.1}')
    assert CopulaSpec.from_json('{"type":"student_t","degrees_of_freedom":5.0}').is_student_t


def test_checked_copula_parameters_and_limits() -> None:
    for bad in (-0.1, 0.75, float("nan")):
        with pytest.raises(ValueError, match="loading_volatility"):
            CopulaSpec.random_factor_loading(bad)
    spec = CopulaSpec.two_factor_gaussian(0.25)
    assert spec.is_two_factor_gaussian
    model = spec.build()
    assert model.tail_dependence(1.0) == 1.0
    assert model.conditional_default_prob(0.0, [-8.0, -8.0], 0.99) == 0.0
    with pytest.raises(ValueError, match="correlation"):
        model.tail_dependence(1.1)
    with pytest.raises(ValueError, match="factors"):
        CopulaSpec.student_t(5.0).build().conditional_default_prob(0.1, [0.0], 0.2)


def test_one_factor_exposure_and_two_factor_loadings_from_asset_correlation() -> None:
    """Build loadings from an asset correlation.

    Asset correlation 0.25 is a one-factor loading of exactly 0.5; the CLO
    two-factor row [-0.2, sqrt(0.96)] scales to [-0.1, sqrt(0.96) / 2].
    """
    from finstack_quant.models.correlation import CreditExposure, LatentTwoFactor

    exposure = CreditExposure.one_factor(
        id="ACME", notional=1_000_000.0, default_probability=0.02, lgd=0.6, asset_correlation=0.25
    )
    assert exposure.factor_loadings == [0.5]
    loadings = LatentTwoFactor(0.15, 0.30, -0.20).credit_loadings(asset_correlation=0.25)
    # The second Cholesky row now belongs to prepayment. Preserve both
    # reference projections for half-unit innovations in the standardized pair.
    standardized = LatentFactorSpec.two_factor(1.0, 1.0, -0.2).build()
    assert standardized.generate_correlated_factors([0.5, 0.0]) == pytest.approx([-0.1, 0.5], abs=1e-15)
    assert standardized.generate_correlated_factors([0.0, 0.5]) == pytest.approx([0.4898979485566356, 0.0], abs=1e-15)
    # Credit-first coordinates give the unit credit axis and no prepayment residual.
    assert loadings == pytest.approx([0.5, 0.0], abs=1e-15)
    with pytest.raises(ValueError, match="asset_correlation"):
        CreditExposure.one_factor("ACME", 1.0, 0.02, 0.6, 1.5)
    with pytest.raises(ValueError, match="asset_correlation"):
        LatentTwoFactor(0.15, 0.30, -0.20).credit_loadings(-0.1)
