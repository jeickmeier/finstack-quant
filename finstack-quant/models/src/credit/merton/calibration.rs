use finstack_quant_core::math::scaled::ScaledFloat;
use finstack_quant_core::math::solver::BrentSolver;
use finstack_quant_core::{Error, InputError, Result};

use super::{AssetDynamics, MertonBarrierType, MertonModel};

use super::hazard_curve::SurvivalBasis;

/// Terms and independent solver and repricing controls for a terminal GBM proxy fit.
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CdsProxyFit {
    /// Positive annual proxy quote in basis points.
    pub quote_bp: f64,
    /// Obligation recovery in [0,1).
    pub recovery: f64,
    /// Positive terminal debt face in the asset value's monetary unit.
    pub debt_barrier: f64,
    /// Flat continuously compounded risk-free rate as an annual decimal.
    pub risk_free_rate: f64,
    /// Continuous annual decimal asset payout yield.
    pub payout_rate: f64,
    /// Positive maturity in ACT/365F years.
    pub maturity: f64,
    /// Positive interval count for the uniform premium and protection grid.
    pub intervals: usize,
    /// Positive asset value in the same units as debt.
    pub asset_value: f64,
    /// Caller-selected increasing positive annual decimal volatility bracket.
    pub bracket: [f64; 2],
    /// Positive absolute volatility tolerance for Brent.
    pub vol_tolerance: f64,
    /// Positive maximum iteration count.
    pub max_iterations: usize,
    /// Positive absolute repricing tolerance in basis points.
    pub quote_tolerance_bp: f64,
}

impl MertonModel {
    /// Fit terminal GBM volatility locally and return the model and signed quote residual in bp.
    /// Different brackets may identify different roots. Invalid survival trials abort the fit.
    ///
    /// # Arguments
    ///
    /// * `fit` - Explicit quote and terms, positive volatility bracket and solver controls.
    pub fn from_cds_proxy_spread(fit: CdsProxyFit) -> Result<(Self, f64)> {
        let [lo, hi] = fit.bracket;
        if !(fit.quote_bp.is_finite()
            && fit.quote_bp > 0.0
            && (0.0..1.0).contains(&fit.recovery)
            && lo > 0.0
            && lo < hi
            && hi.is_finite()
            && fit.quote_tolerance_bp.is_finite()
            && fit.quote_tolerance_bp > 0.0)
        {
            return Err(Error::Validation("CDS proxy fit requires a positive quote and tolerance, recovery in [0,1) and increasing positive finite bracket".into()));
        }
        let solver = BrentSolver::new(fit.vol_tolerance, fit.max_iterations)?;
        let trial = |vol| -> Result<(Self, f64)> {
            let model = Self::new(
                fit.asset_value,
                vol,
                fit.debt_barrier,
                fit.risk_free_rate,
                fit.payout_rate,
                MertonBarrierType::Terminal,
                AssetDynamics::GeometricBrownian,
            )?;
            let spread = model.cds_proxy_spread(
                fit.maturity,
                fit.recovery,
                fit.intervals,
                SurvivalBasis::TerminalProxy,
            )?;
            let residual = spread * 10_000.0 - fit.quote_bp;
            if !residual.is_finite() {
                return Err(Error::Validation(
                    "unrepresentable proxy quote residual".into(),
                ));
            }
            Ok((model, residual))
        };
        let objective = |vol| trial(vol).map(|(_, residual)| residual);
        let (left, right) = (objective(lo)?, objective(hi)?);
        let vol = if left == 0.0 && right == 0.0 {
            return Err(Error::Validation(
                "both CDS proxy bracket endpoints are roots".into(),
            ));
        } else if left == 0.0 {
            lo
        } else if right == 0.0 {
            hi
        } else if left.is_sign_positive() == right.is_sign_positive() {
            return Err(Error::Validation(
                "CDS proxy volatility bracket must straddle the quote".into(),
            ));
        } else {
            solver.solve_in_bracket(objective, lo, hi)?
        };
        let (model, residual) = trial(vol)?;
        if residual.abs() > fit.quote_tolerance_bp {
            return Err(Error::Validation(format!(
                "CDS proxy residual {residual} bp exceeds repricing tolerance"
            )));
        }
        Ok((model, residual))
    }

    /// CreditGrades model construction from equity observables (simplified).
    ///
    /// Derives asset value and asset volatility from equity data and
    /// constructs a model with `CreditGrades` dynamics and `FirstPassage`
    /// barrier. This is a simplified version of the CreditGrades model
    /// (Finger et al. 2002) that uses:
    ///
    /// - Asset value: `V_0 = E + D * R_mean`
    /// - Asset volatility: `sigma_V = sigma_E * E / V_0`
    /// - Barrier: `B = D * R_mean` (deterministic)
    ///
    /// The `barrier_uncertainty` parameter is the log-barrier volatility `λ`
    /// (the lognormal standard deviation of the default barrier) and feeds the
    /// `CreditGrades` survival function via `a_t² = σ²t + λ²`.
    ///
    /// # Drift
    ///
    /// The CreditGrades asset process is driftless by construction, so the
    /// resulting model's default probabilities do **not** respond to
    /// `risk_free_rate`; the rate is retained only so the model can be used
    /// for discounting elsewhere. The payout rate is fixed at zero for the
    /// same reason.
    ///
    /// # Arguments
    ///
    /// * `equity_value` - Observed market capitalization E, strictly positive
    ///   and in the same currency as `total_debt`
    /// * `equity_vol` - Observed annualized equity volatility `sigma_E` as a
    ///   decimal fraction; must be strictly positive
    /// * `total_debt` - Face value of debt, strictly positive; the barrier is
    ///   `total_debt * mean_recovery`
    /// * `risk_free_rate` - Continuously compounded risk-free rate r as a
    ///   decimal fraction. Stored on the model but not used by the
    ///   CreditGrades survival function
    /// * `barrier_uncertainty` - Log-barrier volatility `λ` (lognormal std dev
    ///   of the default barrier; Finger et al. 2002), a non-negative decimal.
    ///   `0.30` is the value calibrated in the original paper
    /// * `mean_recovery` - Barrier mean recovery as a decimal fraction in
    ///   `(0, 1]`; sets the barrier level and asset value
    ///   `V_0 = E + D * mean_recovery`, not the recovery on a priced obligation
    ///
    /// # Errors
    ///
    /// Returns an error for nonfinite or nonpositive equity and debt inputs,
    /// out-of-domain recovery or barrier uncertainty, or unrepresentable firm
    /// assets, barrier or asset volatility.
    pub fn credit_grades(
        equity_value: f64,
        equity_vol: f64,
        total_debt: f64,
        risk_free_rate: f64,
        barrier_uncertainty: f64,
        mean_recovery: f64,
    ) -> Result<Self> {
        if !equity_value.is_finite()
            || !equity_vol.is_finite()
            || !total_debt.is_finite()
            || !risk_free_rate.is_finite()
            || !mean_recovery.is_finite()
        {
            return Err(finstack_quant_core::Error::Validation(
                "CreditGrades inputs must be finite".to_string(),
            ));
        }
        if equity_value <= 0.0 || equity_vol <= 0.0 || total_debt <= 0.0 {
            return Err(InputError::NonPositiveValue.into());
        }
        if !(0.0 < mean_recovery && mean_recovery <= 1.0) {
            return Err(Error::Validation(format!(
                "credit_grades: mean_recovery must be in (0, 1], got {mean_recovery}"
            )));
        }
        if !(barrier_uncertainty.is_finite() && barrier_uncertainty >= 0.0) {
            return Err(Error::Validation(format!(
                "credit_grades: barrier_uncertainty (log-barrier vol λ) must be \
                 finite and >= 0, got {barrier_uncertainty}"
            )));
        }

        let barrier = total_debt * mean_recovery;
        let v0 = equity_value + barrier;
        if !v0.is_finite() {
            return Err(Error::Validation(
                "CreditGrades asset value is not representable".into(),
            ));
        }
        let sigma_v = ScaledFloat::new(equity_vol)
            .mul_scaled(ScaledFloat::new(equity_value))
            .div_scaled(ScaledFloat::new(v0))
            .checked_value()?;

        Self::new(
            v0,
            sigma_v,
            barrier,
            risk_free_rate,
            0.0,
            MertonBarrierType::FirstPassage {
                barrier_growth_rate: 0.0,
            },
            AssetDynamics::CreditGrades {
                barrier_uncertainty,
                mean_recovery,
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::super::{AssetDynamics, MertonBarrierType, MertonModel};
    use crate::credit::{MertonEquityControls, MertonPdControls, MertonPdMeasure};
    const EQUITY: MertonEquityControls = MertonEquityControls {
        max_iterations: 100,
        value_rel_tol: 1e-11,
        vol_rel_tol: 1e-11,
    };
    const PD: MertonPdControls = MertonPdControls {
        measure: MertonPdMeasure::RiskNeutral,
        log_tail_tolerance: 1e-11,
    };

    use super::{CdsProxyFit, SurvivalBasis};
    fn quote() -> CdsProxyFit {
        CdsProxyFit {
            quote_bp: 514.1992454779548,
            recovery: 0.4,
            debt_barrier: 80.0,
            risk_free_rate: 0.04,
            maturity: 5.0,
            asset_value: 100.0,
            payout_rate: 0.0,
            intervals: 20,
            bracket: [0.2, 0.4],
            vol_tolerance: 1e-13,
            max_iterations: 100,
            quote_tolerance_bp: 1e-8,
        }
    }
    #[test]
    fn proxy_rejects_out_of_range_recovery() {
        for recovery in [-0.1, 1.0, 1.5] {
            assert!(
                MertonModel::from_cds_proxy_spread(CdsProxyFit {
                    recovery,
                    ..quote()
                })
                .is_err()
            );
        }
    }

    #[test]
    fn implied_equity_from_known_asset() {
        let m = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let (equity, equity_vol) = m.implied_equity(1.0).expect("healthy firm");
        // E should be V*N(d1) - B*e^(-rT)*N(d2)
        assert!(
            equity.is_finite() && equity > 0.0,
            "Equity should be finite and positive, got {equity}"
        );
        assert!(
            equity_vol.is_finite() && equity_vol > 0.0,
            "Equity vol should be finite and positive, got {equity_vol}"
        );
        // With V=100, B=80, sigma=0.20, r=0.05, T=1:
        // d1 = (ln(1.25) + (0.05 + 0.02)*1) / 0.2 = (0.2231 + 0.07) / 0.2 = 1.4657
        // d2 = 1.4657 - 0.2 = 1.2657
        // E = 100*N(1.4657) - 80*e^(-0.05)*N(1.2657) ~ 100*0.9286 - 76.10*0.8972 ~ 24.59
        assert!((equity - 24.59).abs() < 1.0, "Equity={equity}");
    }

    #[test]
    fn from_equity_recovers_known_values() {
        // Independent erfc evaluation of terminal call price and elasticity.
        let (equity, equity_vol) = (24.58883544392775, 0.7553325612207933);
        let m_calibrated =
            MertonModel::from_equity(equity, equity_vol, 80.0, 0.05, 0.0, 1.0, EQUITY)
                .expect("calibration")
                .0;
        assert!(
            (m_calibrated.asset_value() - 100.0).abs() < 0.5,
            "Asset value should recover: got {}",
            m_calibrated.asset_value()
        );
        assert!(
            (m_calibrated.asset_vol() - 0.20).abs() < 0.01,
            "Asset vol should recover: got {}",
            m_calibrated.asset_vol()
        );
    }

    #[test]
    fn terminal_proxy_recovers_known_vol_and_payout() {
        // Independent quarterly Gaussian CDF/ACT360 midpoint worksheet.
        for (payout_rate, quote_bp, expected) in [
            (0.0, 514.1992454779548, 0.05141992454779549),
            (0.04, 813.0850466362544, 0.08130850466362545),
        ] {
            let firm = MertonModel::new(
                100.0,
                0.25,
                80.0,
                0.04,
                payout_rate,
                MertonBarrierType::Terminal,
                AssetDynamics::GeometricBrownian,
            )
            .unwrap();
            assert!(
                (firm
                    .cds_proxy_spread(5.0, 0.4, 20, SurvivalBasis::TerminalProxy)
                    .unwrap()
                    - expected)
                    .abs()
                    < 1e-12
            );
            let (model, residual) = MertonModel::from_cds_proxy_spread(CdsProxyFit {
                payout_rate,
                quote_bp,
                ..quote()
            })
            .unwrap();
            assert!((model.asset_vol() - 0.25).abs() < 1e-6);
            assert!((model.payout_rate() - payout_rate).abs() < 1e-12);
            assert!(residual.abs() <= 1e-8);
        }
    }

    #[test]
    fn terminal_proxy_distinguishes_local_roots() {
        // Two independently resolved CREDIT-04 roots at ten-decimal precision.
        for (bracket, expected) in [([0.09, 0.15], 0.1103819574), ([0.2, 0.35], 0.2501900528)] {
            let (model, residual) = MertonModel::from_cds_proxy_spread(CdsProxyFit {
                asset_value: 110.0,
                debt_barrier: 100.0,
                risk_free_rate: 0.03,
                payout_rate: 0.08,
                quote_bp: 2000.0,
                bracket,
                ..quote()
            })
            .unwrap();
            assert!((model.asset_vol() - expected).abs() < 5.1e-11);
            assert!(residual.abs() <= 1e-8);
        }
    }

    #[test]
    fn terminal_proxy_rejects_invalid_trials_and_unattainable_quotes() {
        // Independent Gaussian PD decreases from 1.72297238e-7 at 4.5y to 1.67009289e-7 at 5y.
        let fit = CdsProxyFit {
            quote_bp: 200.0,
            risk_free_rate: 0.05,
            bracket: [0.04109375, 0.4],
            ..quote()
        };
        assert!(
            MertonModel::from_cds_proxy_spread(fit)
                .unwrap_err()
                .to_string()
                .contains("nonincreasing")
        );
        let (model, _) = MertonModel::from_cds_proxy_spread(CdsProxyFit {
            bracket: [0.15, 0.4],
            ..fit
        })
        .unwrap();
        assert!(
            (model
                .cds_proxy_spread(5.0, 0.4, 20, SurvivalBasis::TerminalProxy)
                .unwrap()
                - 0.02)
                .abs()
                < 1e-8
        );
        assert!(
            MertonModel::from_cds_proxy_spread(CdsProxyFit {
                quote_bp: 10_000.0,
                debt_barrier: 40.0,
                ..quote()
            })
            .is_err()
        );
    }

    #[test]
    fn implied_equity_with_payout_rate() {
        // With q > 0, equity should be lower than the q=0 case because
        // the asset leaks value via dividends.
        let m_no_q = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let m_with_q = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            0.03,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");

        let (eq_no_q, _) = m_no_q.implied_equity(1.0).expect("healthy firm");
        let (eq_with_q, _) = m_with_q.implied_equity(1.0).expect("healthy firm");

        assert!(
            eq_with_q < eq_no_q,
            "Equity with payout should be lower: q=0 -> {eq_no_q}, q=0.03 -> {eq_with_q}"
        );
    }

    #[test]
    fn from_equity_roundtrips_with_payout_rate() {
        // Independent erfc evaluation of terminal call price and elasticity.
        let (equity, equity_vol) = (22.764125453783123, 0.7871052000240569);
        let m_cal = MertonModel::from_equity(equity, equity_vol, 80.0, 0.05, 0.02, 1.0, EQUITY)
            .expect("calibration")
            .0;

        assert!(
            (m_cal.asset_value() - 100.0).abs() < 0.5,
            "Asset value should recover with q=0.02: got {}",
            m_cal.asset_value()
        );
        assert!(
            (m_cal.asset_vol() - 0.20).abs() < 0.01,
            "Asset vol should recover with q=0.02: got {}",
            m_cal.asset_vol()
        );
        assert!(
            (m_cal.payout_rate() - 0.02).abs() < 1e-10,
            "Payout rate should be preserved: got {}",
            m_cal.payout_rate()
        );
    }

    // Near-zero equity guards (W-10)

    #[test]
    fn implied_equity_rejects_near_zero_equity() {
        // A deeply distressed firm: V far below B with low vol drives the
        // call-option equity value to ~0, so the equity-vol division would
        // otherwise blow up to inf/NaN.
        let m = MertonModel::new(
            1.0,
            0.05,
            1.0e9,
            0.05,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let res = m.implied_equity(1.0);
        assert!(
            res.is_err(),
            "near-zero implied equity should be rejected, got {res:?}"
        );
    }

    #[test]
    fn from_equity_rejects_near_zero_equity() {
        // The represented asset state cannot reproduce this tiny equity within
        // the requested precision. The input itself remains admissible.
        let result = MertonModel::from_equity(1.0e-12, 0.30, 80.0, 0.05, 0.0, 1.0, EQUITY);
        assert!(matches!(
            result,
            Err(finstack_quant_core::Error::Computation(_))
        ));
    }

    // Non-convergence test

    #[test]
    fn from_equity_rejects_invalid_inputs() {
        assert!(
            MertonModel::from_equity(0.0, 0.30, 80.0, 0.05, 0.0, 1.0, EQUITY).is_err(),
            "Zero equity should be rejected"
        );
        assert!(
            MertonModel::from_equity(25.0, -0.30, 80.0, 0.05, 0.0, 1.0, EQUITY).is_err(),
            "Negative vol should be rejected"
        );
        assert!(
            MertonModel::from_equity(25.0, 0.30, 0.0, 0.05, 0.0, 1.0, EQUITY).is_err(),
            "Zero debt should be rejected"
        );
        assert!(
            MertonModel::from_equity(25.0, 0.30, 80.0, 0.05, 0.0, 0.0, EQUITY).is_err(),
            "Zero maturity should be rejected"
        );
    }

    // from_target_pd calibration tests

    #[test]
    fn from_target_pd_roundtrips() {
        let target_pd = 0.05; // 5% cumulative PD over 5 years
        let m = MertonModel::from_target_pd(200.0, 0.25, 0.04, 0.0, target_pd, 5.0, PD)
            .expect("cal")
            .0;
        let actual_pd = m.default_probability(5.0).expect("valid model horizon");
        assert!(
            (actual_pd - target_pd).abs() < 1e-6,
            "PD should match target: got {actual_pd}, want {target_pd}"
        );
    }

    #[test]
    fn from_target_pd_higher_pd_higher_barrier() {
        let m_low = MertonModel::from_target_pd(200.0, 0.25, 0.04, 0.0, 0.01, 5.0, PD)
            .expect("low")
            .0;
        let m_high = MertonModel::from_target_pd(200.0, 0.25, 0.04, 0.0, 0.10, 5.0, PD)
            .expect("high")
            .0;
        assert!(
            m_high.debt_barrier() > m_low.debt_barrier(),
            "Higher PD target should need higher barrier: low={}, high={}",
            m_low.debt_barrier(),
            m_high.debt_barrier()
        );
    }

    #[test]
    fn from_target_pd_realistic_credit_grades() {
        // BB: annual PD ~20bp → 5Y cumulative ~1.0%
        let bb_pd = 0.009950166250831947;
        let m_bb = MertonModel::from_target_pd(200.0, 0.20, 0.045, 0.0, bb_pd, 5.0, PD)
            .expect("BB")
            .0;
        assert!(
            (m_bb.default_probability(5.0).expect("valid model horizon") - bb_pd).abs() < 1e-6,
            "BB PD mismatch"
        );

        // B: annual PD ~200bp → 5Y cumulative ~9.5%
        let b_pd = 0.09516258196404043;
        let m_b = MertonModel::from_target_pd(140.0, 0.30, 0.045, 0.0, b_pd, 5.0, PD)
            .expect("B")
            .0;
        assert!(
            (m_b.default_probability(5.0).expect("valid model horizon") - b_pd).abs() < 1e-6,
            "B PD mismatch"
        );

        // CCC: annual PD ~400bp → 5Y cumulative ~18.1%
        let ccc_pd = 0.18126924692201815;
        let m_ccc = MertonModel::from_target_pd(115.0, 0.40, 0.045, 0.0, ccc_pd, 5.0, PD)
            .expect("CCC")
            .0;
        assert!(
            (m_ccc.default_probability(5.0).expect("valid model horizon") - ccc_pd).abs() < 1e-6,
            "CCC PD mismatch"
        );

        assert!(m_bb.debt_barrier() < 200.0);
        assert!(m_b.debt_barrier() < 140.0);
        assert!(m_ccc.debt_barrier() < 115.0);
    }

    #[test]
    fn from_target_pd_rejects_invalid_inputs() {
        assert!(MertonModel::from_target_pd(0.0, 0.25, 0.04, 0.0, 0.05, 5.0, PD).is_err());
        assert!(MertonModel::from_target_pd(200.0, 0.25, 0.04, 0.0, 1.0, 5.0, PD).is_err());
        assert!(MertonModel::from_target_pd(200.0, 0.25, 0.04, 0.0, -0.01, 5.0, PD).is_err());
        // Zero asset volatility gives a degenerate step-function PD.
        assert!(MertonModel::from_target_pd(200.0, 0.0, 0.04, 0.0, 0.05, 5.0, PD).is_err());
        // A zero target PD is unattainable for any interior barrier.
        assert!(MertonModel::from_target_pd(200.0, 0.25, 0.04, 0.0, 0.0, 5.0, PD).is_err());
    }

    // CreditGrades cross-checks

    #[test]
    fn credit_grades_asset_value_matches_formula() {
        // V_0 = E + D * R_mean
        let e = 25.0;
        let d = 80.0;
        let r_mean = 0.40;
        let m = MertonModel::credit_grades(e, 0.50, d, 0.04, 0.30, r_mean).expect("cg");
        let expected_v = 57.0;
        assert!(
            (m.asset_value() - expected_v).abs() < 1e-10,
            "V = E + D*R_mean = {expected_v}, got {}",
            m.asset_value()
        );
    }

    #[test]
    fn credit_grades_barrier_matches_formula() {
        // Barrier = D * R_mean
        let d = 80.0;
        let r_mean = 0.40;
        let m = MertonModel::credit_grades(25.0, 0.50, d, 0.04, 0.30, r_mean).expect("cg");
        let expected_barrier = 32.0;
        assert!(
            (m.debt_barrier() - expected_barrier).abs() < 1e-10,
            "Barrier = D*R_mean = {expected_barrier}, got {}",
            m.debt_barrier()
        );
    }

    #[test]
    fn credit_grades_asset_vol_matches_formula() {
        // sigma_V = sigma_E * E / V_0
        let e = 25.0;
        let sigma_e = 0.50;
        let d = 80.0;
        let r_mean = 0.40;
        let m = MertonModel::credit_grades(e, sigma_e, d, 0.04, 0.30, r_mean).expect("cg");
        let expected_sigma_v = 0.21929824561403508;
        assert!(
            (m.asset_vol() - expected_sigma_v).abs() < 1e-10,
            "sigma_V = sigma_E * E / V_0 = {expected_sigma_v}, got {}",
            m.asset_vol()
        );
    }

    #[test]
    fn credit_grades_higher_equity_vol_higher_pd() {
        let m_low = MertonModel::credit_grades(25.0, 0.30, 80.0, 0.04, 0.30, 0.40).expect("cg");
        let m_high = MertonModel::credit_grades(25.0, 0.70, 80.0, 0.04, 0.30, 0.40).expect("cg");
        assert!(
            m_high
                .default_probability(5.0)
                .expect("valid model horizon")
                > m_low.default_probability(5.0).expect("valid model horizon"),
            "Higher equity vol should increase CG PD"
        );
    }

    /// `implied_equity` must reject a non-positive horizon explicitly
    /// (matching `implied_spread` and `simulate_paths`) rather than letting
    /// `horizon = 0` silently return intrinsic value with a meaningless
    /// "equity vol".
    #[test]
    fn implied_equity_rejects_non_positive_horizon() {
        let m = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        assert!(m.implied_equity(0.0).is_err(), "horizon=0 must error");
        assert!(
            m.implied_equity(-1.0).is_err(),
            "negative horizon must error"
        );
        assert!(
            m.implied_equity(f64::NAN).is_err(),
            "NaN horizon must error"
        );
    }

    /// The CreditGrades constructor must reject out-of-domain inputs instead
    /// of silently building a nonsensical model: `mean_recovery > 1` yields a
    /// barrier above face debt, and a negative `barrier_uncertainty` was
    /// previously clamped to 0 at compute time, silently discarding it.
    #[test]
    fn credit_grades_rejects_out_of_range_recovery_and_negative_lambda() {
        assert!(
            MertonModel::credit_grades(25.0, 0.50, 80.0, 0.04, 0.30, 1.5).is_err(),
            "mean_recovery > 1 must be rejected"
        );
        assert!(
            MertonModel::credit_grades(25.0, 0.50, 80.0, 0.04, 0.30, -0.1).is_err(),
            "negative mean_recovery must be rejected"
        );
        assert!(
            MertonModel::credit_grades(25.0, 0.50, 80.0, 0.04, -0.30, 0.40).is_err(),
            "negative barrier_uncertainty must be rejected"
        );
    }

    #[test]
    fn credit_grades_barrier_uncertainty_affects_pd() {
        let low_lambda =
            MertonModel::credit_grades(25.0, 0.50, 80.0, 0.04, 0.10, 0.40).expect("cg");
        let high_lambda =
            MertonModel::credit_grades(25.0, 0.50, 80.0, 0.04, 0.60, 0.40).expect("cg");
        assert_ne!(
            low_lambda
                .default_probability(5.0)
                .expect("valid model horizon"),
            high_lambda
                .default_probability(5.0)
                .expect("valid model horizon"),
            "CreditGrades barrier uncertainty must feed the survival function"
        );
    }

    #[test]
    fn implied_equity_rejects_jump_diffusion() {
        let model = MertonModel::new(
            100.0,
            0.20,
            80.0,
            0.05,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::JumpDiffusion {
                jump_intensity: 0.5,
                jump_mean: -0.30,
                jump_vol: 0.15,
                omitted_mass_budget: 1e-16,
                max_terms: 1_000_000,
            },
        )
        .expect("valid");
        assert!(model.implied_equity(1.0).is_err());
    }

    /// Reference value for the CreditGrades survival formula (Finger et al. 2002).
    ///
    /// Every other CreditGrades test asserts only structural properties
    /// (monotonicity, sensitivity), so a subtle regression — e.g. dropping
    /// the `exp(λ²)` leverage factor or the `λ²` term in `a_t²` — would pass
    /// them all. Reference values computed with an independent Python
    /// implementation of the Technical Document survival function
    /// `P = Φ(−A/2 + ln d/A) − d·Φ(−A/2 − ln d/A)` with `A² = σ_V²t + λ²`,
    /// `d = (V₀/B)·e^{λ²}`, and the constructor mapping `V₀ = E + D·R̄`,
    /// `σ_V = σ_E·E/V₀`, `B = D·R̄`:
    ///   E=25, σ_E=0.50, D=80, λ=0.30, R̄=0.40
    ///   → PD(1y) = 0.10002066946020438, PD(5y) = 0.3349985804601995.
    #[test]
    fn credit_grades_pd_matches_independent_finger_reference() {
        let m = MertonModel::credit_grades(25.0, 0.50, 80.0, 0.04, 0.30, 0.40).expect("cg");
        assert!(m.asset_value() > 0.0);
        assert!(m.asset_vol() > 0.0);
        assert!(matches!(m.dynamics(), AssetDynamics::CreditGrades { .. }));
        assert!(matches!(
            m.barrier_type(),
            MertonBarrierType::FirstPassage { .. }
        ));

        let pd_1y = m.default_probability(1.0).expect("valid model horizon");
        let pd_5y = m.default_probability(5.0).expect("valid model horizon");
        assert!(
            pd_5y > 0.0 && pd_5y < 1.0,
            "PD should be in (0,1), got {pd_5y}"
        );
        // Tolerance 1e-9: the reference uses Python's erf-based normal CDF,
        // which differs from this crate's norm_cdf by O(1e-11) in the tails.
        // A structural regression (e.g. losing exp(λ²)) moves PD by O(1e-2).
        assert!(
            (pd_1y - 0.100_020_669_460_204_38).abs() < 1e-9,
            "CreditGrades 1y PD {pd_1y:.15} != independent reference 0.100020669460204"
        );
        assert!(
            (pd_5y - 0.334_998_580_460_199_5).abs() < 1e-9,
            "CreditGrades 5y PD {pd_5y:.15} != independent reference 0.334998580460200"
        );
    }
}
