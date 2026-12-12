//! Quadratic-Exponential (QE) scheme for Heston variance process.
//!
//! The QE scheme (Andersen, 2008) ensures positive variance while maintaining
//! accuracy for the CIR-type variance process in Heston.
//!
//! Reference: Andersen (2008) - "Simple and efficient simulation of the Heston stochastic volatility model".
//!

use super::super::process::heston::HestonProcess;
use super::super::traits::{Discretization, StepInterval};
#[cfg(test)]
use super::qe_common::qe_regime;
#[cfg(test)]
use super::qe_common::qe_step_variance;
use super::qe_common::{QeStepConstants, qe_regime_from_constants};

/// QE discretization for Heston model.
///
/// This scheme handles both the variance (CIR process) and the spot price,
/// ensuring variance stays positive while maintaining good accuracy.
///
/// # Algorithm
///
/// For variance:
/// - Compute ψ = s²/m² (scaled variance)
/// - If ψ <= ψ_c: use power/gamma approximation
/// - If ψ > ψ_c: use exponential/uniform mixture
///
/// For spot:
/// - Use a martingale-corrected log update with integrated variance approximation
///
/// # Integrated Variance
///
/// The spot evolution estimates ∫_t^{t+Δt} v_s ds with Andersen's (2008,
/// §3.2.4) trapezoidal rule (v_t + v_{t+Δt}) / 2 × Δt.
#[derive(Debug, Clone)]
pub struct QeHeston {
    /// Critical value for ψ (default 1.5)
    psi_c: f64,
    /// Process identity for which `prepared_steps` were computed.
    prepared_process_id: Option<u64>,
    /// Interval constants shared by paths on the prepared grid.
    prepared_steps: Vec<QeHestonStepConstants>,
}

/// Per-step precomputed QE-Heston constants for one grid interval.
#[derive(Debug, Clone, Copy)]
struct QeHestonStepConstants {
    t: f64,
    dt: f64,
    qe: QeStepConstants,
    log_drift_increment: f64,
    c0: f64,
    c1: f64,
    c2: f64,
    a_times_sigma: f64,
    one_minus_rho_sq: f64,
}

impl QeHeston {
    pub(in crate::monte_carlo) const STEP_BYTES: usize = size_of::<QeHestonStepConstants>();

    /// Create a new QE Heston discretization with default settings.
    pub fn new() -> Self {
        Self {
            psi_c: 1.5,
            prepared_process_id: None,
            prepared_steps: Vec::new(),
        }
    }

    /// Create with custom ψ_c threshold.
    ///
    /// Andersen (2008, §3.2.4) requires ψ_c ∈ \[1, 2\]: Case A's
    /// `sqrt(2/ψ·(2/ψ − 1))` is real only for ψ ≤ 2, and ψ < 1 would route
    /// draws Case B cannot represent into the exponential branch.
    ///
    /// # Errors
    ///
    /// Returns [`finstack_quant_core::Error::Validation`] when `psi_c` is not in
    /// \[1, 2\] (a ψ_c above 2 lets ψ ∈ (2, ψ_c\] reach Case A and produce
    /// NaN variance draws).
    ///
    /// # Arguments
    ///
    /// * `psi_c` - Positive Andersen-QE branch threshold for the variance update.
    pub fn with_psi_c(psi_c: f64) -> finstack_quant_core::Result<Self> {
        super::qe_common::validate_psi_c(psi_c)?;
        Ok(Self {
            psi_c,
            prepared_process_id: None,
            prepared_steps: Vec::new(),
        })
    }
    /// One QE step of the Heston variance process.
    ///
    /// Thin wrapper around [`qe_step_variance`] that plugs in the instance's
    /// ψ threshold. See `qe_common` for the algorithm, references,
    /// and the numerical safeguards that are shared with `QeCir`.
    /// (Production stepping goes through [`qe_regime`] directly so the spot
    /// leg can reuse the regime for the K0* correction; this wrapper remains
    /// for tests.)
    #[cfg(test)]
    #[inline]
    fn step_variance(
        &self,
        v_t: f64,
        kappa: f64,
        theta: f64,
        vol_of_vol: f64,
        dt: f64,
        z_v: f64,
    ) -> f64 {
        qe_step_variance(v_t, kappa, theta, vol_of_vol, dt, z_v, self.psi_c).expect("QE sample")
    }

    /// Trapezoidal integrated variance `(v_t + v_{t+Δt}) / 2 × Δt` for tests.
    ///
    /// Reference: Andersen, L. (2008). "Simple and efficient simulation of the
    /// Heston stochastic volatility model." *J. Comp. Finance*, 11(3).
    #[cfg(test)]
    fn integrated_variance(v_t: f64, v_next: f64, dt: f64) -> f64 {
        let (c0, c1, c2) = Self::int_var_coeffs(dt);
        c0 + c1 * v_t + c2 * v_next
    }

    /// Affine coefficients `(c0, c1, c2)` of the trapezoidal integrated-variance
    /// approximation `∫_t^{t+Δt} v_s ds ≈ c0 + c1·v_t + c2·v_{t+Δt}`, which is
    /// `(0, Δt/2, Δt/2)` (Andersen's γ1 = γ2 = ½). The affine form is what makes
    /// the closed-form `K0*` martingale correction possible.
    #[inline]
    fn int_var_coeffs(dt: f64) -> (f64, f64, f64) {
        (0.0, 0.5 * dt, 0.5 * dt)
    }
}

impl QeHeston {
    #[inline]
    fn interval(
        &self,
        process: &HestonProcess,
        t: f64,
        end: f64,
        dt: f64,
    ) -> QeHestonStepConstants {
        let model = process.params().model;
        let qe = QeStepConstants::new(model.kappa, model.theta, model.vol_of_vol, dt);
        let (c0, c1, c2) = Self::int_var_coeffs(dt);
        let rho = model.rho;
        let a_times_sigma =
            rho * (1.0 + model.kappa * c2) - 0.5 * rho * rho * c2 * model.vol_of_vol;
        QeHestonStepConstants {
            t,
            dt,
            qe,
            log_drift_increment: process.log_drift_increment(t, end),
            c0,
            c1,
            c2,
            a_times_sigma,
            one_minus_rho_sq: (1.0 - rho) * (1.0 + rho),
        }
    }

    #[inline]
    fn advance(
        &self,
        process: &HestonProcess,
        c: QeHestonStepConstants,
        x: &mut [f64],
        z: &[f64],
    ) -> finstack_quant_core::Result<()> {
        use finstack_quant_core::Error;
        if x.len() != 2 || z.len() != 2 {
            return Err(finstack_quant_core::InputError::DimensionMismatch.into());
        }
        let m = process.params().model;
        let v = x[1];
        if !v.is_finite()
            || v < 0.0
            || !x[0].is_finite()
            || x[0] <= 0.0
            || !z[0].is_finite()
            || !z[1].is_finite()
        {
            return Err(Error::Validation(
                "invalid Heston state or innovations".into(),
            ));
        }
        let rho = m.rho;
        if !(rho > -1.0 && rho < 1.0) {
            return Err(Error::Validation("invalid Heston correlation".into()));
        }
        let (v_next, leverage, residual_variance) = if m.vol_of_vol == 0.0 {
            let v_next = v * c.qe.exp_kappa_dt + c.qe.immigration;
            let avg = crate::volatility::heston::HestonParams { v0: v, ..m }
                .deterministic_avg_variance(c.dt);
            (v_next, 0.0, avg * c.dt)
        } else {
            let regime = qe_regime_from_constants(v, m.vol_of_vol, c.dt, self.psi_c, c.qe);
            let (v_next, leverage) =
                regime.sample_and_leverage(z[1], c.a_times_sigma, m.vol_of_vol)?;
            let integrated = c.c0 + c.c1 * v + c.c2 * v_next;
            (v_next, leverage, c.one_minus_rho_sq * integrated)
        };
        let log_growth = c.log_drift_increment + leverage - 0.5 * residual_variance
            + residual_variance.sqrt() * z[0];
        let spot = x[0] * log_growth.exp();
        let spot = if spot.is_finite() && spot > 0.0 {
            spot
        } else {
            (x[0].ln() + log_growth).exp()
        };
        if !spot.is_finite() || spot <= 0.0 || !v_next.is_finite() {
            return Err(Error::Internal(
                "Heston QE-M state is not representable".into(),
            ));
        }
        x[0] = spot;
        x[1] = v_next;
        Ok(())
    }
}

impl Default for QeHeston {
    fn default() -> Self {
        Self::new()
    }
}

impl Discretization<HestonProcess> for QeHeston {
    fn step(
        &self,
        process: &HestonProcess,
        t: f64,
        dt: f64,
        x: &mut [f64],
        z: &[f64],
        _work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        self.advance(process, self.interval(process, t, t + dt, dt), x, z)
    }

    #[inline]
    fn step_at(
        &self,
        interval: StepInterval,
        process: &HestonProcess,
        x: &mut [f64],
        z: &[f64],
        work: &mut [f64],
    ) -> finstack_quant_core::Result<()> {
        if self.prepared_process_id == Some(process.instance_id())
            && let Some(c) = self.prepared_steps.get(interval.index)
            && c.t.to_bits() == interval.t.to_bits()
            && c.dt.to_bits() == interval.dt.to_bits()
        {
            return self.advance(process, *c, x, z);
        }
        self.step(process, interval.t, interval.dt, x, z, work)
    }

    fn prepare(
        &mut self,
        process: &HestonProcess,
        grid: &finstack_quant_core::math::time_grid::TimeGrid,
    ) {
        if grid.num_steps() == 0 {
            self.prepared_steps.clear();
            self.prepared_process_id = None;
            return;
        }
        self.prepared_steps = (0..grid.num_steps())
            .map(|i| {
                let t = grid.time(i);
                let dt = grid.dt(i);
                self.interval(process, t, t + dt, dt)
            })
            .collect();
        self.prepared_process_id = Some(process.instance_id());
    }

    fn work_size(&self, _process: &HestonProcess) -> usize {
        0
    }

    fn applies_correlation_internally(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::process::heston::HestonProcess;
    use super::*;
    use crate::monte_carlo::process::heston::HestonProcessParams;

    #[test]
    fn test_qe_heston_variance_positive() {
        let qe = QeHeston::new();
        let params =
            HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.3, -0.7, 0.04).expect("valid");

        for z in [-3.0, -1.0, 0.0, 1.0, 3.0] {
            let v_next = qe.step_variance(
                0.04,
                params.model.kappa,
                params.model.theta,
                params.model.vol_of_vol,
                0.01,
                z,
            );
            assert!(v_next >= 0.0, "Variance became negative with z={}", z);
        }
    }

    #[test]
    fn test_qe_heston_mean_reversion() {
        let qe = QeHeston::new();
        let params =
            HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.1, -0.5, 0.04).expect("valid");

        // Starting above theta
        let v_high = qe.step_variance(
            0.08,
            params.model.kappa,
            params.model.theta,
            params.model.vol_of_vol,
            0.1,
            0.0,
        );
        assert!(v_high < 0.08, "Should mean-revert toward theta");

        // Starting below theta
        let v_low = qe.step_variance(
            0.02,
            params.model.kappa,
            params.model.theta,
            params.model.vol_of_vol,
            0.1,
            0.0,
        );
        assert!(v_low > 0.02, "Should mean-revert toward theta");
    }

    #[test]
    fn test_qe_heston_step() {
        let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
            0.05, 0.02, 2.0, 0.04, 0.3, -0.7, 0.04,
        )
        .map(HestonProcess::new)
        .expect("valid");
        let qe = QeHeston::new();

        let mut x = vec![100.0, 0.04];
        let z = vec![0.0, 0.0]; // No shocks
        let mut work = vec![];

        qe.step(&heston, 0.0, 0.01, &mut x, &z, &mut work)
            .expect("valid simulation step");

        assert!(x[0] > 0.0);
        assert!(x[1] >= 0.0);

        // With zero shocks and v=theta, variance should stay near theta
        assert!((x[1] - 0.04).abs() < 0.01);
    }

    #[test]
    fn test_qe_heston_correlated_shocks() {
        let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
            0.05, 0.02, 2.0, 0.04, 0.3, -0.7, 0.04,
        )
        .map(HestonProcess::new)
        .expect("valid");
        let qe = QeHeston::new();

        // Negative variance shock should (with neg correlation) give positive spot shock
        let mut x1 = vec![100.0, 0.04];
        let z_neg_var = vec![0.0, -1.0]; // Negative variance shock
        let mut work = vec![];

        qe.step(&heston, 0.0, 0.01, &mut x1, &z_neg_var, &mut work)
            .expect("valid simulation step");

        // With ρ=-0.7, a negative variance shock contributes positively to spot.
        assert!(x1[0] > 0.0);
        assert!(x1[1] >= 0.0);
    }

    #[test]
    fn test_integrated_variance_bounds() {
        let v_t = 0.04;
        let v_next = 0.05;
        let dt = 0.1;

        let int_var = QeHeston::integrated_variance(v_t, v_next, dt);

        // Integrated variance should be between v_t * dt and v_next * dt
        let lower = v_t.min(v_next) * dt;
        let upper = v_t.max(v_next) * dt;
        assert!(
            int_var >= lower && int_var <= upper,
            "Integrated variance {} out of bounds [{}, {}]",
            int_var,
            lower,
            upper
        );

        let midpoint = (v_t + v_next) / 2.0 * dt;
        assert!(
            (int_var - midpoint).abs() < 1e-12,
            "Integrated variance should equal midpoint: got {} vs {}",
            int_var,
            midpoint
        );
    }

    #[test]
    fn test_integrated_variance_symmetric() {
        let v = 0.04;
        let dt = 0.1;

        let int_var = QeHeston::integrated_variance(v, v, dt);
        let expected = v * dt;

        assert!(
            (int_var - expected).abs() < 1e-12,
            "When v_t == v_next, integrated variance should equal v*dt: {} vs {}",
            int_var,
            expected
        );
    }

    #[test]
    fn test_integrated_variance_various_dt() {
        let v_t = 0.04;
        let v_next = 0.05;

        for dt in [0.001, 0.01, 0.1, 0.25, 1.0] {
            let int_var = QeHeston::integrated_variance(v_t, v_next, dt);
            let midpoint = (v_t + v_next) / 2.0 * dt;

            assert!(
                (int_var - midpoint).abs() < 1e-12,
                "Integrated variance should equal midpoint for dt={}: got {} vs {}",
                dt,
                int_var,
                midpoint
            );
        }
    }

    #[test]
    fn test_with_psi_c() {
        let qe = QeHeston::with_psi_c(2.0).expect("psi_c = 2.0 is the Andersen upper bound");
        let params =
            HestonProcessParams::new(0.05, 0.02, 2.0, 0.04, 0.3, -0.7, 0.04).expect("valid");

        for z in [-2.0, 0.0, 2.0] {
            let v = qe.step_variance(
                0.04,
                params.model.kappa,
                params.model.theta,
                params.model.vol_of_vol,
                0.1,
                z,
            );
            assert!(v >= 0.0);
        }
    }

    #[test]
    fn test_with_psi_c_rejects_out_of_band_threshold() {
        // ψ_c > 2 would let ψ ∈ (2, ψ_c] reach Case A's sqrt of a negative
        // argument and silently propagate NaN through the path.
        assert!(QeHeston::with_psi_c(3.0).is_err());
        assert!(QeHeston::with_psi_c(0.5).is_err());
        assert!(QeHeston::with_psi_c(f64::NAN).is_err());
        assert!(QeHeston::with_psi_c(1.0).is_ok());
        assert!(QeHeston::with_psi_c(1.5).is_ok());
    }

    #[test]
    fn test_qe_heston_spot_update_uses_k0_star_correction() {
        let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
            0.03, 0.01, 1.7, 0.04, 0.6, -0.4, 0.05,
        )
        .map(HestonProcess::new)
        .expect("valid");
        let qe = QeHeston::new();
        let dt = 0.1;
        let mut x = vec![100.0, 0.05];
        let z = vec![0.3, -0.2];
        let mut work = vec![];

        // Reconstruct the expected Andersen §4.2 K0* update independently.
        let params = heston.params();
        let s_t = x[0];
        let v_t = x[1];
        let regime = qe_regime(
            v_t,
            params.model.kappa,
            params.model.theta,
            params.model.vol_of_vol,
            dt,
            1.5,
        );
        let v_next = regime.sample(z[1]).expect("QE sample");
        let (c0, c1, c2) = (0.0, 0.5 * dt, 0.5 * dt); // trapezoidal γ1=γ2=½
        let int_var = c0 + c1 * v_t + c2 * v_next;
        let rho = params.model.rho;
        let one_minus_rho2 = 1.0 - rho * rho;
        let a_pre = -0.5 * c2 + rho / params.model.vol_of_vol * (params.model.kappa * c2 + 1.0);
        let a_coeff = a_pre + 0.5 * one_minus_rho2 * c2;
        let mgf = regime.exp_moment(a_coeff).expect("finite MGF");
        let k0_star = -mgf.ln() - 0.5 * one_minus_rho2 * (c0 + c1 * v_t);
        let expected_log_return = (params.r - params.q) * dt
            + k0_star
            + a_pre * v_next
            + one_minus_rho2.sqrt() * int_var.sqrt() * z[0];
        let expected_spot = s_t * expected_log_return.exp();

        qe.step(&heston, 0.0, dt, &mut x, &z, &mut work)
            .expect("valid simulation step");

        assert!(
            (x[0] - expected_spot).abs() < 1e-12,
            "expected spot {} but got {}",
            expected_spot,
            x[0]
        );
    }

    /// One-step exact martingale property of the K0* correction: for a fixed
    /// `v_t`, `E[S_{t+Δt}/S_t] = e^{(r−q)Δt}` holds exactly (up to MC noise)
    /// even at a coarse Δt with high σ_v and strong ρ — the regime where the
    /// plain Itô-compensated QE drift is visibly biased.
    #[test]
    fn k0_star_one_step_martingale() {
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;

        let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
            0.05, 0.0, 0.5, 0.04, 1.0, -0.9, 0.04,
        )
        .map(HestonProcess::new)
        .expect("valid");
        let qe = QeHeston::new();
        let dt = 0.25; // coarse quarterly step
        let params = heston.params();

        let mut rng = PhiloxRng::new(0xA11D_0001);
        let n = 400_000usize;
        let mut zs = vec![0.0; 2 * n];
        rng.fill_std_normals(&mut zs).expect("normal draws");

        let mut sum = 0.0;
        let mut sum_sq = 0.0;
        let mut work = vec![];
        for i in 0..n {
            let mut x = vec![1.0, 0.04];
            let z = [zs[2 * i], zs[2 * i + 1]];
            qe.step(&heston, 0.0, dt, &mut x, &z, &mut work)
                .expect("valid simulation step");
            sum += x[0];
            sum_sq += x[0] * x[0];
        }
        let npf = n as f64;
        let mean = sum / npf;
        let var = (sum_sq / npf - mean * mean).max(0.0);
        let se = (var / npf).sqrt();
        let target = ((params.r - params.q) * dt).exp();
        assert!(
            (mean - target).abs() < 4.0 * se,
            "one-step E[S]={mean} must equal {target} within 4·SE={:.2e}",
            4.0 * se
        );
    }

    /// Multi-step martingale test (Andersen §4.2): `E[S_T] = S_0·e^{(r−q)T}`
    /// within MC error at high σ_v and strong negative ρ, where plain QE
    /// (analytic drift, no K0*) drifts measurably.
    #[test]
    fn k0_star_multi_step_martingale_at_high_vol_of_vol() {
        use crate::monte_carlo::rng::philox::PhiloxRng;
        use crate::monte_carlo::traits::RandomStream;

        let r = 0.05;
        let heston = crate::monte_carlo::process::heston::HestonProcessParams::new(
            r, 0.0, 0.5, 0.04, 1.0, -0.9, 0.04,
        )
        .map(HestonProcess::new)
        .expect("valid");
        let qe = QeHeston::new();
        let t_end = 1.0;
        let n_steps = 12usize; // coarse monthly grid
        let dt = t_end / n_steps as f64;

        let mut rng = PhiloxRng::new(0xA11D_0002);
        let n_paths = 200_000usize;
        let mut zs = vec![0.0; 2 * n_steps];

        let mut sum = 0.0;
        let mut sum_sq = 0.0;
        let mut work = vec![];
        for _ in 0..n_paths {
            rng.fill_std_normals(&mut zs).expect("normal draws");
            let mut x = vec![1.0, 0.04];
            for k in 0..n_steps {
                let z = [zs[2 * k], zs[2 * k + 1]];
                qe.step(&heston, k as f64 * dt, dt, &mut x, &z, &mut work)
                    .expect("valid simulation step");
            }
            sum += x[0];
            sum_sq += x[0] * x[0];
        }
        let npf = n_paths as f64;
        let mean = sum / npf;
        let var = (sum_sq / npf - mean * mean).max(0.0);
        let se = (var / npf).sqrt();
        let target = (r * t_end).exp();
        assert!(
            (mean - target).abs() < 4.0 * se,
            "E[S_T]={mean} must equal S_0·e^{{rT}}={target} within 4·SE={:.2e}",
            4.0 * se
        );
    }

    #[test]
    fn test_qe_heston_rejects_invalid_correlation() {
        let heston = HestonProcess::new(HestonProcessParams {
            r: 0.03,
            q: 0.01,
            model: crate::volatility::heston::HestonParams {
                kappa: 1.5,
                theta: 0.04,
                vol_of_vol: 1.0e-16,
                rho: 1.0 + 1.0e-12,
                v0: 0.04,
            },
        });
        let qe = QeHeston::new();
        let mut x = vec![100.0, 0.04];
        let z = vec![0.2, -0.1];
        let mut work = vec![];

        assert!(qe.step(&heston, 0.0, 0.25, &mut x, &z, &mut work).is_err());
    }

    #[test]
    fn centered_leverage_survives_underflow_and_vanishing_variance_noise() {
        for (sigma, kappa, theta, v, dt, z, target) in [
            (1e-100, 1.0, 0.04, 0.04, 1.0, [0.0, 1.0], 85.40102373),
            (0.0, 2.0_f64.ln(), 0.08, 0.0, 1.0, [1.0, 0.0], 118.31254484),
        ] {
            let rate = if sigma == 0.0 { 0.03 } else { 0.0 };
            let process = HestonProcess::new(
                HestonProcessParams::new(rate, 0.0, kappa, theta, sigma, -0.7, v).unwrap(),
            );
            let mut state = [100.0, v];
            QeHeston::new()
                .step(&process, 0.0, dt, &mut state, &z, &mut [])
                .unwrap();
            assert!((state[0] - target).abs() < 2e-8, "{state:?}");
        }
    }

    #[test]
    fn divergent_stock_moment_is_a_pricing_error() {
        let p = HestonProcess::new(
            HestonProcessParams::new(0.0, 0.0, 1.0, 1.0, 1.0, 0.9, 1.0).unwrap(),
        );
        assert!(
            QeHeston::new()
                .step(&p, 0.0, 12.0, &mut [100.0, 1.0], &[0.0; 2], &mut [])
                .is_err()
        );
    }

    #[test]
    fn prepared_qe_heston_step_at_matches_direct_bits_and_invalidates_on_change() {
        use crate::monte_carlo::process::gbm::DriftSchedule;
        use finstack_quant_core::math::time_grid::TimeGrid;
        use std::sync::Arc;

        // Include an interval where `t + (t_next - t) != t_next` by 1 ULP to verify exact bit-identity.
        let grid = TimeGrid::from_times(vec![0.0, 0.381887309488307, 0.8920253619671504, 1.5])
            .expect("non-uniform grid");
        let proc_a = HestonProcess::new(
            HestonProcessParams::new(0.05, 0.01, 8.0, 0.04, 0.6, -0.7, 0.12).expect("valid"),
        );
        let sched = Arc::new(
            DriftSchedule::new(vec![0.0, 0.5, 1.0, 1.5], vec![0.0, 0.01, 0.04, 0.09])
                .expect("valid schedule"),
        );
        let proc_sched = proc_a.clone().with_drift_schedule(sched);
        let proc_b = HestonProcess::new(
            HestonProcessParams::new(0.09, 0.0, 2.0, 0.09, 0.4, -0.3, 0.08).expect("valid"),
        );

        let shocks = [[0.8, -0.5], [-1.1, 1.3], [0.4, -0.9]];
        for proc_ref in [&proc_a, &proc_sched] {
            let direct = QeHeston::new();
            let mut prepared = QeHeston::new();
            prepared.prepare(proc_ref, &grid);

            let mut x_prep = [100.0, 0.12];
            let mut x_dir = x_prep;
            for (index, &z) in shocks.iter().enumerate() {
                let iv = StepInterval {
                    index,
                    t: grid.time(index),
                    dt: grid.dt(index),
                };
                prepared
                    .step_at(iv, proc_ref, &mut x_prep, &z, &mut [])
                    .expect("prepared step_at");
                direct
                    .step(proc_ref, iv.t, iv.dt, &mut x_dir, &z, &mut [])
                    .expect("direct step");
                assert_eq!(x_prep[0].to_bits(), x_dir[0].to_bits());
                assert_eq!(x_prep[1].to_bits(), x_dir[1].to_bits());
            }
        }

        let mut prepared = QeHeston::new();
        prepared.prepare(&proc_a, &grid);
        let iv0 = StepInterval {
            index: 0,
            t: grid.time(0),
            dt: grid.dt(0),
        };

        // 1. Different HestonProcess and with_drift_schedule must invalidate cache.
        let direct_trap = QeHeston::new();
        for swapped in [&proc_b, &proc_sched] {
            let mut x_swap = [100.0, 0.12];
            let mut x_ref = x_swap;
            prepared
                .step_at(iv0, swapped, &mut x_swap, &[0.8, -0.5], &mut [])
                .expect("swapped step_at");
            direct_trap
                .step(swapped, iv0.t, iv0.dt, &mut x_ref, &[0.8, -0.5], &mut [])
                .expect("direct swapped");
            assert_eq!(x_swap[0].to_bits(), x_ref[0].to_bits());
            assert_eq!(x_swap[1].to_bits(), x_ref[1].to_bits());
        }

        // 2. Mismatched interval falls back to direct step bit-for-bit.
        let mut x_mm = [100.0, 0.12];
        let mut x_mm_ref = x_mm;
        prepared
            .step_at(
                StepInterval {
                    index: 0,
                    t: 0.2,
                    dt: 0.35,
                },
                &proc_a,
                &mut x_mm,
                &[0.5, -0.4],
                &mut [],
            )
            .expect("mismatched fallback");
        direct_trap
            .step(&proc_a, 0.2, 0.35, &mut x_mm_ref, &[0.5, -0.4], &mut [])
            .expect("direct mismatched ref");
        assert_eq!(x_mm[0].to_bits(), x_mm_ref[0].to_bits());
        assert_eq!(x_mm[1].to_bits(), x_mm_ref[1].to_bits());

        // 4. Empty-grid prepare clears cached state.
        let empty = TimeGrid::from_times(vec![0.0]).expect("empty grid");
        prepared.prepare(&proc_a, &empty);
        assert!(prepared.prepared_steps.is_empty());
        assert_eq!(prepared.prepared_process_id, None);
    }
}
