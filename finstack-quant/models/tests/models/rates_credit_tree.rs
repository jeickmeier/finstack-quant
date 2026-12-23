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
/// All coupon adjustments, including survival, belong to the tree.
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
            0.0, 0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4, 1.5, 1.6,
            1.7, 1.8, 1.9, 2.0, 2.1, 2.2, 2.3, 2.4, 2.5, 2.6, 2.7, 2.8, 2.9, 3.0, 3.1, 3.2, 3.3,
            3.4, 3.5, 3.6, 3.7, 3.8, 3.9, 4.0, 4.1, 4.2, 4.3, 4.4, 4.5, 4.6, 4.7, 4.8, 4.9, 5.0,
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
        survival_probabilities: vec![
            1.0,
            0.999000499833375,
            0.9980019986673331,
            0.997004495503373,
            0.9960079893439915,
            0.9950124791926823,
            0.9940179640539353,
            0.9930244429332351,
            0.9920319148370607,
            0.9910403787728836,
            0.9900498337491681,
            0.9890602787753687,
            0.9880717128619305,
            0.9870841350202876,
            0.9860975442628619,
            0.9851119396030626,
            0.9841273200552851,
            0.9831436846349096,
            0.9821610323583008,
            0.981179362242806,
            0.9801986733067553,
            0.9792189645694596,
            0.97824023505121,
            0.9772624837732771,
            0.9762857097579093,
            0.9753099120283326,
            0.9743350896087494,
            0.9733612415243368,
            0.9723883668012469,
            0.9714164644666048,
            0.9704455335485082,
            0.9694755730760259,
            0.9685065820791976,
            0.967538559589032,
            0.9665715046375066,
            0.9656054162575665,
            0.9646402934831231,
            0.9636761353490535,
            0.9627129408911995,
            0.9617507091463667,
            0.9607894391523232,
            0.9598291299477989,
            0.9588697805724845,
            0.9579113900670306,
            0.9569539574730467,
            0.9559974818331,
            0.9550419621907147,
            0.9540873975903711,
            0.9531337870775047,
            0.9521811296985049,
            0.951229424500714,
        ],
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
        survival_probabilities: vec![
            1.0,
            0.998126756714382,
            0.996257022469171,
            0.9943907906910809,
            0.9925280548191384,
            0.990668808304661,
            0.9888130446112331,
            0.9869607572146836,
            0.9851119396030626,
            0.983266585276619,
            0.9814246877477771,
            0.9795862405411138,
            0.9777512371933363,
            0.9759196712532592,
            0.9740915362817815,
            0.9722668258518643,
            0.9704455335485082,
            0.9686276529687304,
            0.9668131777215428,
            0.9650021014279289,
            0.9631944177208218,
            0.9613901202450815,
            0.9595892026574728,
            0.9577916586266432,
            0.9559974818331,
            0.9542066659691884,
            0.9524192047390696,
            0.9506350918586984,
            0.9488543210558013,
            0.9470768860698539,
            0.9453027806520595,
            0.943531998565327,
            0.9417645335842487,
            0.9400003794950789,
            0.9382395300957113,
            0.9364819791956581,
            0.9347277206160275,
            0.9329767481895025,
            0.9312290557603188,
            0.9294846371842433,
            0.9277434863285529,
        ],
        recovery_rate: 0.40,
    };
    // A quarterly floating coupon resets at 0.125y. The production coupon
    // fold discounts the increment for survival between reset and payment.
    let coupon = NodeCoupon {
        reset_step: 1,
        payment_step: 3,
        accrual: 0.25,
        notional: 100.0,
        base_index_rate: 0.0410310093532468,
        base_discount_forward: 0.0410310093532468,
        timing_scale: 1.0,
        params: Default::default(),
    };
    // Decimal enumeration of all 16 two-step joint paths. Only the upper
    // hazard node at step 2 has nonzero intensity (survival 0.9924929379118537).
    // The increment plus the 5y unit has room for calibration and rollback roundoff.
    for (correlation, expected) in [
        (-0.99, 0.7801961702610045),
        (0.0, 0.78),
        (0.99, 0.7798040356201659),
    ] {
        let mut tree = RatesCreditTree::new(RatesCreditConfig {
            steps: 40,
            rate_vol: 0.012,
            hazard_vol: 0.25,
            correlation,
            ..Default::default()
        });
        tree.calibrate(&targets).expect("calibrate");
        assert_eq!(tree.recovery_rate(), 0.40);
        let unit = tree
            .price_with_node_coupons(LatticeSpread::continuous(0.0), &UnitAtMaturity, &[])
            .expect("unit");
        assert!((unit - 0.78).abs() < 1e-10);
        let actual = tree
            .price_with_node_coupons(
                LatticeSpread::continuous(0.0),
                &UnitAtMaturity,
                std::slice::from_ref(&coupon),
            )
            .expect("coupon");
        assert!(
            (actual - expected).abs() < 1e-10,
            "correlation {correlation} price {actual}"
        );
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
