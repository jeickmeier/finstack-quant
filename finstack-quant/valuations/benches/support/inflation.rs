//! US CPI observations shared by rates and inflation-linked bond benchmarks.

use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt};
use finstack_quant_core::market_data::scalars::{InflationIndex, InflationObservation};
use time::Month;

// October 2019 to January 2025. Decimal monthly compounding at 0.2%
// starting at 250, prepared offline as unrounded synthetic CPI observations.
const US_CPI: [f64; 64] = [
    250.0,
    250.5,
    251.001,
    251.503002,
    252.006008004,
    252.510020020008,
    253.01504006004802,
    253.52107014016812,
    254.02811228044845,
    254.53616850500936,
    255.04524084201935,
    255.5553313237034,
    256.0664419863508,
    256.5785748703235,
    257.09173202006417,
    257.6059154841043,
    258.1211273150725,
    258.6373695697026,
    259.154644308842,
    259.67295359745975,
    260.19229950465467,
    260.71268410366395,
    261.2341094718713,
    261.75657769081505,
    262.2800908461967,
    262.80465102788907,
    263.33026032994485,
    263.8569208506047,
    264.38463469230595,
    264.91340396169056,
    265.44323076961393,
    265.9741172311532,
    266.50606546561545,
    267.0390775965467,
    267.57315575173976,
    268.1083020632433,
    268.64451866736977,
    269.1818077047045,
    269.7201713201139,
    270.25961166275414,
    270.8001308860796,
    271.3417311478518,
    271.8844146101475,
    272.4281834393678,
    272.9730398062465,
    273.518985885859,
    274.06602385763074,
    274.614155905346,
    275.1633842171567,
    275.713710985591,
    276.2651384075622,
    276.8176686843773,
    277.3713040217461,
    277.92604662978954,
    278.48189872304914,
    279.03886252049523,
    279.59694024553625,
    280.15613412602727,
    280.71644639427933,
    281.2778792870679,
    281.84043504564204,
    282.4041159157333,
    282.9689241475648,
    283.5348619958599,
];

pub(super) fn index(as_of: Date) -> InflationIndex {
    let start = Date::from_calendar_date(2019, Month::October, 1).expect("first CPI month");
    let observations = US_CPI
        .into_iter()
        .zip(0..)
        .map(|(value, i)| InflationObservation {
            reference_month: start.add_months(i).expect("CPI reference month"),
            value,
            available_on: as_of,
        })
        .collect();
    InflationIndex::new(
        "US-CPI-U",
        observations,
        finstack_quant_core::market_data::scalars::InflationSeries::new(
            "US-CPI-U",
            "fixture=100",
            false,
            Currency::USD,
            "first",
        ),
        as_of,
    )
    .expect("inflation index")
    .with_expected_releases(
        finstack_quant_valuations_test_support::inflation::simple_index(
            "US-CPI-U",
            as_of,
            300.0,
            Currency::USD,
        )
        .get_expected_releases()
        .to_vec(),
    )
    .expect("explicit releases")
}
