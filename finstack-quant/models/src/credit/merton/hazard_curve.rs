use super::{AssetDynamics, MertonBarrierType, MertonModel};
use finstack_quant_core::dates::{Date, DayCount};
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::{Error, InputError, Result};

/// Origin convention and interpretation of the sampled survival law.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SurvivalBasis {
    /// Sample terminal marginals at the requested knots only.
    TerminalProxy,
    /// First passage or CreditGrades with unit survival at the origin.
    Unconditional,
    /// CreditGrades conditional on being alive at the origin.
    AliveConditional,
}

impl SurvivalBasis {
    /// Canonical wire name.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unconditional => "unconditional",
            Self::AliveConditional => "alive_conditional",
            Self::TerminalProxy => "terminal_proxy",
        }
    }
}

/// Survival selection and source-clock context of a hazard export.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MertonHazardTerms {
    /// Explicit interpretation of sampled survival.
    pub survival_basis: SurvivalBasis,
    /// Registered calendar identifier required for business-day clocks.
    pub calendar_id: Option<String>,
}

impl MertonModel {
    /// Export piecewise-constant ending-interval intensities and the raw origin default mass.
    /// The last intensity continues beyond the final knot. A terminal proxy reproduces
    /// the sampled marginals only.
    ///
    /// # Arguments
    ///
    /// * `id` - Identifier of the resulting market curve.
    /// * `base_date` - Source valuation date at time zero.
    /// * `tenors` - Strictly increasing positive finite source year fractions from the base date.
    /// * `recovery` - Obligation recovery as a decimal fraction of par in `[0, 1]`.
    /// * `day_count` - Source clock for mapping dates to the supplied tenor axis.
    /// * `terms` - Survival basis and calendar context required by the clock.
    pub fn to_hazard_curve(
        &self,
        id: &str,
        base_date: Date,
        tenors: &[f64],
        recovery: f64,
        day_count: DayCount,
        terms: MertonHazardTerms,
    ) -> Result<(HazardCurve, f64)> {
        if tenors.is_empty() {
            return Err(InputError::TooFewPoints.into());
        }
        let (origin_pd, origin_log) = self.survival_origin(terms.survival_basis)?;
        let mut knots = Vec::with_capacity(tenors.len());
        let (mut prev_t, mut prev_log) = (0.0, origin_log);
        for &t in tenors {
            if !t.is_finite() || t <= prev_t {
                return Err(Error::Validation(
                    "hazard tenors must be finite, positive and strictly increasing".into(),
                ));
            }
            let log = self.next_log_survival(t, prev_log)?;
            let rate = (prev_log - log) / (t - prev_t);
            if !rate.is_finite() || (log < prev_log && rate == 0.0) {
                return Err(Error::Validation(
                    "interval hazard is not representable".into(),
                ));
            }
            knots.push((t, rate));
            (prev_t, prev_log) = (t, log);
        }
        let curve = HazardCurve::builder(id)
            .base_date(base_date)
            .day_count(day_count)
            .calendar_id_opt(terms.calendar_id)
            .knots(knots)
            .recovery_rate(recovery)
            .build()?;
        Ok((curve, origin_pd))
    }

    pub(super) fn survival_origin(&self, basis: SurvivalBasis) -> Result<(f64, f64)> {
        let valid = match self.dynamics {
            AssetDynamics::CreditGrades {
                barrier_uncertainty,
                ..
            } => {
                if basis == SurvivalBasis::Unconditional && barrier_uncertainty > 0.0 {
                    return Err(Error::Validation(
                        "CreditGrades origin default mass requires alive_conditional survival"
                            .into(),
                    ));
                }
                basis != SurvivalBasis::TerminalProxy
            }
            _ => match self.barrier_type {
                MertonBarrierType::Terminal => basis == SurvivalBasis::TerminalProxy,
                MertonBarrierType::FirstPassage { .. } => basis == SurvivalBasis::Unconditional,
            },
        };
        if !valid {
            return Err(Error::Validation(
                "survival basis incompatible with structural default law".into(),
            ));
        }
        let (pd, log) = self.log_tails(0.0)?;
        if !log.is_finite() || log > 0.0 || (basis != SurvivalBasis::AliveConditional && log != 0.0)
        {
            return Err(Error::Validation("invalid survival at the origin".into()));
        }
        Ok((pd.exp(), log))
    }

    pub(super) fn next_log_survival(&self, t: f64, previous: f64) -> Result<f64> {
        let (_, log) = self.log_tails(t)?;
        if !log.is_finite() || log > previous {
            return Err(Error::Validation(format!(
                "requires finite nonincreasing log survival at {t} years"
            )));
        }
        Ok(log)
    }
}

#[cfg(test)]
mod tests {
    use finstack_quant_core::dates::DayCount;

    use super::*;
    fn terms(survival_basis: SurvivalBasis) -> MertonHazardTerms {
        MertonHazardTerms {
            survival_basis,
            calendar_id: None,
        }
    }

    #[test]
    fn to_hazard_curve_survival_matches_pd() {
        let m = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let base =
            finstack_quant_core::dates::Date::from_calendar_date(2026, time::Month::March, 1)
                .expect("valid date");
        let (hc, _) = m
            .to_hazard_curve(
                "TEST",
                base,
                &[1.0, 3.0, 5.0, 7.0, 10.0],
                0.40,
                DayCount::Act365F,
                terms(SurvivalBasis::TerminalProxy),
            )
            .expect("hc");
        // Standalone Gaussian worksheet, log(V/B) + (r - sigma^2/2)T in the probit.
        assert!((hc.sp(5.0).unwrap() - 0.6834733387388287).abs() < 1e-13);
    }
    #[test]
    fn conditional_export_preserves_credit_grades_origin() {
        let model = MertonModel::credit_grades(25.0, 0.5, 80.0, 0.04, 0.3, 0.4).unwrap();
        let (curve, origin) = model
            .to_hazard_curve(
                "CG",
                time::macros::date!(2026 - 03 - 01),
                &[1.0],
                0.4,
                DayCount::Act365F,
                terms(SurvivalBasis::AliveConditional),
            )
            .unwrap();
        // Independent Finger worksheet in CREDIT-04, rounded to ten decimal places.
        assert!((origin - 0.0361517749).abs() < 5.1e-11);
        assert!((curve.default_prob(0.0, 1.0).unwrap() - 0.0662644728).abs() < 5.1e-11);
    }

    #[test]
    fn to_hazard_curve_hazard_rates_positive() {
        let m = MertonModel::new(
            100.0,
            0.30,
            80.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let base =
            finstack_quant_core::dates::Date::from_calendar_date(2026, time::Month::March, 1)
                .expect("valid date");
        let (hc, _) = m
            .to_hazard_curve(
                "TEST2",
                base,
                &[1.0, 3.0, 5.0],
                0.40,
                DayCount::Act365F,
                terms(SurvivalBasis::TerminalProxy),
            )
            .expect("hc");
        // All hazard rates should be positive for a risky firm
        for t in [0.5, 1.0, 2.0, 3.0, 4.0, 5.0] {
            let hr = hc.hazard_rate(t).expect("valid hazard rate");
            assert!(
                hr > 0.0,
                "Hazard rate at t={t} should be positive, got {hr}"
            );
        }
    }

    #[test]
    fn to_hazard_curve_riskier_firm_higher_hazard() {
        let base =
            finstack_quant_core::dates::Date::from_calendar_date(2026, time::Month::March, 1)
                .expect("valid date");
        let m_safe = MertonModel::new(
            100.0,
            0.15,
            50.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let m_risky = MertonModel::new(
            100.0,
            0.30,
            85.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let (hc_safe, _) = m_safe
            .to_hazard_curve(
                "SAFE",
                base,
                &[1.0, 5.0, 10.0],
                0.40,
                DayCount::Act365F,
                terms(SurvivalBasis::TerminalProxy),
            )
            .expect("hc");
        let (hc_risky, _) = m_risky
            .to_hazard_curve(
                "RISKY",
                base,
                &[1.0, 5.0, 10.0],
                0.40,
                DayCount::Act365F,
                terms(SurvivalBasis::TerminalProxy),
            )
            .expect("hc");
        assert!(
            hc_risky.hazard_rate(3.0).expect("hr") > hc_safe.hazard_rate(3.0).expect("hr"),
            "Riskier firm should have higher hazard rate"
        );
    }

    #[test]
    fn to_hazard_curve_rejects_non_monotonic_survival() {
        // CREDIT-04 sampled terminal PD falls from 0.0906145386 to 0.0207581482.
        let m = MertonModel::new(
            100.0,
            0.2,
            80.0,
            0.1,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .unwrap();
        let base = time::macros::date!(2026 - 03 - 01);
        for ts in [[3.0, 20.0], [3.0, 1.0]] {
            assert!(
                m.to_hazard_curve(
                    "BAD",
                    base,
                    &ts,
                    0.4,
                    DayCount::Act365F,
                    terms(SurvivalBasis::TerminalProxy)
                )
                .is_err()
            );
        }
        assert!(
            m.cds_proxy_spread(20.0, 0.4, 20, SurvivalBasis::TerminalProxy)
                .is_err()
        );
    }

    #[test]
    fn to_hazard_curve_rejects_duplicate_tenors() {
        // Duplicate tenors (after sorting) give dt == 0 with equal survivals,
        // which previously slipped past the monotonic-survival check and emitted
        // a NaN hazard knot (-ln(1)/0). It must now be rejected.
        let m = MertonModel::new(
            120.0,
            0.25,
            100.0,
            0.05,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let base =
            finstack_quant_core::dates::Date::from_calendar_date(2026, time::Month::March, 1)
                .expect("valid date");
        let result = m.to_hazard_curve(
            "DUP",
            base,
            &[1.0, 5.0, 5.0],
            0.40,
            DayCount::Act365F,
            terms(SurvivalBasis::TerminalProxy),
        );
        assert!(
            result.is_err(),
            "duplicate tenors must be rejected, got {result:?}"
        );
    }

    // Hazard curve export

    #[test]
    fn credit_grades_export_does_not_move_an_origin_atom_into_the_first_interval() {
        let base = time::macros::date!(2026 - 03 - 01);
        for (uncertainty, rounds_to_zero) in [(0.30, false), (0.0001, true)] {
            let model = MertonModel::credit_grades(25.0, 0.50, 80.0, 0.04, uncertainty, 0.40)
                .expect("valid CreditGrades");
            if rounds_to_zero {
                assert_eq!(model.default_probability(0.0).unwrap(), 0.0);
            }
            let err = model
                .to_hazard_curve(
                    "CG",
                    base,
                    &[1.0, 5.0],
                    0.40,
                    DayCount::Act365F,
                    terms(SurvivalBasis::Unconditional),
                )
                .unwrap_err();
            assert!(err.to_string().contains("origin default mass"));
            let err = model
                .cds_proxy_spread(1.0, 0.40, 4, SurvivalBasis::Unconditional)
                .unwrap_err();
            assert!(err.to_string().contains("origin default mass"));
        }
    }

    #[test]
    fn zero_uncertainty_credit_grades_exports_with_independent_obligation_recovery() {
        let base = time::macros::date!(2026 - 03 - 01);
        let model =
            MertonModel::credit_grades(25.0, 0.50, 80.0, 0.04, 0.0, 0.40).expect("valid cg");
        let (curve, _) = model
            .to_hazard_curve(
                "CG",
                base,
                &[1.0, 5.0],
                0.60,
                DayCount::Act365F,
                terms(SurvivalBasis::Unconditional),
            )
            .expect("continuous survival");
        assert_eq!(curve.recovery_rate(), 0.60);
        // Standalone Gaussian first-passage survival and quarterly ACT/360
        // midpoint worksheet. Tolerances cover binary64 tail and curve arithmetic.
        assert!((curve.sp(1.0).unwrap() - 0.988_745_281_783_542_2).abs() < 1e-14);
        let spread = model
            .cds_proxy_spread(1.0, 0.60, 4, SurvivalBasis::Unconditional)
            .unwrap();
        assert!((spread - 0.004_418_980_540_846_526).abs() < 1e-14);
        assert!(
            model
                .to_hazard_curve(
                    "CG",
                    base,
                    &[5.0, 1.0],
                    0.60,
                    DayCount::Act365F,
                    terms(SurvivalBasis::Unconditional)
                )
                .is_err()
        );
    }

    #[test]
    fn to_hazard_curve_honours_the_requested_day_count() {
        let m = MertonModel::new(
            100.0,
            0.25,
            80.0,
            0.04,
            0.0,
            MertonBarrierType::Terminal,
            AssetDynamics::GeometricBrownian,
        )
        .expect("valid");
        let base =
            finstack_quant_core::dates::Date::from_calendar_date(2026, time::Month::March, 1)
                .expect("valid date");
        let (hc, _) = m
            .to_hazard_curve(
                "DC",
                base,
                &[1.0, 5.0],
                0.40,
                DayCount::Act360,
                terms(SurvivalBasis::TerminalProxy),
            )
            .expect("hc");
        assert_eq!(hc.day_count(), DayCount::Act360);
    }
}
