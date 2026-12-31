//! Curve shapes beyond PSA/SDA: ABS speed, explicit monthly vectors,
//! cumulative net-loss curves, rating-agency default timing and severity
//! vectors by month of default.

use finstack_quant_cashflows::builder::{
    DefaultModelSpec, PrepaymentModelSpec, RecoveryModelSpec, abs_to_smm,
};

// Offline Decimal references use twelfth roots of annual survival and
// principal fractions of the opening pool. Allow 1e-12 for binary rounding
// of unit fractions and small differences in cumulative loss.
const TOL: f64 = 1e-12;

#[test]
fn abs_speed_follows_the_fabozzi_convention() {
    let spec = PrepaymentModelSpec::abs(0.015).expect("valid model");

    assert!((spec.smm(1).unwrap() - 0.015).abs() < TOL);
    assert!(spec.smm(0).is_err());
    // Month 36: 1.5% / (1 − 1.5% × 35) = 3.158%.
    assert!((spec.smm(36).unwrap() - 0.031578947368421054).abs() < TOL);
    assert!((abs_to_smm(0.015, 36).unwrap() - 0.031578947368421054).abs() < TOL);

    let mut previous = 0.0;
    for month in 1..=66 {
        let smm = spec.smm(month).unwrap();
        assert!(
            smm >= previous,
            "SMM must rise with seasoning at month {month}"
        );
        previous = smm;
    }
    // 1 − 0.015 × 66 = 0.01 ≤ speed: the benchmark loan count is depleted.
    assert_eq!(spec.smm(67).unwrap(), 1.0);
    assert_eq!(
        serde_json::to_value(&spec).unwrap(),
        serde_json::json!({"curve": "abs", "speed": 0.015})
    );
    assert!(PrepaymentModelSpec::abs(1.2).is_err());
}

#[test]
fn abs_speed_retires_the_original_loan_count_evenly() {
    // Applying SMM_t to the surviving loan count retires exactly `speed` of the
    // original loan count every month until the pool is exhausted.
    let speed = 0.02;
    let spec = PrepaymentModelSpec::abs(speed).expect("valid model");
    // Independent schedule with 50 original loans, one
    // loan retired per month. Compare each conditional speed directly.
    for (month, expected) in [
        (1, 0.02),
        (2, 0.02040816326530612),
        (3, 0.020833333333333332),
        (4, 0.02127659574468085),
        (5, 0.021739130434782608),
        (6, 0.022222222222222223),
        (7, 0.022727272727272728),
        (8, 0.023255813953488372),
        (9, 0.023809523809523808),
        (10, 0.024390243902439025),
        (11, 0.025),
        (12, 0.02564102564102564),
        (13, 0.02631578947368421),
        (14, 0.02702702702702703),
        (15, 0.027777777777777776),
        (16, 0.02857142857142857),
        (17, 0.029411764705882353),
        (18, 0.030303030303030304),
        (19, 0.03125),
        (20, 0.03225806451612903),
        (21, 0.03333333333333333),
        (22, 0.034482758620689655),
        (23, 0.03571428571428571),
        (24, 0.037037037037037035),
        (25, 0.038461538461538464),
        (26, 0.04),
        (27, 0.041666666666666664),
        (28, 0.043478260869565216),
        (29, 0.045454545454545456),
        (30, 0.047619047619047616),
        (31, 0.05),
        (32, 0.05263157894736842),
        (33, 0.05555555555555555),
        (34, 0.058823529411764705),
        (35, 0.0625),
        (36, 0.06666666666666667),
        (37, 0.07142857142857142),
        (38, 0.07692307692307693),
        (39, 0.08333333333333333),
        (40, 0.09090909090909091),
        (41, 0.1),
        (42, 0.1111111111111111),
        (43, 0.125),
        (44, 0.14285714285714285),
        (45, 0.16666666666666666),
        (46, 0.2),
        (47, 0.25),
        (48, 0.3333333333333333),
        (49, 0.5),
    ] {
        assert!(
            (spec.smm(month).unwrap() - expected).abs() < TOL,
            "month {month}"
        );
    }
    assert_eq!(spec.smm(50).unwrap(), 1.0);
}

#[test]
fn vector_curves_hold_the_last_value() {
    let prepay = PrepaymentModelSpec::vector(vec![0.02, 0.04]).expect("valid model");
    assert!(prepay.smm(0).is_err());
    assert!((prepay.smm(1).unwrap() - 0.0016821425527395345).abs() < TOL);
    assert!((prepay.smm(2).unwrap() - 0.0033960531989175873).abs() < TOL);
    assert!((prepay.smm(120).unwrap() - 0.0033960531989175873).abs() < TOL);

    let default = DefaultModelSpec::vector(vec![0.01, 0.03]).expect("valid model");
    assert!((default.mdr(1, None).unwrap() - 0.0008371773591205595).abs() < TOL);
    assert!((default.mdr(2, None).unwrap() - 0.002535048613836719).abs() < TOL);
    assert_eq!(
        default.mdr(2, None).unwrap(),
        default.mdr(240, None).unwrap()
    );

    assert!(PrepaymentModelSpec::vector(Vec::new()).is_err());
    assert!(DefaultModelSpec::vector(vec![0.01, 1.5]).is_err());
    assert!(PrepaymentModelSpec::vector(vec![f64::NAN]).is_err());
}

#[test]
fn cumulative_loss_curve_reproduces_its_defaults_without_amortization() {
    // 2% lifetime net loss at 50% severity is a 4% lifetime default rate,
    // arriving 1% of the original balance a month for four months.
    let spec =
        DefaultModelSpec::cumulative_loss(vec![0.5, 1.0, 1.5, 2.0], 0.5).expect("valid model");
    spec.validate().unwrap();

    for (month, capacity, expected_rate, expected_cumulative) in [
        (1, 1.0, 0.01, 0.01),
        (2, 0.99, 0.010101010101010102, 0.02),
        (3, 0.98, 0.01020408163265306, 0.03),
        (4, 0.97, 0.010309278350515464, 0.04),
        (5, 0.96, 0.0, 0.04),
        (6, 0.96, 0.0, 0.04),
    ] {
        assert!(
            (spec.mdr(month, Some(capacity)).unwrap() - expected_rate).abs() < TOL,
            "month {month}"
        );
        let cumulative = spec.get_target(month).unwrap().expect("cumulative default");
        assert!(
            (cumulative - expected_cumulative).abs() < TOL,
            "month {month}"
        );
    }
    assert_eq!(spec.mdr(5, Some(0.96)).unwrap(), 0.0);
    assert_eq!(spec.get_target(0).unwrap(), Some(0.0));
    assert_eq!(
        DefaultModelSpec::constant_cdr(0.02)
            .expect("valid model")
            .get_target(12)
            .unwrap(),
        None
    );
}

#[test]
fn cumulative_loss_mdr_scales_with_the_surviving_balance() {
    let spec = DefaultModelSpec::cumulative_loss(vec![1.0, 2.0], 0.5).expect("valid model");

    // Month 2 defaults 2% of the original balance; on a pool that has paid
    // down to half its original size that is 4% of the surviving balance.
    assert!((spec.mdr(2, Some(1.0)).unwrap() - 0.02).abs() < TOL);
    assert!((spec.mdr(2, Some(0.5)).unwrap() - 0.04).abs() < TOL);
    // The eligible balance can reflect earlier defaults.
    assert!((spec.mdr(2, Some(0.98)).unwrap() - 0.02040816326530612).abs() < TOL);
    assert!(spec.mdr(2, Some(0.0)).is_err());
    assert!(spec.mdr(2, Some(0.01)).is_err());
    assert_eq!(spec.mdr(3, Some(0.0)).unwrap(), 0.0);
    assert!(spec.mdr(2, Some(-0.1)).is_err());
    assert!(spec.mdr(2, Some(f64::NAN)).is_err());
    // Conditional rates reject exposure context.
    let constant = DefaultModelSpec::constant_cdr(0.02).expect("valid model");
    assert!((constant.mdr(7, None).unwrap() - 0.0016821425527395345).abs() < TOL);
    assert!(constant.mdr(7, Some(0.3)).is_err());
    assert!(spec.mdr(2, None).is_err());
}

#[test]
fn timing_curve_sums_to_the_cumulative_default_rate() {
    let spec =
        DefaultModelSpec::timing(0.06, vec![15.0, 30.0, 30.0, 15.0, 10.0]).expect("valid model");
    spec.validate().unwrap();
    assert_eq!(spec.get_target(0).unwrap(), Some(0.0));
    assert!((spec.get_target(120).unwrap().unwrap() - 0.06).abs() < TOL);
    // Annual default amounts in percent of original par are 0.9, 1.8,
    // 1.8, 0.9 and 0.6. Each year is split into twelve equal installments.
    for (month, capacity, expected_rate, expected_cumulative) in [
        (1, 1.0, 0.00075, 0.00075),
        (2, 0.99925, 0.0007505629221916438, 0.0015),
        (3, 0.9985, 0.0007511266900350526, 0.00225),
        (4, 0.99775, 0.0007516913054372337, 0.003),
        (5, 0.997, 0.0007522567703109327, 0.00375),
        (6, 0.99625, 0.000752823086574655, 0.0045),
        (7, 0.9955, 0.0007533902561526871, 0.00525),
        (8, 0.99475, 0.0007539582809751194, 0.006),
        (9, 0.994, 0.0007545271629778672, 0.00675),
        (10, 0.99325, 0.0007550969041026932, 0.0075),
        (11, 0.9925, 0.0007556675062972292, 0.00825),
        (12, 0.99175, 0.0007562389715149988, 0.009),
        (13, 0.991, 0.0015136226034308778, 0.0105),
        (14, 0.9895, 0.0015159171298635675, 0.012),
        (15, 0.988, 0.0015182186234817814, 0.0135),
        (16, 0.9865, 0.0015205271160669033, 0.015),
        (17, 0.985, 0.0015228426395939086, 0.0165),
        (18, 0.9835, 0.001525165226232842, 0.018),
        (19, 0.982, 0.0015274949083503055, 0.0195),
        (20, 0.9805, 0.0015298317185109638, 0.021),
        (21, 0.979, 0.0015321756894790602, 0.0225),
        (22, 0.9775, 0.001534526854219949, 0.024),
        (23, 0.976, 0.0015368852459016393, 0.0255),
        (24, 0.9745, 0.0015392508978963571, 0.027),
        (25, 0.973, 0.001541623843782117, 0.0285),
        (26, 0.9715, 0.001544004117344313, 0.03),
        (27, 0.97, 0.0015463917525773195, 0.0315),
        (28, 0.9685, 0.0015487867836861124, 0.033),
        (29, 0.967, 0.0015511892450879006, 0.0345),
        (30, 0.9655, 0.0015535991714137752, 0.036),
        (31, 0.964, 0.0015560165975103733, 0.0375),
        (32, 0.9625, 0.0015584415584415584, 0.039),
        (33, 0.961, 0.0015608740894901144, 0.0405),
        (34, 0.9595, 0.001563314226159458, 0.042),
        (35, 0.958, 0.0015657620041753654, 0.0435),
        (36, 0.9565, 0.0015682174594877157, 0.045),
        (37, 0.955, 0.0007853403141361257, 0.04575),
        (38, 0.95425, 0.0007859575582918522, 0.0465),
        (39, 0.9535, 0.0007865757734661773, 0.04725),
        (40, 0.95275, 0.0007871949619522435, 0.048),
        (41, 0.952, 0.0007878151260504202, 0.04875),
        (42, 0.95125, 0.0007884362680683311, 0.0495),
        (43, 0.9505, 0.0007890583903208837, 0.05025),
        (44, 0.94975, 0.0007896814951302974, 0.051),
        (45, 0.949, 0.0007903055848261328, 0.05175),
        (46, 0.94825, 0.0007909306617453203, 0.0525),
        (47, 0.9475, 0.0007915567282321899, 0.05325),
        (48, 0.94675, 0.0007921837866385001, 0.054),
        (49, 0.946, 0.0005285412262156448, 0.0545),
        (50, 0.9455, 0.0005288207297726071, 0.055),
        (51, 0.945, 0.0005291005291005291, 0.0555),
        (52, 0.9445, 0.0005293806246691371, 0.056),
        (53, 0.944, 0.0005296610169491525, 0.0565),
        (54, 0.9435, 0.0005299417064122947, 0.057),
        (55, 0.943, 0.0005302226935312832, 0.0575),
        (56, 0.9425, 0.0005305039787798408, 0.058),
        (57, 0.942, 0.0005307855626326964, 0.0585),
        (58, 0.9415, 0.0005310674455655868, 0.059),
        (59, 0.941, 0.0005313496280552603, 0.0595),
        (60, 0.9405, 0.000531632110579479, 0.06),
        (61, 0.94, 0.0, 0.06),
        (62, 0.94, 0.0, 0.06),
        (63, 0.94, 0.0, 0.06),
        (64, 0.94, 0.0, 0.06),
        (65, 0.94, 0.0, 0.06),
        (66, 0.94, 0.0, 0.06),
        (67, 0.94, 0.0, 0.06),
        (68, 0.94, 0.0, 0.06),
        (69, 0.94, 0.0, 0.06),
        (70, 0.94, 0.0, 0.06),
        (71, 0.94, 0.0, 0.06),
        (72, 0.94, 0.0, 0.06),
    ] {
        assert!(
            (spec.mdr(month, Some(capacity)).unwrap() - expected_rate).abs() < TOL,
            "month {month}"
        );
        let cumulative = spec.get_target(month).unwrap().expect("cumulative default");
        assert!(
            (cumulative - expected_cumulative).abs() < TOL,
            "month {month}"
        );
    }
    assert!(DefaultModelSpec::timing(0.06, vec![0.0, 0.0]).is_err());
    assert!(DefaultModelSpec::timing(1.5, vec![100.0]).is_err());
    assert!(DefaultModelSpec::timing(0.05, vec![120.0, -20.0]).is_err());
}

#[test]
fn timing_weights_normalize_before_any_month_is_evaluated() {
    for weights in [vec![1.0, 3.0], vec![25.0, 75.0]] {
        let model = DefaultModelSpec::timing(0.24, weights).expect("valid model");
        assert_eq!(model.get_target(12).unwrap(), Some(0.06));
        assert_eq!(model.get_target(24).unwrap(), Some(0.24));
        assert_eq!(model.mdr(1, Some(1.0)).unwrap(), 0.005);
        assert_eq!(model.mdr(13, Some(1.0)).unwrap(), 0.015);
    }
    let huge = DefaultModelSpec::timing(0.24, vec![f64::MAX, f64::MAX]).expect("valid model");
    assert_eq!(huge.get_target(12).unwrap(), Some(0.12));
    let smallest = f64::from_bits(1);
    let tiny = DefaultModelSpec::timing(smallest, vec![1.0]).expect("valid model");
    assert!(tiny.get_target(1).is_err());
    assert_eq!(tiny.mdr(1, Some(smallest)).unwrap(), 0.08333333333333333);
    assert!(DefaultModelSpec::vector(vec![0.1, -0.1]).is_err());
}

#[test]
fn cumulative_loss_curves_must_be_non_decreasing_with_a_positive_severity() {
    assert!(DefaultModelSpec::cumulative_loss(vec![1.0, 0.5], 0.5).is_err());
    assert!(DefaultModelSpec::cumulative_loss(vec![1.0], 0.0).is_err());
    assert!(DefaultModelSpec::cumulative_loss(vec![1.0], 1.5).is_err());
    assert!(DefaultModelSpec::cumulative_loss(Vec::new(), 0.5).is_err());
}

#[test]
fn severity_vector_sets_recovery_by_month_of_default() {
    let spec = RecoveryModelSpec::vector(vec![0.7, 0.6], 12).expect("valid model");
    spec.validate().unwrap();

    assert!(spec.get_rate(0).is_err());
    assert!((spec.get_rate(1).unwrap() - 0.3).abs() < TOL);
    assert!((spec.get_rate(2).unwrap() - 0.4).abs() < TOL);
    assert!((spec.get_rate(60).unwrap() - 0.4).abs() < TOL);
    assert_eq!(
        RecoveryModelSpec::constant(0.40, 12)
            .expect("valid model")
            .get_rate(7)
            .unwrap(),
        0.40
    );

    assert!(RecoveryModelSpec::vector(vec![1.2], 1).is_err());
    assert!(RecoveryModelSpec::vector(Vec::new(), 1).is_err());
}

#[test]
fn curve_shapes_round_trip_through_serde() {
    for spec in [
        PrepaymentModelSpec::abs(0.015).expect("valid model"),
        PrepaymentModelSpec::vector(vec![0.01, 0.02]).expect("valid model"),
    ] {
        let json = serde_json::to_string(&spec).unwrap();
        assert_eq!(
            serde_json::from_str::<PrepaymentModelSpec>(&json).unwrap(),
            spec
        );
    }
    for spec in [
        DefaultModelSpec::vector(vec![0.01]).expect("valid model"),
        DefaultModelSpec::cumulative_loss(vec![0.5, 1.0], 0.5).expect("valid model"),
        DefaultModelSpec::timing(0.05, vec![60.0, 40.0]).expect("valid model"),
    ] {
        let json = serde_json::to_string(&spec).unwrap();
        assert_eq!(
            serde_json::from_str::<DefaultModelSpec>(&json).unwrap(),
            spec
        );
    }
    let recovery = RecoveryModelSpec::vector(vec![0.6], 6).expect("valid model");
    let json = serde_json::to_string(&recovery).unwrap();
    assert!(json.contains("severity_by_month"));
    assert_eq!(
        serde_json::from_str::<RecoveryModelSpec>(&json).unwrap(),
        recovery
    );
    assert!(
        !serde_json::to_string(&RecoveryModelSpec::constant(0.4, 6).expect("valid model"))
            .unwrap()
            .contains("severity_by_month")
    );
}

// Independent binary64 references in CASHFLOWS-011, computed offline from
// exact supplied percentages, relative annual weights and capacities.
#[test]
fn default_targets_preserve_direct_demand_and_strict_capacity() {
    let loss = DefaultModelSpec::cumulative_loss(vec![100.00000000000001, 100.00000000000003], 1.0)
        .unwrap();
    assert_eq!(loss.get_target(1).unwrap(), Some(1.0000000000000002));
    assert_eq!(loss.get_target(2).unwrap(), Some(1.0000000000000002));
    assert_eq!(loss.mdr(2, Some(1.0)).unwrap(), 1.4210854715202004e-16);
    assert!(loss.mdr(2, None).is_err());
    assert!(loss.mdr(2, Some(0.0)).is_err());
    assert_eq!(loss.mdr(u32::MAX, Some(0.0)).unwrap(), 0.0);

    let eta = f64::from_bits(1);
    let tiny = DefaultModelSpec::cumulative_loss(vec![eta], eta).unwrap();
    assert_eq!(tiny.get_target(1).unwrap(), Some(0.01));
    let large = DefaultModelSpec::cumulative_loss(vec![100.0], eta).unwrap();
    assert!(large.get_target(1).is_err());
    assert_eq!(large.mdr(2, Some(0.0)).unwrap(), 0.0);

    let equal = DefaultModelSpec::timing(1.0, vec![f64::MAX, f64::MAX]).unwrap();
    assert_eq!(equal.get_target(12).unwrap(), Some(0.5));
    assert_eq!(equal.get_target(u32::MAX).unwrap(), Some(1.0));
    let thin = DefaultModelSpec::timing(1.0, vec![eta, 1.0]).unwrap();
    assert!(thin.get_target(1).is_err());
    assert_eq!(thin.mdr(1, Some(eta)).unwrap(), 0.08333333333333333);
    let boundary = DefaultModelSpec::timing(1.0, vec![1.0]).unwrap();
    assert!(boundary.mdr(1, Some(0.08333333333333333)).is_err());

    let par_build = DefaultModelSpec::cumulative_loss(vec![150.0], 1.0).unwrap();
    assert_eq!(par_build.get_target(1).unwrap(), Some(1.5));
    assert_eq!(par_build.mdr(1, Some(1.5)).unwrap(), 1.0);
    assert!(par_build.mdr(1, Some(1.0)).is_err());
}

#[test]
fn sda_age_preserves_near_peak_survival_and_rejects_over_peak_speed() {
    let curve = DefaultModelSpec::sda_age(166.66666666666666).unwrap();
    assert!((curve.mdr(30, None).unwrap() - 0.9557183954479313).abs() < 1e-15);
    assert!(DefaultModelSpec::sda_age(166.66666666666669).is_err());
    assert!(curve.mdr(1, Some(1.0)).is_err());
    assert_eq!(curve.get_target(0).unwrap(), None);
}

#[test]
fn recovery_preserves_primary_and_rejects_competing_wire_authorities() {
    let variable = RecoveryModelSpec::vector(vec![1e-17, 0.75], u32::MAX).unwrap();
    assert_eq!(variable.get_lag_months(), u32::MAX);
    assert_eq!(variable.get_rate(1).unwrap(), 1.0);
    assert_eq!(variable.get_severity(1).unwrap(), 1e-17);
    assert_eq!(variable.get_rate(u32::MAX).unwrap(), 0.25);
    assert!(variable.get_severity(0).is_err());
    let flat = RecoveryModelSpec::constant(1e-17, 0).unwrap();
    assert_eq!(flat.get_rate(1).unwrap(), 1e-17);
    assert_eq!(flat.get_severity(1).unwrap(), 1.0);

    for wire in [
        serde_json::json!({"curve":"vector","severity_by_month":[0.1,1.1],"lag_months":1}),
        serde_json::json!({"curve":"vector","severity_by_month":[0.1],"rate":0.9,"lag_months":1}),
        serde_json::json!({"curve":"constant","rate":0.9}),
    ] {
        assert!(serde_json::from_value::<RecoveryModelSpec>(wire).is_err());
    }
    assert!(
        serde_json::from_value::<DefaultModelSpec>(
            serde_json::json!({"curve":"vector","annual_cdr":[0.2,-0.1]})
        )
        .is_err()
    );
}
