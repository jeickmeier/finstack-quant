//! Compose first-exit probabilities under the event order in the dated credit
//! study. A facility can default only when the borrower defaults while it is open.
//!
//! Both projections use the same scenario and horizon. The nondefault loan
//! hazards apply to borrowers who have survived that step, before the next
//! quarter opens. The contractual term overrides voluntary exits at maturity.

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
    /// Identifier of the original loan spell, which ends on refinancing.
    pub facility: String,
    /// Origin quarter ordinal. Step one ends in the next quarter.
    pub as_of: i32,
    /// Scenario label shared by the borrower and facility projections.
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
/// * `spec` - Use [`crate::FacilityPathSpec`] for one open facility whose owner
///   matches the borrower. Supply the first risk quarter and one-based ages at
///   projection entry and maturity. Give two nonempty paths with the same calendar
///   origin, scenario and length, all probabilities as fractions. The borrower path
///   covers default alone. The facility path gives refinancing then prepayment
///   probabilities conditional on borrower survival.
///
/// # Returns
///
/// One record per forecast step, with hazards and incidence ordered as
/// default, maturity, refinancing and prepayment. Survival is the remaining
/// probability of an open loan. After closure, hazards are zero and cumulative
/// probabilities stay fixed.
///
/// # Errors
///
/// Rejects mismatched keys, dates, scenarios, ages, populations, cause order,
/// horizons or incoherent hazard and cumulative probability records.
///
/// # References
///
/// See [`crate::predict_survival()`] for the discrete competing-risk model
/// behind each input. Default precedence and deterministic term payoff
/// are specific to this facility composition rule.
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
        || u32::try_from(n)
            .ok()
            .and_then(|len| borrower.as_of.checked_add_unsigned(len))
            .is_none()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::schema::credit::facility_path_example;

    fn close(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-13, "{a} != {b}");
    }

    #[test]
    fn facility_matches_independent_absorbing_transition_matrices() -> Result<()> {
        let mut request = facility_path_example();
        let mut grades = crate::schema::credit::predict_migration_example();
        grades.fit.as_of = request.borrower.as_of;
        grades.default_risk = request.borrower.clone();
        grades.x.resize(3, vec![]);
        let rating = crate::predict_migration(&grades)?;
        // tests/reference/facility.R, project() for ages 2..4, columns
        // open, default, maturity, refinancing and prepayment.
        let first = [0.54, 0.10, 0., 0.225, 0.135];
        let second = [0.2592, 0.208, 0., 0.333, 0.1998];
        let end3 = [0., 0.208, 0.432, 0.225, 0.135];
        for (term, states) in [
            (2, [[0., 0.1, 0.9, 0., 0.]; 3]),
            (3, [first, end3, end3]),
            (4, [first, second, [0., 0.28576, 0.18144, 0.333, 0.1998]]),
            (
                16,
                [first, second, [0.108864, 0.28576, 0., 0.37836, 0.227016]],
            ),
        ] {
            request.maturity_age = term;
            request.facility = format!("loan-{term}");
            let loan = facility_path(&request)?;
            assert_eq!(loan.curve.len(), 3);
            assert_eq!(rating.transitions.len(), 3);
            for (i, expected) in states.iter().enumerate() {
                let row = &loan.curve[i];
                close(row.survival, expected[0]);
                assert_eq!(row.incidence.len(), 4);
                for (actual, target) in row.incidence.iter().zip(&expected[1..]) {
                    close(*actual, *target);
                }
                let pd = [0.1, 0.28, 0.496][i];
                close(request.borrower.curve[i].incidence[0], pd);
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
        assert_eq!(scores.observed, Some(0.6666666666666666));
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
    // the Q2-origin linked study. See tests/reference/facility.R.
    #[test]
    fn boxco_independent_hazard_exceeds_borrower_pd_but_joint_path_cannot() -> Result<()> {
        let mut spec = facility_path_example();
        spec.issuer = "BoxCo".into();
        spec.owner = spec.issuer.clone();
        spec.start = 8102;
        spec.maturity_age = 16;
        spec.borrower.as_of = 8102;
        spec.conditional.as_of = 8102;
        // Quarterly paths evaluated by tests/reference/facility.R.
        spec.borrower.curve = vec![
            SurvivalPoint {
                quarter: 1,
                hazards: vec![0.005514399468708532],
                incidence: vec![0.005514399468708532],
                survival: 0.9944856005312914,
            },
            SurvivalPoint {
                quarter: 2,
                hazards: vec![0.0055123634083992235],
                incidence: vec![0.010996365503257222],
                survival: 0.9890036344967428,
            },
        ];
        spec.conditional.curve = vec![
            SurvivalPoint {
                quarter: 1,
                hazards: vec![0.04158227289558254, 0.02371263010296609],
                incidence: vec![0.04158227289558254, 0.02371263010296609],
                survival: 0.9347050970014514,
            },
            SurvivalPoint {
                quarter: 2,
                hazards: vec![0.041715168232771986, 0.023190655396923516],
                incidence: vec![0.08057365326502755, 0.045389053905274715],
                survival: 0.8740372928296977,
            },
        ];
        for (i, old_pd) in [0.006386589075923495, 0.011574291406409021]
            .into_iter()
            .enumerate()
        {
            assert!(old_pd > spec.borrower.curve[i].incidence[0]);
        }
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
