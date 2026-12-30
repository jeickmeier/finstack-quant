//! Interpolation styles and extrapolation policies.

/// Extrapolation policy for evaluation outside the knot range.
///
/// Every interpolation strategy honours this policy at both ends of the knot
/// range. Callers must choose an explicit policy:
///
/// - `Flat`: hold the boundary ordinate constant outside the knot range
///   (and return derivative `0.0` strictly outside the knot range).
/// - `Extend`: extend the boundary segment's slope in the interpolation style's
///   working space (table below).
/// - `Error`: refuse to extrapolate; return an explicit error for queries
///   outside `[knots[0], knots[last]]`.
///
/// What `Extend` extends depends on the [`InterpStyle`]:
///
/// | Style | `Extend` extends | On a discount-factor curve | On a rate-valued curve |
/// |---|---|---|---|
/// | `Linear` | the value linearly | - | rates keep trending |
/// | `CubicHermite` | the value linearly, with the end-knot slope | - | rates keep trending |
/// | `LogLinear` | `ln(value)` linearly | flat forward rate | - |
/// | `PiecewiseQuadraticForward` | `ln(value)` linearly | flat forward rate | - |
/// | `MonotoneConvex` | the boundary instantaneous forward | flat forward rate | - |
///
/// The market-standard tail for a discount-factor curve is a flat forward
/// rate (`Extend` with a log-space style). For a curve that stores rates or
/// spreads, holding the last rate constant is `Flat`.
#[derive(
    Copy, Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum ExtrapolationPolicy {
    /// Hold the boundary value constant outside `[knots[0], knots[last]]`.
    Flat,
    /// Extend the boundary segment's slope in the interpolation style's
    /// working space; see the table on [`ExtrapolationPolicy`].
    Extend,
    /// Return an error for queries outside `[knots[0], knots[last]]`.
    Error,
}

/// Enum of supported interpolation styles.
#[derive(
    Copy, Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
#[non_exhaustive]
pub enum InterpStyle {
    /// Linear interpolation in values.
    Linear,
    /// Log‐linear interpolation of positive values.
    LogLinear,
    /// Hagan‐West monotone‐convex interpolation of positive values.
    MonotoneConvex,
    /// Cubic Hermite interpolation (Fritsch‐Butland / Moler PCHIP slopes).
    CubicHermite,
    /// Piecewise quadratic forwards (C¹ forwards and C² log discount factors).
    PiecewiseQuadraticForward,
}

// Display / FromStr are the serde names (`rename_all = "snake_case"`).
impl std::fmt::Display for ExtrapolationPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        serde::Serialize::serialize(self, f)
    }
}

impl std::str::FromStr for ExtrapolationPolicy {
    type Err = crate::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        crate::wire::serde_parse(s)
    }
}

impl std::fmt::Display for InterpStyle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        serde::Serialize::serialize(self, f)
    }
}

impl std::str::FromStr for InterpStyle {
    type Err = crate::Error;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        crate::wire::serde_parse(s)
    }
}

#[cfg(test)]
mod tests {
    use super::super::Interpolator;
    use super::*;

    fn standard_knots() -> Box<[f64]> {
        vec![0.0, 1.0, 2.0, 3.0].into_boxed_slice()
    }

    fn standard_dfs() -> Box<[f64]> {
        vec![1.0, 0.95, 0.9, 0.85].into_boxed_slice()
    }

    #[test]
    fn build_log_linear() {
        let result = Interpolator::new(
            InterpStyle::LogLinear,
            standard_knots(),
            standard_dfs(),
            ExtrapolationPolicy::Extend,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn build_cubic_hermite() {
        let result = Interpolator::new(
            InterpStyle::CubicHermite,
            standard_knots(),
            standard_dfs(),
            ExtrapolationPolicy::Extend,
        );
        assert!(result.is_ok());
    }

    #[test]
    fn signed_linear_and_cubic_accept_negative_values() {
        let linear = Interpolator::new(
            InterpStyle::Linear,
            vec![0.0, 1.0, 2.0].into_boxed_slice(),
            vec![-0.5, -0.2, 0.1].into_boxed_slice(),
            ExtrapolationPolicy::Flat,
        );
        assert!(linear.is_ok());

        let cubic = Interpolator::new(
            InterpStyle::CubicHermite,
            vec![0.0, 1.0, 2.0, 3.0].into_boxed_slice(),
            vec![-1.0, -0.5, 0.0, 0.5].into_boxed_slice(),
            ExtrapolationPolicy::Extend,
        );
        assert!(cubic.is_ok());
    }

    #[test]
    fn positive_strategies_reject_non_positive_values() {
        let knots = vec![0.0, 1.0, 2.0].into_boxed_slice();
        let values = vec![-0.5, 0.2, 0.5].into_boxed_slice();
        for style in [
            InterpStyle::LogLinear,
            InterpStyle::MonotoneConvex,
            InterpStyle::PiecewiseQuadraticForward,
        ] {
            assert!(
                Interpolator::new(
                    style,
                    knots.clone(),
                    values.clone(),
                    ExtrapolationPolicy::Flat
                )
                .is_err(),
                "{style} must reject negative values"
            );
        }
    }

    #[test]
    fn interp_method_all_variants() {
        let styles = vec![
            InterpStyle::Linear,
            InterpStyle::LogLinear,
            InterpStyle::MonotoneConvex,
            InterpStyle::CubicHermite,
            InterpStyle::PiecewiseQuadraticForward,
        ];

        for style in styles {
            let interp = Interpolator::new(
                style,
                standard_knots(),
                standard_dfs(),
                ExtrapolationPolicy::Flat,
            )
            .expect("should build in test");
            assert_eq!(interp.interp(0.0).expect("knot hit"), 1.0, "{style}");
        }
    }

    #[test]
    fn style_method_returns_correct_type() {
        let linear = Interpolator::new(
            InterpStyle::Linear,
            standard_knots(),
            standard_dfs(),
            ExtrapolationPolicy::Flat,
        )
        .expect("should build in test");
        assert_eq!(linear.style(), InterpStyle::Linear);

        let log_linear = Interpolator::new(
            InterpStyle::LogLinear,
            standard_knots(),
            standard_dfs(),
            ExtrapolationPolicy::Flat,
        )
        .expect("should build in test");
        assert_eq!(log_linear.style(), InterpStyle::LogLinear);
    }

    #[test]
    fn interp_style_display_roundtrip() {
        let all = [
            InterpStyle::Linear,
            InterpStyle::LogLinear,
            InterpStyle::MonotoneConvex,
            InterpStyle::CubicHermite,
            InterpStyle::PiecewiseQuadraticForward,
        ];

        for style in &all {
            let label = style.to_string();
            assert!(
                matches!(label.parse::<InterpStyle>(), Ok(value) if value == *style),
                "roundtrip failed for {label}"
            );
        }
    }

    #[test]
    fn interp_style_from_str_rejects_noncanonical_spellings() {
        for rejected in [
            "loglinear",
            "flat_fwd",
            "flat_forward",
            "monotoneconvex",
            "cubichermite",
            "pqf",
            "piecewise_quadratic",
            "Linear",
        ] {
            assert!(rejected.parse::<InterpStyle>().is_err());
        }
    }

    #[test]
    fn interp_style_from_str_unknown() {
        assert!("garbage".parse::<InterpStyle>().is_err());
    }

    #[test]
    fn extrap_policy_display_roundtrip() {
        let all = [
            ExtrapolationPolicy::Flat,
            ExtrapolationPolicy::Extend,
            ExtrapolationPolicy::Error,
        ];

        for policy in &all {
            let label = policy.to_string();
            assert!(
                matches!(label.parse::<ExtrapolationPolicy>(), Ok(value) if value == *policy),
                "roundtrip failed for {label}"
            );
        }
    }

    #[test]
    fn extrap_policy_from_str_rejects_legacy_and_noncanonical_spellings() {
        for rejected in [
            "flat_zero",
            "flat_forward",
            "none",
            "flatzero",
            "flatforward",
            "Flat",
            "Extend",
            "Error",
        ] {
            assert!(
                rejected.parse::<ExtrapolationPolicy>().is_err(),
                "{rejected} must be rejected"
            );
        }
    }

    #[test]
    fn extrap_policy_from_str_unknown() {
        assert!("garbage".parse::<ExtrapolationPolicy>().is_err());
    }
}
