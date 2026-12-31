//! Independent rate-only and joint rates-credit lattice controls.
//! Calibration inputs were tabulated offline with 50-decimal arithmetic,
//! log-linear discount factors (1y .96, 2y .91, 3y .86, 5y .78) and
//! exponential survival under constant intensities of 1% and 1.5%.

use finstack_quant_models::trees::tree_framework::{
    LatticeSpread, NodeClaim, NodeState, TreeValuator,
};
use finstack_quant_models::trees::two_factor_rates_credit::{
    NodeCoupon, RatesCreditCalibrationTargets, RatesCreditConfig, RatesCreditTree,
};

/// Unconditional unit at maturity for the discount-only control.
struct UnitAtMaturity;

impl TreeValuator for UnitAtMaturity {
    fn claim_at_maturity(&self, _state: &NodeState) -> finstack_quant_core::Result<NodeClaim> {
        Ok(NodeClaim::settled(1.0))
    }

    fn claim_at_node(
        &self,
        _state: &NodeState,
        continuation_value: f64,
        _dt: f64,
    ) -> finstack_quant_core::Result<NodeClaim> {
        Ok(NodeClaim::settled(continuation_value))
    }
}

/// A zero-recovery claim. The tree folds survival between reset and
/// payment, excluding the reset interval. The product applies that interval
/// and all earlier ones to both redemption and the folded continuation.
struct AliveRedemption(f64);

impl TreeValuator for AliveRedemption {
    fn claim_at_maturity(&self, _state: &NodeState) -> finstack_quant_core::Result<NodeClaim> {
        Ok(NodeClaim::settled(self.0))
    }

    fn claim_at_node(
        &self,
        state: &NodeState,
        continuation: f64,
        dt: f64,
    ) -> finstack_quant_core::Result<NodeClaim> {
        Ok(NodeClaim::settled(
            state.survival_weighted(continuation, dt)?,
        ))
    }
}

#[test]
fn rates_credit_tree_reproduces_disc_curve_when_hazard_is_silent() {
    let mut tree = RatesCreditTree::new(RatesCreditConfig {
        steps: 50,
        rate_vol: 0.01,
        hazard_vol: 0.0,
        ..Default::default()
    });
    let targets = RatesCreditCalibrationTargets {
        times: vec![
            0.0,
            0.1,
            0.2,
            0.3,
            0.4,
            0.5,
            0.6,
            0.7000000000000001,
            0.8,
            0.8999999999999999,
            1.0,
            1.1,
            1.2,
            1.3,
            1.4000000000000001,
            1.5,
            1.6,
            1.7000000000000002,
            1.7999999999999998,
            1.9,
            2.0,
            2.1,
            2.2,
            2.3000000000000003,
            2.4,
            2.5,
            2.6,
            2.7,
            2.8000000000000003,
            2.9,
            3.0,
            3.1,
            3.2,
            3.3000000000000003,
            3.4000000000000004,
            3.5,
            3.5999999999999996,
            3.7,
            3.8,
            3.9000000000000004,
            4.0,
            4.1,
            4.2,
            4.3,
            4.4,
            4.5,
            4.6000000000000005,
            4.699999999999999,
            4.8,
            4.9,
            5.0,
        ],
        discount_factors: vec![
            1.0,
            0.9959261213978506,
            0.9918688392825663,
            0.9878280860420743,
            0.9838037943397453,
            0.9797958971132712,
            0.9758043275735477,
            0.9718290192035611,
            0.9678699057572798,
            0.963926921258551,
            0.96,
            0.9548787947813001,
            0.9497849090864461,
            0.9447181971770129,
            0.93967851409203,
            0.9346657156438338,
            0.9296796584139431,
            0.924720199748955,
            0.9197871977564638,
            0.9148805113010016,
            0.91,
            0.9048718925480884,
            0.8997726834324828,
            0.8947022098028822,
            0.8896603097266933,
            0.8846468221838588,
            0.879661587061715,
            0.8747044451498782,
            0.8697752381351603,
            0.8648738085965131,
            0.86,
            0.8558117774180465,
            0.8516439515900418,
            0.8474964231832586,
            0.8433690933487226,
            0.8392618637188565,
            0.8351746364051359,
            0.8311073139957559,
            0.8270597995533097,
            0.8230319966124781,
            0.8190238091777308,
            0.8150351417210381,
            0.8110658991795942,
            0.8071159869535518,
            0.8031853109037674,
            0.7992737773495575,
            0.795381293066466,
            0.7915077652840423,
            0.7876531016836305,
            0.7838172103961687,
            0.78,
        ],
        integrated_hazards: vec![0.001; 50],
        recovery_rate: 0.40,
    };
    tree.calibrate(&targets).expect("calibrate");
    let price = tree
        .price_with_node_coupons(LatticeSpread::continuous(0.0), &UnitAtMaturity, &[])
        .expect("price");
    assert!((price - 0.78).abs() < 1e-4, "discount price {price}");
}

#[test]
fn rates_credit_tree_correlation_extremes_price_survival_weighted_coupon() {
    let targets = RatesCreditCalibrationTargets {
        times: vec![
            0.0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875, 1.0, 1.125, 1.25, 1.375, 1.5, 1.625,
            1.75, 1.875, 2.0, 2.125, 2.25, 2.375, 2.5, 2.625, 2.75, 2.875, 3.0, 3.125, 3.25, 3.375,
            3.5, 3.625, 3.75, 3.875, 4.0, 4.125, 4.25, 4.375, 4.5, 4.625, 4.75, 4.875, 5.0,
        ],
        discount_factors: vec![
            1.0,
            0.9949102475942004,
            0.9898464007679532,
            0.9848083276682723,
            0.9797958971132712,
            0.9748089785887464,
            0.9698474422447793,
            0.9649111588923552,
            0.96,
            0.953602767858459,
            0.9472481654867855,
            0.9409359088094231,
            0.9346657156438338,
            0.9284373056878826,
            0.9222504005073073,
            0.9161047235232714,
            0.91,
            0.9035943874272305,
            0.897233864824167,
            0.8909181147964392,
            0.8846468221838588,
            0.8784196740446923,
            0.8722363596400454,
            0.8660965704183564,
            0.86,
            0.8547679126538368,
            0.8495676563983686,
            0.8443990375788902,
            0.8392618637188565,
            0.834155943512716,
            0.829081086818786,
            0.8240371046521723,
            0.8190238091777308,
            0.8140410137030736,
            0.8090885326716156,
            0.8041661816556657,
            0.7992737773495575,
            0.7944111375628241,
            0.7895780812134129,
            0.7847744283209425,
            0.78,
        ],
        integrated_hazards: vec![0.001875; 40],
        recovery_rate: 0.40,
    };
    // A quarterly floating coupon resets at 0.125y and pays at 0.375y.
    let coupon = NodeCoupon {
        reset_step: 1,
        payment_step: 3,
        accrual: 0.25,
        notional: finstack_quant_core::money::Money::new(
            100.0,
            finstack_quant_core::currency::Currency::USD,
        )
        .expect("USD principal"),
        base_index_rate: 0.0410310093532468,
        parent: 1,
        index_start: 1,
        index_end: 3,
        index_accrual: 0.25,
        payer: false,
        params: finstack_quant_cashflows::builder::RateControls {
            spread_bp: rust_decimal::Decimal::ZERO,
            gearing: rust_decimal::Decimal::ONE,
            gearing_includes_spread: false,
            index_floor_bp: None,
            index_cap_bp: None,
            all_in_floor_bp: None,
            all_in_cap_bp: None,
        },
    };
    // Offline 36- and 52-digit Decimal forward state prices. Calibrate the
    // marginal shifts by discount mass and active-set floored survival.
    // Propagate alive mass on the four joint branches to year five, and
    // carry the fixing separately from step 1 to payment at step 3.
    // No principal recovery. The benchmark is per USD 1 of redemption and
    // USD 100 coupon notional. Both precisions agree past 30 places.
    // The 1e-10 allowance covers the binary64 calibration and rollback.
    // Retain the separate component control with unconditional principal
    // and only the interior fold exposed to default (step 2 to step 3).
    for (correlation, folded, redemption, interest, combined) in [
        (
            -0.99,
            1.788489282122486,
            0.7170787680019839,
            1.0049110624418023,
            1.7219898304437862,
        ),
        (
            0.0,
            1.78829609909047,
            0.7236399193362713,
            1.0045256142641583,
            1.7281655336004296,
        ),
        (
            0.99,
            1.7881031198491894,
            0.72962713358979,
            1.0041403687334314,
            1.7337675023232215,
        ),
    ] {
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps: 40,
            rate_vol: 0.012,
            hazard_vol: 0.25,
            correlation: Some(correlation),
            ..Default::default()
        });
        tree.calibrate(&targets).expect("calibrate");
        assert_eq!(tree.recovery_rate(), 0.40);
        let unit = tree
            .price_with_node_coupons(LatticeSpread::continuous(0.0), &UnitAtMaturity, &[])
            .expect("unit");
        assert!((unit - 0.78).abs() < 1e-10);
        let coupons = std::slice::from_ref(&coupon);
        let component = tree
            .price_with_node_coupons(LatticeSpread::continuous(0.0), &UnitAtMaturity, coupons)
            .expect("interior coupon fold");
        assert!((component - folded).abs() < 1e-10);
        for (face, payments, expected) in [
            (1.0, &[][..], redemption),
            (0.0, coupons, interest),
            (1.0, coupons, combined),
        ] {
            let actual = tree
                .price_with_node_coupons(
                    LatticeSpread::continuous(0.0),
                    &AliveRedemption(face),
                    payments,
                )
                .expect("alive claim");
            assert!(
                (actual - expected).abs() < 1e-10,
                "correlation {correlation} price {actual} expected {expected}"
            );
        }
    }
}

#[test]
fn rates_credit_tree_uncalibrated_returns_error() {
    let tree = RatesCreditTree::new(RatesCreditConfig::default());
    let oas_bp = 0.0;
    let val = UnitAtMaturity;
    let result = tree.price_with_node_coupons(LatticeSpread::continuous(oas_bp), &val, &[]);
    assert!(
        result.is_err(),
        "price() without calibrate() must fail loudly",
    );
}
