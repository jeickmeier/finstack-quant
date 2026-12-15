//! Compose first-exit probabilities under the event order in the dated credit
//! study. A facility can default only when the borrower defaults while it is open.

use super::{
    ExitCause, PredictSurvivalFit, RiskPopulation, SurvivalPoint, append, check_entity, invalid,
};
use crate::check_workspace;
use finstack_quant_core::Result;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

/// Borrower default and conditional loan exits for one verified opening exposure.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FacilityPathSpec {
    /// Borrower identifier associated with the default projection.
    pub issuer: String,
    /// Issuer owning the facility in the loan records. Must match issuer.
    pub owner: String,
    /// Nonblank ID of this loan spell. Use a new ID for a replacement facility.
    pub facility: String,
    /// Calendar quarter ordinal of this loan's first at-risk interval.
    pub start: i32,
    /// One-based loan age at step one, equal to the origin quarter plus two minus start.
    pub entry: u32,
    /// Last contractual quarter of exposure in one-based loan age, at least entry.
    pub maturity_age: u32,
    /// Borrower path with default as its only cause. Its as_of quarter is the origin.
    pub borrower: PredictSurvivalFit,
    /// Facility path given borrower survival, with refinancing then prepayment.
    /// Fit on open pre-maturity intervals, excluding borrower defaults and contractual
    /// payoffs. Match the borrower origin, horizon and scenario. Only pre-maturity
    /// hazards enter the joint calculation.
    pub conditional: PredictSurvivalFit,
}

/// Joint quarterly loan outcomes conditional on an open facility at the origin.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FacilityPathFit {
    /// Borrower key common to both inputs.
    pub issuer: String,
    /// Individual loan spell identifier.
    pub facility: String,
    /// Origin quarter ordinal. Step one ends in the next quarter.
    pub as_of: i32,
    /// Common scenario name.
    pub scenario: String,
    /// Columns in default, maturity, refinancing and prepayment order.
    pub causes: Vec<ExitCause>,
    /// First-exit probabilities and remaining mass, with zero hazards after closure.
    pub curve: Vec<SurvivalPoint>,
}

// Reject mismatched or tampered cumulative records, even though the joint
// recursion consumes the conditional hazards rather than the marginal levels.
fn validate_curve(path: &PredictSurvivalFit, causes: &[ExitCause]) -> Result<()> {
    if path.causes != causes {
        return Err(invalid("unexpected cause order on a facility input path"));
    }
    let mut survival = 1.;
    let mut incidence = vec![0.; causes.len()];
    for (i, point) in path.curve.iter().enumerate() {
        if point.quarter as usize != i + 1
            || point.hazards.len() != causes.len()
            || point.incidence.len() != causes.len()
            || point
                .hazards
                .iter()
                .chain(&point.incidence)
                .chain([&point.survival])
                .any(|p| !(0.0..=1.0).contains(p))
        {
            return Err(invalid(
                "expected consecutive quarterly probabilities in cause order",
            ));
        }
        let stay = 1. - point.hazards.iter().sum::<f64>();
        let tolerance = 64. * f64::EPSILON * (i + 1) as f64;
        if stay < 0. || (point.survival - survival * stay).abs() > tolerance {
            return Err(invalid(
                "inconsistent survival or overfull conditional exit hazards",
            ));
        }
        for ((mass, h), reported) in incidence
            .iter_mut()
            .zip(&point.hazards)
            .zip(&point.incidence)
        {
            *mass += survival * h;
            if (*mass - reported).abs() > tolerance {
                return Err(invalid(
                    "cumulative incidence does not match its hazard sequence",
                ));
            }
        }
        survival *= stay;
    }
    Ok(())
}

/// Allocate borrower default and conditional facility exits along a common scenario.
///
/// Each quarter, default takes precedence. At contractual maturity all
/// survivors pay off. Earlier, only surviving borrowers can refinance or
/// prepay. An exited loan stays closed even if the borrower later defaults.
///
/// # Arguments
///
/// * `spec` - Verified loan and issuer identities, first risk quarter, one-based
///   entry and maturity ages, and two aligned quarterly paths in decimal
///   probabilities. The second path must condition on borrower survival.
///
/// # Errors
///
/// Rejects mismatched keys, dates, scenarios, ages, populations, cause order,
/// horizons or incoherent hazard and cumulative probability records.
pub fn facility_path(spec: &FacilityPathSpec) -> Result<FacilityPathFit> {
    use ExitCause::{Default, Maturity, Prepayment, Refinancing};
    let borrower = &spec.borrower;
    let exits = &spec.conditional;
    check_entity(RiskPopulation::Facility, &spec.owner, Some(&spec.facility))?;
    let n = borrower.curve.len();
    check_workspace(n.saturating_mul(24))?;
    let age = i64::from(borrower.as_of) + 2 - i64::from(spec.start);
    if spec.issuer != spec.owner
        || spec.entry == 0
        || age != i64::from(spec.entry)
        || spec.entry > spec.maturity_age
        || borrower.population != RiskPopulation::Borrower
        || exits.population != RiskPopulation::Facility
        || borrower.as_of != exits.as_of
        || borrower.scenario.trim().is_empty()
        || borrower.scenario != exits.scenario
        || n == 0
        || n != exits.curve.len()
        || borrower.as_of.checked_add_unsigned(n as u32).is_none()
    {
        return Err(invalid(
            "facility and borrower paths require a common owner, scenario, origin, horizon and valid loan age",
        ));
    }
    validate_curve(borrower, &[Default])?;
    validate_curve(exits, &[Refinancing, Prepayment])?;

    let mut curve = Vec::with_capacity(n);
    let terminal = spec.maturity_age - spec.entry + 1;
    let mut open = true;
    for (credit, loan) in borrower.curve.iter().zip(&exits.curve) {
        let d = credit.hazards[0];
        let survivor = 1. - d;
        let (hazards, stay) = if !open {
            (vec![0.; 4], 0.)
        } else if credit.quarter == terminal {
            (vec![d, survivor, 0., 0.], 0.)
        } else {
            let refinance = loan.hazards[0];
            let prepay = loan.hazards[1];
            (
                vec![d, 0., survivor * refinance, survivor * prepay],
                survivor * (1. - (refinance + prepay)),
            )
        };
        append(&mut curve, credit.quarter, hazards, stay);
        open = stay > 0.;
    }
    Ok(FacilityPathFit {
        issuer: spec.issuer.clone(),
        facility: spec.facility.clone(),
        as_of: borrower.as_of,
        scenario: borrower.scenario.clone(),
        causes: vec![Default, Maturity, Refinancing, Prepayment],
        curve,
    })
}

pub(crate) fn facility_path_example() -> FacilityPathSpec {
    let mut borrower = PredictSurvivalFit {
        population: RiskPopulation::Borrower,
        causes: vec![ExitCause::Default],
        as_of: 10,
        scenario: "base".into(),
        curve: vec![],
    };
    let mut conditional = PredictSurvivalFit {
        population: RiskPopulation::Facility,
        causes: vec![ExitCause::Refinancing, ExitCause::Prepayment],
        as_of: 10,
        scenario: "base".into(),
        curve: vec![],
    };
    for (q, d) in [(1, 0.1), (2, 0.2), (3, 0.3)] {
        append(&mut borrower.curve, q, vec![d], 1. - d);
        append(&mut conditional.curve, q, vec![0.25, 0.15], 0.6);
    }
    FacilityPathSpec {
        issuer: "Juniper".into(),
        owner: "Juniper".into(),
        facility: "loan-1".into(),
        start: 10,
        entry: 2,
        maturity_age: 3,
        borrower,
        conditional,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nalgebra::SMatrix;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-13, "{a} != {b}");
    }

    #[test]
    fn facility_matches_independent_absorbing_transition_matrices() -> Result<()> {
        let mut request = facility_path_example();
        let mut grades = crate::migration::predict_migration_example();
        grades.fit.as_of = request.borrower.as_of;
        grades.default_risk = request.borrower.clone();
        grades.x.resize(3, vec![]);
        let rating = crate::predict_migration(&grades)?;
        for term in [2, 3, 4, 16] {
            request.maturity_age = term;
            request.facility = format!("loan-{term}");
            let loan = facility_path(&request)?;
            let mut cumulative = SMatrix::<f64, 5, 5>::identity();
            for (i, d) in [0.1, 0.2, 0.3].into_iter().enumerate() {
                let age = i as u32 + 2;
                let mut step = SMatrix::<f64, 5, 5>::identity();
                // State zero is open. Every other state is absorbing.
                let transition = if age == term {
                    [0., d, 1. - d, 0., 0.]
                } else {
                    [0.6 * (1. - d), d, 0., 0.25 * (1. - d), 0.15 * (1. - d)]
                };
                for (j, p) in transition.iter().enumerate() {
                    step[(0, j)] = *p;
                }
                cumulative *= step;
                let row = &loan.curve[i];
                close(row.survival, cumulative[(0, 0)]);
                close(row.incidence.iter().sum::<f64>() + row.survival, 1.);
                for (j, p) in row.incidence.iter().enumerate() {
                    close(*p, cumulative[(0, j + 1)]);
                }
                let pd = request.borrower.curve[i].incidence[0];
                assert!(row.incidence[0] <= pd + 1e-15);
                for grade in &rating.transitions[i][..2] {
                    close(grade[2], pd);
                }
            }
        }
        Ok(())
    }

    #[test]
    fn refinancing_or_prepayment_removes_the_loan_before_later_default() -> Result<()> {
        let mut spec = facility_path_example();
        for j in [0, 1] {
            for row in &mut spec.conditional.curve {
                row.hazards = vec![0., 0.];
                row.hazards[j] = 1.;
                row.incidence = row.hazards.clone();
                row.survival = 0.;
            }
            let result = facility_path(&spec)?;
            for row in result.curve {
                close(row.survival, 0.);
                close(row.incidence[0], 0.1);
                close(row.incidence[j + 2], 0.9);
            }
        }
        Ok(())
    }

    #[test]
    fn concurrent_loans_keep_separate_exits_and_censoring() -> Result<()> {
        use crate::{EvaluateSurvivalSpec, SurvivalForecast, evaluate_survival};
        let mut spec = facility_path_example();
        let mut rows = Vec::new();
        for (loan, observed, event) in [
            ("a", 1, Some(ExitCause::Refinancing)),
            ("b", 2, Some(ExitCause::Default)),
            ("c", 1, None),
        ] {
            spec.facility = loan.into();
            let path = facility_path(&spec)?;
            rows.push(SurvivalForecast {
                issuer: path.issuer,
                facility: Some(path.facility),
                origin: path.as_of,
                trained_through: path.as_of,
                probability: path.curve[1].incidence[0],
                observed,
                event,
                available: path.as_of + observed as i32,
            });
        }
        let scores = evaluate_survival(&EvaluateSurvivalSpec {
            population: RiskPopulation::Facility,
            cause: ExitCause::Default,
            horizon: 2,
            as_of: 12,
            rows,
        })?;
        assert_eq!((scores.count, scores.issuers, scores.censored), (3, 1, 1));
        // Loan A exits before C is censored. B carries weight two at default.
        assert_eq!(scores.observed, Some(2. / 3.));
        assert_eq!(scores.brier_se, None);
        Ok(())
    }

    #[test]
    fn facility_rejects_incompatible_paths_and_invalid_keys() {
        let mutations: [fn(&mut FacilityPathSpec); 15] = [
            |s| s.owner = "other".into(),
            |s| s.facility.clear(),
            |s| s.conditional.as_of -= 1,
            |s| s.conditional.scenario = "stress".into(),
            |s| s.start += 1,
            |s| s.entry = 0,
            |s| s.maturity_age = 1,
            |s| s.borrower.population = RiskPopulation::Facility,
            |s| s.conditional.causes.reverse(),
            |s| s.conditional.curve.truncate(1),
            |s| s.borrower.curve[1].quarter = 1,
            |s| s.conditional.curve[0].hazards[0] = 0.9,
            |s| s.conditional.curve[1].incidence[0] = 0.19,
            |s| s.borrower.curve[2].survival = f64::NAN,
            |s| {
                s.start = i32::MAX;
                s.borrower.as_of = i32::MAX;
                s.conditional.as_of = i32::MAX;
            },
        ];
        for change in mutations {
            let mut spec = facility_path_example();
            change(&mut spec);
            assert!(facility_path(&spec).is_err());
        }
    }

    // Frozen negative control from the 240-name 2025 Q3 pre-remediation
    // example. BoxCo had a two-quarter-old loan in step one. This is a
    // deliberate comparison of the old independent marginal fits, not
    // the Q2-origin linked study. See tests/golden/facility.R.
    #[test]
    fn boxco_independent_hazard_exceeds_borrower_pd_but_joint_path_cannot() -> Result<()> {
        let mut spec = facility_path_example();
        spec.issuer = "BoxCo".into();
        spec.owner = spec.issuer.clone();
        spec.start = 8102;
        spec.maturity_age = 16;
        spec.borrower.as_of = 8102;
        spec.conditional.as_of = 8102;
        spec.borrower.curve.clear();
        spec.conditional.curve.clear();
        let mut old_pd = 0.;
        let mut old_open = 1.;
        for (i, x) in [1.3409335, 1.3589575226021913].into_iter().enumerate() {
            let age = (2. + i as f64).ln();
            let odds = (-5.318808698835652 - 0.240570182381089 * x
                + 0.12884260808462616 * (32. + i as f64).ln())
            .exp();
            let d = odds / (1. + odds);
            let loan =
                (-4.4891792759285005 - 0.1979347277657615 * x - 0.3246454618091027 * age).exp();
            let r =
                (-3.6736709247851316 + 0.4246709482612745 * x - 0.012034539822988207 * age).exp();
            let p =
                (-3.3384518416419904 - 0.2267034164995575 * x - 0.04584481742609845 * age).exp();
            old_open /= 1. + loan + r + p;
            old_pd += old_open * loan;
            let z = 1. + r + p;
            append(&mut spec.borrower.curve, i as u32 + 1, vec![d], 1. - d);
            append(
                &mut spec.conditional.curve,
                i as u32 + 1,
                vec![r / z, p / z],
                1. / z,
            );
            assert!(old_pd > spec.borrower.curve[i].incidence[0]);
            if i == 0 {
                close(old_pd, 0.006386589075923495);
            }
        }
        close(old_pd, 0.011574291406409021);
        let path = facility_path(&spec)?;
        close(path.curve[0].incidence[0], 0.005514399468708532);
        close(path.curve[1].incidence[0], 0.010638421062789961);
        close(path.curve[1].incidence[2], 0.07991558853144551);
        close(path.curve[1].incidence[3], 0.04501993111149955);
        close(path.curve[1].survival, 0.8644260592942649);
        assert!(path.curve[1].incidence[0] < spec.borrower.curve[1].incidence[0]);
        Ok(())
    }
}
