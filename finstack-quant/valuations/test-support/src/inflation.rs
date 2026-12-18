//! Shared test fixtures and helpers for inflation swap tests.

use crate::test_helpers::flat_discount_curve_with_day_count;
use finstack_quant_core::currency::Currency;
use finstack_quant_core::dates::{Date, DateExt, DayCount};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::scalars::{
    InflationExpectedRelease, InflationIndex, InflationObservation,
};
use finstack_quant_core::market_data::term_structures::InflationCurve;
use finstack_quant_core::math::interp::{ExtrapolationPolicy, InterpStyle};
use finstack_quant_core::money::Money;

// Explicit index quotes for CPI 300 at 1, 5, 10 and 30 years. Prepared
// offline using Decimal annual compounding for the rates used by this suite.
const CPI_FORWARDS: &[(f64, [f64; 4])] = &[
    (
        -0.02,
        [294.0, 271.17623904, 245.12184206626407, 163.64529581473116],
    ),
    (
        -0.01,
        [297.0, 285.29701497, 271.3146225026413, 221.91011201648413],
    ),
    (0.0, [300.0, 300.0, 300.0, 300.0]),
    (
        0.001,
        [
            300.3,
            301.5030030015003,
            303.01353606307566,
            309.13172626443054,
        ],
    ),
    (
        0.005,
        [
            301.5,
            307.5753759384375,
            315.3420396122372,
            348.4200248686037,
        ],
    ),
    (
        0.01,
        [303.0, 315.30301503, 331.38663762336137, 404.3546745998717],
    ),
    (
        0.015,
        [
            304.5,
            323.1852011653125,
            348.16224750754503,
            468.9240661472568,
        ],
    ),
    (
        0.02,
        [306.0, 331.22424096, 365.69832599842715, 543.4084752310062],
    ),
    (
        0.025,
        [
            307.5,
            339.4224638671875,
            384.02536325890736,
            629.2702737245374,
        ],
    ),
    (
        0.03,
        [309.0, 347.78222229, 403.17491380323656, 728.1787413568981],
    ),
    (
        0.05,
        [315.0, 382.88446875, 488.6683880332324, 1296.5827125451985],
    ),
    (0.20, [360.0, 746.496, 1857.52092672, 71212.89413993094]),
];

/// Build a flat inflation curve with constant CPI growth rate
///
/// # Arguments
///
/// * `id` - Curve identifier the market context is keyed by.
/// * `base` - Curve base date; knot times (1, 5, 10, 30 years) are measured from it.
/// * `base_cpi` - Index level at `base`. These quotes use 300.
/// * `annual_inflation_rate` - Annually compounded CPI growth rate, as a decimal, applied to every knot.
///
/// # Errors
///
/// Returns an error if the specified curve has no fixture or its knots are invalid.
pub fn flat_inflation_curve(
    id: &str,
    base: Date,
    base_cpi: f64,
    annual_inflation_rate: f64,
) -> finstack_quant_core::Result<InflationCurve> {
    let &(_, [one, five, ten, thirty]) = CPI_FORWARDS
        .iter()
        .find(|(rate, _)| base_cpi == 300.0 && *rate == annual_inflation_rate)
        .ok_or_else(|| {
            finstack_quant_core::Error::Validation(format!(
                "missing CPI fixture for base {base_cpi}, inflation {annual_inflation_rate}"
            ))
        })?;
    let knots = [
        (0.0, base_cpi),
        (1.0, one),
        (5.0, five),
        (10.0, ten),
        (30.0, thirty),
    ];

    InflationCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots(knots)
        .build()
}

/// Build a realistic inflation curve with term structure
///
/// # Arguments
///
/// * `id` - Curve identifier the market context is keyed by.
/// * `base` - Curve base date.
pub fn realistic_inflation_curve(id: &str, base: Date) -> InflationCurve {
    // CPI 300. Front-end 2.5%, mid 2.0%, long 1.8% annual inflation.
    let knots = [
        (0.0, 300.0),
        (0.25, 301.875),
        (0.5, 303.75),
        (1.0, 307.5),
        (2.0, 314.1),
        (5.0, 331.5),
        (10.0, 359.1),
        (30.0, 510.9),
    ];
    InflationCurve::builder(id)
        .base_date(base)
        .day_count(DayCount::Act365F)
        .interp(InterpStyle::LogLinear)
        .extrapolation(ExtrapolationPolicy::Flat)
        .knots(knots)
        .build()
        .unwrap()
}

// Monthly fixings from the cutoff back through month -24. Prepared offline
// at 0.2% monthly growth in Decimal, one row per contracted starting level.
const CPI_HISTORY: &[[f64; 25]] = &[
    [
        100.0,
        99.8003992015968,
        99.60119680798084,
        99.40239202393298,
        99.20398405582134,
        99.00597211159814,
        98.80835540079654,
        98.61113313452749,
        98.41430452547654,
        98.21786878790074,
        98.02182513762548,
        97.8261727920414,
        97.6309109701012,
        97.43603889231657,
        97.24155578075506,
        97.04746085903699,
        96.85375335233232,
        96.66043248735761,
        96.46749749237286,
        96.2749475971785,
        96.08278203311228,
        95.89100003304618,
        95.69960083138342,
        95.50858366405531,
        95.31794776851827,
    ],
    [
        100.6,
        100.39920159680639,
        100.19880398882873,
        99.99880637607657,
        99.79920796015627,
        99.60000794426773,
        99.40120553320132,
        99.20279993333466,
        99.0047903526294,
        98.80717600062815,
        98.60995608845124,
        98.41312982879366,
        98.2166964359218,
        98.02065512567047,
        97.8250051154396,
        97.6297456241912,
        97.43487587244631,
        97.24039508228175,
        97.04630247732709,
        96.85259728276158,
        96.65927872531095,
        96.46634603324446,
        96.27379843637172,
        96.08163516603963,
        95.88985545512938,
    ],
    [
        290.0,
        289.4211576846307,
        288.84347074314445,
        288.26693686940564,
        287.6915537618819,
        287.1173191236346,
        286.54423066231,
        285.9722860901297,
        285.401483123882,
        284.83181948491216,
        284.26329289911394,
        283.69590109692007,
        283.12964181329346,
        282.56451278771806,
        282.00051176418964,
        281.43763649120723,
        280.8758847217637,
        280.315254213337,
        279.7557427278813,
        279.1973480318176,
        278.6400678960256,
        278.08390009583394,
        277.5288424110119,
        276.9748926257604,
        276.422048528703,
    ],
    [
        300.0,
        299.4011976047904,
        298.8035904239425,
        298.2071760717989,
        297.611952167464,
        297.0179163347944,
        296.42506620238964,
        295.83339940358246,
        295.2429135764296,
        294.65360636370224,
        294.0654754128765,
        293.4785183761242,
        292.8927329103036,
        292.3081166769497,
        291.72466734226515,
        291.14238257711094,
        290.56126005699696,
        289.9812974620728,
        289.4024924771186,
        288.8248427915355,
        288.24834609933686,
        287.67300009913856,
        287.0988024941503,
        286.5257509921659,
        285.9538433055548,
    ],
    [
        301.35483870967744,
        300.75333204558626,
        300.15302599359904,
        299.5539181572845,
        298.9560061449945,
        298.35928756985476,
        297.76376004975526,
        297.1694212073406,
        296.5762686700006,
        295.98430006986086,
        295.39351304377334,
        294.8039052333067,
        294.21547428473724,
        293.6282178490392,
        293.0421335818754,
        292.45721914358825,
        291.87347219918985,
        291.2908904183531,
        290.7094714754023,
        290.1292130493037,
        289.55011282365643,
        288.9721684866831,
        288.3953777312206,
        287.8197382547112,
        287.2452477591928,
    ],
    [
        1000.0,
        998.003992015968,
        996.0119680798084,
        994.0239202393298,
        992.0398405582133,
        990.0597211159813,
        988.0835540079655,
        986.111331345275,
        984.1430452547654,
        982.1786878790074,
        980.2182513762549,
        978.261727920414,
        976.3091097010121,
        974.3603889231657,
        972.4155578075506,
        970.4746085903698,
        968.5375335233232,
        966.604324873576,
        964.6749749237285,
        962.749475971785,
        960.8278203311228,
        958.9100003304618,
        956.9960083138342,
        955.0858366405531,
        953.1794776851827,
    ],
];

/// Build a simple inflation index with historical observations
///
/// # Arguments
///
/// * `id` - Index identifier the market context is keyed by.
/// * `base` - Explicit knowledge cutoff. This synthetic fixture releases each
///   monthly print on its first day and declares that schedule for thirty years.
/// * `base_cpi` - CPI level at `base`, selecting a row of fixed observations.
/// * `ccy` - Currency the index is quoted in.
pub fn simple_index(id: &str, base: Date, base_cpi: f64, ccy: Currency) -> InflationIndex {
    let history = CPI_HISTORY
        .iter()
        .find(|row| row[0] == base_cpi)
        .expect("missing CPI observation fixture");
    let observations = history
        .iter()
        .enumerate()
        .rev()
        .map(|(months_back, &value)| {
            let date = base
                .replace_day(1)
                .expect("valid monthly anchor")
                .add_months(-i32::try_from(months_back).expect("monthly offset"))
                .expect("valid date shift");
            InflationObservation {
                reference_month: date,
                value,
                available_on: date,
            }
        })
        .collect();
    let expected_releases = (1..=360)
        .map(|months| {
            let reference_month = base
                .replace_day(1)
                .expect("valid monthly anchor")
                .add_months(months)
                .expect("valid monthly shift");
            InflationExpectedRelease {
                reference_month,
                expected_release: reference_month,
                known_on: base,
            }
        })
        .collect();
    InflationIndex::new(id, observations, ccy, base)
        .unwrap()
        .with_expected_releases(expected_releases)
        .unwrap()
}

/// Build a comprehensive market context for testing
///
/// # Arguments
///
/// * `as_of` - Valuation date and base date of every curve in the context.
/// * `inflation_rate` - Annually compounded CPI growth, as a decimal, of the flat `US-CPI-U` curve.
/// * `discount_rate` - Continuously compounded zero rate, as a decimal, of the flat `USD-OIS` curve.
pub fn standard_market(as_of: Date, inflation_rate: f64, discount_rate: f64) -> MarketContext {
    let disc =
        flat_discount_curve_with_day_count(discount_rate, as_of, "USD-OIS", DayCount::Act365F);
    let infl_curve = flat_inflation_curve("US-CPI-U", as_of, 300.0, inflation_rate)
        .expect("valid CPI curve fixture");
    let index = simple_index("US-CPI-U", as_of, 300.0, Currency::USD);

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(infl_curve)
        .expect("insert market curve")
        .insert_inflation_index(index)
}

/// Build a market with realistic curves
///
/// # Arguments
///
/// * `as_of` - Valuation date and base date of every curve in the context.
pub fn realistic_market(as_of: Date) -> MarketContext {
    let disc = flat_discount_curve_with_day_count(0.045, as_of, "USD-OIS", DayCount::Act365F); // 4.5% nominal rate
    let infl_curve = realistic_inflation_curve("US-CPI-U", as_of);
    let index = simple_index("US-CPI-U", as_of, 300.0, Currency::USD);

    MarketContext::new()
        .insert(disc)
        .expect("insert market curve")
        .insert(infl_curve)
        .expect("insert market curve")
        .insert_inflation_index(index)
}

/// Standard notional for tests
pub fn standard_notional() -> Money {
    Money::new(1_000_000.0, Currency::USD).expect("valid money fixture")
}

/// Large notional for sensitivity tests
pub fn large_notional() -> Money {
    Money::new(100_000_000.0, Currency::USD).expect("valid money fixture")
}

/// Tolerance for PV checks (0.01 basis point of notional)
///
/// # Arguments
///
/// * `notional` - Trade notional the tolerance scales with.
pub fn pv_tolerance(notional: Money) -> f64 {
    notional.amount() * 1e-6
}
