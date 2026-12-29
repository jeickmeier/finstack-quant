//! Published lending examples with results computed from their corresponding inputs.

use crate::credit::{
    entity_recovery::{
        self, ClaimLien, ClaimObligor, CollateralPool, EntityClaim, RecoveryEntity,
        RecoveryStructure,
    },
    lgd::{
        BetaRecovery, CollateralPiece, CreditConversionFactor, DownturnLgd, EadCalculator,
        SeniorityCalibration, SeniorityClass, WorkoutCollateralType, WorkoutCosts, WorkoutLgd,
    },
    liability_management::{
        ExchangeOffer, ExchangeType, LmeTerms, analyze_exchange_offer, analyze_lme,
    },
    lme_recovery::{self, LmeStep, UptierExchange},
    scoring::{
        self, AltmanZDoublePrimeInput, AltmanZPrimeInput, AltmanZScoreInput, CreditScoreRequest,
        OhlsonOScoreInput, ZmijewskiInput,
    },
};
use finstack_quant_core::{Result, currency::Currency, money::Money, schema::example};
use serde_json::Value;
use time::macros::date;

pub(super) fn downturn_lgd() -> Result<Vec<Value>> {
    example(&DownturnLgd::regulatory_floor(0.05, 0.25)?)
}

fn revolver() -> Result<EadCalculator> {
    EadCalculator::new(80.0, 40.0, CreditConversionFactor::new(0.5)?)
}

pub(super) fn ead_calculator() -> Result<Vec<Value>> {
    example(&revolver()?)
}

pub(super) fn seniority_calibration() -> Result<Vec<Value>> {
    // These moments yield exact beta shapes even after schema example rounding.
    example(&SeniorityCalibration {
        source: "Illustrative secured recoveries".into(),
        classes: vec![(SeniorityClass::SeniorSecured, BetaRecovery::new(0.5, 0.25)?)],
    })
}

fn workout() -> Result<WorkoutLgd> {
    WorkoutLgd::builder()
        .collateral(CollateralPiece::new(
            WorkoutCollateralType::Receivables,
            80.0,
            0.25,
        )?)
        .workout_years(1.0)
        .discount_rate(0.05)
        .costs(WorkoutCosts::new(0.03, 0.02)?)
        .build()
}

pub(super) fn workout_lgd() -> Result<Vec<Value>> {
    example(&workout()?)
}

pub(super) fn workout_lgd_result() -> Result<Vec<Value>> {
    example(&workout()?.evaluate(revolver()?.ead()?)?)
}

fn offer() -> ExchangeOffer {
    let usd = |amount: i64| Money::from((amount, Currency::USD));
    ExchangeOffer {
        position_id: "loan-42".into(),
        valuation_date: date!(2026 - 03 - 31),
        exchange_type: ExchangeType::Discount,
        holdout_pv: usd(45),
        replacement_claims_pv: usd(80),
        tender_cash_pv: usd(2),
        equity_pv: usd(0),
        minimum_gain: usd(1),
        old_par: Some(usd(100)),
    }
}

pub(super) fn exchange_offer() -> Result<Vec<Value>> {
    example(&offer())
}

pub(super) fn exchange_offer_analysis() -> Result<Vec<Value>> {
    example(&analyze_exchange_offer(&offer())?)
}

fn tender() -> LmeTerms {
    LmeTerms::TenderOffer {
        notional: 100.0,
        participation_fraction: 0.75,
        ebitda: Some(20.0),
        purchase_price_fraction: 0.82,
    }
}

pub(super) fn lme_terms() -> Result<Vec<Value>> {
    example(&tender())
}

pub(super) fn lme_analysis() -> Result<Vec<Value>> {
    example(&analyze_lme(&tender())?)
}

fn structure() -> RecoveryStructure {
    let usd = |amount: i64| Money::from((amount, Currency::USD));
    let owes = |entity: &str| ClaimObligor {
        entity: entity.into(),
        rank: 1,
        cap: None,
    };
    RecoveryStructure {
        entities: vec![
            RecoveryEntity {
                id: "HoldCo".into(),
                assets: usd(5),
                administrative_cost: None,
                owner: None,
            },
            RecoveryEntity {
                id: "OpCo".into(),
                assets: usd(40),
                administrative_cost: Some(usd(2)),
                owner: Some("HoldCo".into()),
            },
        ],
        pools: vec![CollateralPool {
            id: "plant".into(),
            entity: "OpCo".into(),
            value: usd(75),
            haircut: 0.2,
        }],
        claims: vec![
            EntityClaim {
                id: "term-loan".into(),
                amount: usd(80),
                liens: vec![ClaimLien {
                    pool: "plant".into(),
                    rank: 1,
                }],
                obligors: vec![owes("OpCo"), owes("HoldCo")],
            },
            EntityClaim {
                id: "notes".into(),
                amount: usd(50),
                liens: vec![],
                obligors: vec![owes("HoldCo")],
            },
        ],
        intercompany: vec![],
    }
}

pub(super) fn recovery_structure() -> Result<Vec<Value>> {
    example(&structure())
}

pub(super) fn entity_recovery() -> Result<Vec<Value>> {
    example(&entity_recovery::entity_recovery(&structure())?)
}

/// 60% of the term loan moves ahead of the rest at a 10% discount.
fn uptier() -> LmeStep {
    LmeStep::Uptier {
        exchanges: vec![UptierExchange {
            claim: "term-loan".into(),
            participation: 0.6,
            exchange_rate: 0.9,
            new_claim: "first-out-loan".into(),
        }],
    }
}

pub(super) fn lme_step() -> Result<Vec<Value>> {
    example(&uptier())
}

pub(super) fn lme_recovery() -> Result<Vec<Value>> {
    example(&lme_recovery::lme_recovery(&structure(), &[uptier()])?)
}

pub(super) fn altman_z_score_input() -> Result<Vec<Value>> {
    example(&AltmanZScoreInput {
        working_capital_to_total_assets: 0.1,
        retained_earnings_to_total_assets: 0.2,
        ebit_to_total_assets: 0.15,
        market_equity_to_total_liabilities: 2.0,
        sales_to_total_assets: 1.8,
    })
}

pub(super) fn altman_z_prime_input() -> Result<Vec<Value>> {
    example(&AltmanZPrimeInput {
        working_capital_to_total_assets: 0.1,
        retained_earnings_to_total_assets: 0.2,
        ebit_to_total_assets: 0.15,
        book_equity_to_total_liabilities: 1.5,
        sales_to_total_assets: 1.8,
    })
}

pub(super) fn altman_z_double_prime_input() -> Result<Vec<Value>> {
    example(&AltmanZDoublePrimeInput {
        working_capital_to_total_assets: 0.1,
        retained_earnings_to_total_assets: 0.2,
        ebit_to_total_assets: 0.15,
        book_equity_to_total_liabilities: 1.5,
    })
}

pub(super) fn ohlson_o_score_input() -> Result<Vec<Value>> {
    example(&OhlsonOScoreInput {
        log_total_assets_adjusted: 16.1,
        total_liabilities_to_total_assets: 0.4,
        working_capital_to_total_assets: 0.1,
        current_liabilities_to_current_assets: 0.5,
        liabilities_exceed_assets: 0.0,
        net_income_to_total_assets: 0.1,
        funds_from_operations_to_total_liabilities: 0.3,
        negative_net_income_two_years: 0.0,
        net_income_change: 0.1,
    })
}

const ZMIJEWSKI: ZmijewskiInput = ZmijewskiInput {
    net_income_to_total_assets: 0.1,
    total_liabilities_to_total_assets: 0.4,
    current_assets_to_current_liabilities: 2.0,
};
const SCORE_REQUEST: CreditScoreRequest = CreditScoreRequest::ZmijewskiScore(ZMIJEWSKI);

pub(super) fn zmijewski_input() -> Result<Vec<Value>> {
    example(&ZMIJEWSKI)
}

pub(super) fn credit_score_request() -> Result<Vec<Value>> {
    example(&SCORE_REQUEST)
}

pub(super) fn credit_score_report() -> Result<Vec<Value>> {
    example(&scoring::credit_score_report(&SCORE_REQUEST)?)
}

pub(super) fn scoring_result() -> Result<Vec<Value>> {
    example(&scoring::zmijewski_score(&ZMIJEWSKI)?)
}
