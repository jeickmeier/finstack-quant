//! Free entry and forward-looking job creation with beginning-of-period employment.
//!
//! Employment transitions affect subsequent income shares. Current pay and expected
//! continuation values determine vacancies through the free-entry condition.

use super::{
    economy::{failed, invalid},
    types::*,
};
use finstack_quant_core::{
    Result,
    math::elementary::{exp, pow},
};

#[derive(Clone, Copy)]
pub(crate) struct Job {
    pub wage: f64,
    pub finding: f64,
    pub separation: f64,
    pub value: f64,
    cost: f64,
    theta: f64,
    filling: f64,
}

#[derive(Clone, Copy)]
pub(super) struct Search {
    params: HouseholdSearch,
    pub steady: Job,
    beta: f64,
    benefit: f64,
    production: f64,
}

fn probability(f: f64) -> bool {
    f > 0. && f < 1.
}

impl Job {
    pub(super) fn outcomes(self, u: f64) -> HouseholdJobs {
        let profit = self.filling * self.value - self.cost;
        HouseholdJobs {
            wage: self.wage,
            value: self.value,
            cost: self.cost,
            vacancies: u * self.theta,
            unemployment: u,
            hires: u * self.finding,
            separations: (1. - u) * self.separation,
            finding: self.finding,
            filling: self.filling,
            entry_error: if self.theta > 0. {
                profit.abs()
            } else {
                profit.max(0.)
            },
        }
    }
}

impl HouseholdMatching {
    fn tightness(self, f: f64) -> Result<f64> {
        let theta = match self {
            Self::CobbDouglas {
                efficiency,
                elasticity,
            } if efficiency.is_finite() && efficiency > 0. && probability(elasticity) => {
                pow(f / efficiency, 1. / (1. - elasticity))
            }
            Self::Drw { curvature } if curvature > 0. && curvature.is_finite() => {
                f * pow(1. - pow(f, curvature), -1. / curvature)
            }
            _ => return Err(invalid("invalid matching technology")),
        };
        if !(theta > 0. && theta.is_finite() && f / theta <= 1.) {
            return Err(invalid("infeasible vacancy filling probability"));
        }
        Ok(theta)
    }
    fn fill(self, theta: f64) -> f64 {
        match self {
            Self::CobbDouglas {
                efficiency,
                elasticity,
            } => efficiency * pow(theta, -elasticity),
            Self::Drw { curvature } => pow(1. + pow(theta, curvature), -1. / curvature),
        }
    }
}

impl Search {
    pub(super) fn new(spec: &HouseholdSpec, p: HouseholdSearch) -> Result<Self> {
        if spec.income.len() != 2
            || spec.income[1] <= spec.income[0]
            || !probability(p.bargaining)
            || !(0.0..=1.0).contains(&p.rigidity)
            || !p.separation_elasticity.is_finite()
            || p.separation_elasticity < 0.
        {
            return Err(invalid(
                "search needs two states, positive surplus and admissible wage parameters",
            ));
        }
        let finding = spec.transition[0][1];
        let separation = spec.transition[1][0];
        if !probability(finding) || !probability(separation) {
            return Err(invalid("search needs interior employment probabilities"));
        }
        let theta = p.matching.tightness(finding)?;
        let filling = finding / theta;
        let benefit = spec.income[0];
        let production = spec.income[1];
        let eta = p.bargaining;
        let cost = filling * (1. - eta) * (production - benefit)
            / (1. - spec.beta * (1. - separation) + eta * finding);
        let wage = (1. - eta) * benefit + eta * (production + cost * theta);
        let value = cost / filling;
        if !(cost > 0. && value.is_finite() && wage.is_finite()) {
            return Err(invalid("singular vacancy calibration"));
        }
        Ok(Self {
            params: p,
            steady: Job {
                wage,
                value,
                cost,
                separation,
                finding,
                filling,
                theta,
            },
            beta: spec.beta,
            benefit,
            production,
        })
    }

    pub(super) fn news(&self, shock: f64, continuation: Job) -> Result<Job> {
        let p = self.params;
        let z = self.production + shock;
        let separation = self.steady.separation * exp(-p.separation_elasticity * shock);
        if !(z.is_finite() && z > 0. && probability(separation)) {
            return Err(invalid("match productivity or separation out of range"));
        }
        let cost = self.steady.cost;
        let wage = |theta: f64| {
            let nash = (1. - p.bargaining) * self.benefit + p.bargaining * (z + cost * theta);
            p.rigidity * self.steady.wage + (1. - p.rigidity) * nash
        };
        let value =
            |theta: f64| z - wage(theta) + self.beta * (1. - separation) * continuation.value;
        let fill = |theta: f64| p.matching.fill(theta);
        if value(0.) <= 0.
            || (matches!(p.matching, HouseholdMatching::Drw { .. }) && value(0.) <= cost)
        {
            return Ok(Job {
                wage: wage(0.),
                value: value(0.),
                cost,
                separation,
                finding: 0.,
                filling: 1.,
                theta: 0.,
            });
        }
        // A positive root must have theta <= J(0)/cost because f <= 1.
        let (mut low, mut high) = (0., value(0.) / cost);
        for _ in 0..96 {
            let x = low + (high - low) * 0.5;
            if fill(x) * value(x) > cost {
                low = x;
            } else {
                high = x;
            }
        }
        let theta = high;
        let filling = fill(theta);
        let finding = theta * filling;
        let value = value(theta);
        let wage = wage(theta);
        if !(wage.is_finite()
            && value.is_finite()
            && theta.is_finite()
            && filling > 0.
            && filling <= 1.
            && finding > 0.
            && finding <= 1.)
        {
            return Err(invalid("matching path implies an infeasible probability"));
        }
        if (filling * value - cost).abs() > 1e-11 * cost {
            return Err(failed("job creation failed free entry"));
        }
        Ok(Job {
            wage,
            value,
            cost,
            separation,
            finding,
            filling,
            theta,
        })
    }
}
