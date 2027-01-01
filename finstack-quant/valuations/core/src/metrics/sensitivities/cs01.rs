//! Reusable helpers for parallel and bucketed CS01 (credit spread sensitivity).
//!
//! This module is the **canonical CS01 reference for the workspace.** All
//! credit-bearing instruments (CDS, CDS Index, CDS Option, CDS Tranche, Bond,
//! Term Loan, Revolving Credit, Structured Credit, Convertible) report CS01
//! against this convention; any per-instrument calculator that deviates must
//! call out the deviation explicitly in its module documentation.
//!
//! # Canonical Methodology
//!
//! Where the instrument has an associated par CDS / hazard curve, CS01 is a
//! **parallel 1 bp shock to the par CDS curve, re-bootstrapped, with a
//! symmetric (central) finite difference**:
//!
//! ```text
//! CS01 = (PV(s + 1bp) - PV(s - 1bp)) / 2
//! ```
//!
//! where `s` is the par-spread term structure used to bootstrap the hazard
//! curve. The bumped curve is re-bootstrapped under the same CDS conventions
//! (doc clause, valuation convention, discount curve) as the base curve so
//! that CS01 measures market par-spread sensitivity rather than incidental
//! curve-construction artefacts. The bucketed variant applies the same shock
//! one tenor at a time and reports a per-bucket series whose sum reconciles
//! to the parallel value.
//!
//! # Zero-Anchor Bucket (`0y`)
//!
//! When the hazard curve carries a **zero-anchor knot** (`t = 0`) and the
//! configured bucket grid does not include `0.0`, the bucketed series gains a
//! synthetic leading `0y` bucket. Under the piecewise-constant hazard
//! convention that knot governs the forward segment
//! `[0, first_positive_knot)`; without the extra bucket, that segment's
//! sensitivity would be silently dropped and the bucket sum would no longer
//! reconcile to the parallel CS01. Consumers should therefore expect a `0y`
//! label (e.g. `bucketed_cs01::<curve>::0y`) for such curves; it is part of
//! the decomposition, not an artefact.
//!
//! Standard CS01 requires a lossless calibration recipe and rejects
//! directly-specified or otherwise unreplayable hazard curves. Bumping the
//! quotes and recalibrating is the only valid market CS01 on a hazard curve.
//! A direct bump of hazard intensities is published as `hazard01`, a
//! diagnostic for testing, and never under a `cs01` key.
//!
//! # Units and Sign Convention
//!
//! - CS01 is expressed in **currency units per basis point** (`1 bp = 0.0001`).
//! - A CS01 of `-50` means the position loses $50 of PV when par credit
//!   spreads widen by 1 bp.
//! - Sign convention (consistent across **all** CS01 calculators in the
//!   workspace, regardless of which methodology they use):
//!
//!   | Position                         | Expected CS01 sign |
//!   |----------------------------------|--------------------|
//!   | Long bond / sell protection      | Negative           |
//!   | Short bond / buy protection      | Positive           |
//!
//!   In words: a long credit-risk holder (long bond, sell protection) loses
//!   when spreads widen, so CS01 is negative; a short credit-risk holder
//!   (short bond, buy protection) gains when spreads widen, so CS01 is
//!   positive.

use crate::market::conventions::CdsValuationConvention;
use crate::market::conventions::ids::CdsDocClause;
use crate::metrics::finite_difference::sensitivity_central_diff;
use crate::metrics::sensitivities::bump_config;
use crate::metrics::{MetricContext, MetricId};
use crate::recalibration::{DealCdsQuoteOverride, QuoteBump};
use finstack_quant_core::market_data::context::MarketContext;
use finstack_quant_core::market_data::term_structures::HazardCurve;
use finstack_quant_core::types::CurveId;
#[cfg(not(target_arch = "wasm32"))]
use std::collections::VecDeque;
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{
    Condvar, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicUsize, Ordering},
};

#[cfg(not(target_arch = "wasm32"))]
mod parallel_pool {
    use super::*;
    use crate::recalibration::{
        HazardRecalibrationAction, HazardRecalibrationRequest, RecalibrationProvider,
    };

    pub(super) struct BatchCommon {
        pub(super) provider: Arc<dyn RecalibrationProvider>,
        pub(super) hazard: Arc<HazardCurve>,
        pub(super) source_market: Arc<MarketContext>,
        pub(super) target_market: Arc<MarketContext>,
        pub(super) discount_curve_id: CurveId,
        pub(super) doc_clause: Option<CdsDocClause>,
        pub(super) cds_valuation_convention: Option<CdsValuationConvention>,
        pub(super) deal_quote_override: Option<DealCdsQuoteOverride>,
    }

    pub(super) enum TaskAction {
        Parallel(f64),
        ExactQuote { quote_index: usize, bump_bp: f64 },
    }

    struct Cs01Batch {
        common: BatchCommon,
        actions: Vec<TaskAction>,
        parallel_count: usize,
        next_idx: AtomicUsize,
        parallel_remaining: AtomicUsize,
        remaining: AtomicUsize,
        results: Vec<Mutex<Option<finstack_quant_core::Result<Arc<HazardCurve>>>>>,
        done_lock: Mutex<bool>,
        done_cv: Condvar,
    }

    impl Cs01Batch {
        fn new(common: BatchCommon, actions: Vec<TaskAction>, parallel_count: usize) -> Arc<Self> {
            let len = actions.len();
            let mut results = Vec::with_capacity(len);
            for _ in 0..len {
                results.push(Mutex::new(None));
            }
            Arc::new(Self {
                common,
                actions,
                parallel_count,
                next_idx: AtomicUsize::new(0),
                parallel_remaining: AtomicUsize::new(parallel_count),
                remaining: AtomicUsize::new(len),
                results,
                done_lock: Mutex::new(false),
                done_cv: Condvar::new(),
            })
        }

        fn claim_next(&self) -> Option<usize> {
            let idx = self.next_idx.fetch_add(1, Ordering::Relaxed);
            (idx < self.actions.len()).then_some(idx)
        }

        fn mark_task_done(&self, idx: usize) {
            let parallel_done_now = idx < self.parallel_count
                && self.parallel_remaining.fetch_sub(1, Ordering::AcqRel) == 1;
            let all_done_now = self.remaining.fetch_sub(1, Ordering::AcqRel) == 1;
            if all_done_now || parallel_done_now {
                let mut done = self
                    .done_lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if all_done_now {
                    *done = true;
                }
                self.done_cv.notify_all();
            }
        }

        fn execute_task(&self, idx: usize) {
            struct TaskCompletionGuard<'a> {
                batch: &'a Cs01Batch,
                idx: usize,
                completed: bool,
            }

            impl Drop for TaskCompletionGuard<'_> {
                fn drop(&mut self) {
                    if !self.completed
                        && let Some(result_slot) = self.batch.results.get(self.idx)
                    {
                        let mut slot = result_slot
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if slot.is_none() {
                            *slot = Some(Err(finstack_quant_core::Error::Calibration {
                                message: format!(
                                    "CS01 worker task {} aborted unexpectedly during hazard curve re-calibration",
                                    self.idx
                                ),
                                category: "cs01_rebootstrap".to_string(),
                            }));
                        }
                    }
                    self.batch.mark_task_done(self.idx);
                }
            }

            let mut guard = TaskCompletionGuard {
                batch: self,
                idx,
                completed: false,
            };
            let action = match &self.actions[idx] {
                TaskAction::Parallel(bp) => {
                    HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(*bp))
                }
                TaskAction::ExactQuote {
                    quote_index,
                    bump_bp,
                } => HazardRecalibrationAction::ExactQuoteIndexBump {
                    quote_index: *quote_index,
                    bump_bp: *bump_bp,
                },
            };
            let req = HazardRecalibrationRequest {
                hazard: Arc::clone(&self.common.hazard),
                source_market: Arc::clone(&self.common.source_market),
                target_market: Arc::clone(&self.common.target_market),
                discount_curve_id: self.common.discount_curve_id.clone(),
                doc_clause: self.common.doc_clause,
                cds_valuation_convention: self.common.cds_valuation_convention,
                deal_quote_override: self.common.deal_quote_override,
                action,
            };
            let res = self.common.provider.rebuild_hazard_curve(&req);
            {
                let mut slot = self.results[idx]
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                *slot = Some(res);
            }
            guard.completed = true;
        }

        fn wait_parallel(&self) {
            while self.parallel_remaining.load(Ordering::Acquire) > 0 {
                let Some(idx) = self.claim_next() else {
                    break;
                };
                self.execute_task(idx);
            }
            if self.parallel_remaining.load(Ordering::Acquire) > 0 {
                let mut done = self
                    .done_lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                while self.parallel_remaining.load(Ordering::Acquire) > 0 {
                    done = self
                        .done_cv
                        .wait(done)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
            }
        }

        fn wait_all(&self) {
            while let Some(idx) = self.claim_next() {
                self.execute_task(idx);
            }
            if self.remaining.load(Ordering::Acquire) > 0 {
                let mut done = self
                    .done_lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                while !*done && self.remaining.load(Ordering::Acquire) > 0 {
                    done = self
                        .done_cv
                        .wait(done)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
            }
        }

        fn take_range(
            &self,
            start: usize,
            end: usize,
        ) -> Vec<finstack_quant_core::Result<Arc<HazardCurve>>> {
            self.results[start..end]
                .iter()
                .map(|slot| {
                    slot.lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .take()
                        .unwrap_or_else(|| {
                            Err(finstack_quant_core::Error::Calibration {
                                message: "missing CS01 task result".to_string(),
                                category: "cs01_rebootstrap".to_string(),
                            })
                        })
                })
                .collect()
        }
    }

    pub(crate) struct PrefetchedCs01Batch {
        batch: Arc<Cs01Batch>,
        bump_bp_bits: u64,
        parallel_count: usize,
        quote_indices: Vec<usize>,
        parallel_consumed: AtomicBool,
        bucketed_consumed: AtomicBool,
    }

    impl PrefetchedCs01Batch {
        fn matches(
            &self,
            hazard: &Arc<HazardCurve>,
            curves: &Arc<MarketContext>,
            request: &Cs01Request,
        ) -> bool {
            Arc::ptr_eq(&self.batch.common.hazard, hazard)
                && Arc::ptr_eq(&self.batch.common.source_market, curves)
                && self.batch.common.discount_curve_id == request.discount_curve_id
                && self.bump_bp_bits == request.bump_bp.to_bits()
                && self.batch.common.doc_clause == request.doc_clause
                && self.batch.common.cds_valuation_convention == request.cds_valuation_convention
                && self.batch.common.deal_quote_override == request.deal_quote_override
        }

        pub(super) fn take_parallel(
            &self,
            hazard: &Arc<HazardCurve>,
            curves: &Arc<MarketContext>,
            request: &Cs01Request,
        ) -> Option<Vec<finstack_quant_core::Result<Arc<HazardCurve>>>> {
            if self.parallel_count != 2 || !self.matches(hazard, curves, request) {
                return None;
            }
            if self.parallel_consumed.swap(true, Ordering::AcqRel) {
                return None;
            }
            self.batch.wait_parallel();
            Some(self.batch.take_range(0, 2))
        }

        pub(super) fn take_bucketed(
            &self,
            hazard: &Arc<HazardCurve>,
            curves: &Arc<MarketContext>,
            request: &Cs01Request,
            buckets: &[crate::recalibration::HazardSpreadRiskBucket],
        ) -> Option<Vec<finstack_quant_core::Result<Arc<HazardCurve>>>> {
            if self.quote_indices.is_empty()
                || self.quote_indices.len() != buckets.len()
                || !self
                    .quote_indices
                    .iter()
                    .zip(buckets.iter())
                    .all(|(&qi, b)| qi == b.quote_index)
                || !self.matches(hazard, curves, request)
            {
                return None;
            }
            if self.bucketed_consumed.swap(true, Ordering::AcqRel) {
                return None;
            }
            self.batch.wait_all();
            let start = self.parallel_count;
            let end = start + 2 * self.quote_indices.len();
            Some(self.batch.take_range(start, end))
        }

        pub(crate) fn wait_until_finished(&self) {
            self.batch.wait_all();
        }
    }

    pub(super) fn submit_prefetch(
        common: BatchCommon,
        bump_bp: f64,
        include_parallel: bool,
        quote_indices: Vec<usize>,
    ) -> Option<Arc<PrefetchedCs01Batch>> {
        let parallel_count = if include_parallel { 2 } else { 0 };
        let total = parallel_count + 2 * quote_indices.len();
        if total <= 1 {
            return None;
        }
        let mut actions = Vec::with_capacity(total);
        if include_parallel {
            actions.push(TaskAction::Parallel(bump_bp));
            actions.push(TaskAction::Parallel(-bump_bp));
        }
        for &quote_index in &quote_indices {
            actions.push(TaskAction::ExactQuote {
                quote_index,
                bump_bp,
            });
            actions.push(TaskAction::ExactQuote {
                quote_index,
                bump_bp: -bump_bp,
            });
        }
        let batch = Cs01Batch::new(common, actions, parallel_count);
        let p = pool();
        {
            let mut guard = p
                .queue
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.push_back(Arc::clone(&batch));
            p.cv.notify_all();
        }
        Some(Arc::new(PrefetchedCs01Batch {
            batch,
            bump_bp_bits: bump_bp.to_bits(),
            parallel_count,
            quote_indices,
            parallel_consumed: AtomicBool::new(false),
            bucketed_consumed: AtomicBool::new(false),
        }))
    }

    struct Cs01Pool {
        queue: Mutex<VecDeque<Arc<Cs01Batch>>>,
        cv: Condvar,
    }

    static CS01_POOL: OnceLock<Cs01Pool> = OnceLock::new();

    fn pool() -> &'static Cs01Pool {
        CS01_POOL.get_or_init(|| {
            let num_threads = std::thread::available_parallelism()
                .map_or(4, std::num::NonZeroUsize::get)
                .clamp(2, 12)
                .saturating_sub(1);
            let p = Cs01Pool {
                queue: Mutex::new(VecDeque::new()),
                cv: Condvar::new(),
            };
            for worker_id in 0..num_threads {
                let _ = std::thread::Builder::new()
                    .name(format!("finstack-cs01-{worker_id}"))
                    .spawn(|| {
                        let pool = pool();
                        loop {
                            let batch = {
                                let mut guard = pool
                                    .queue
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                                loop {
                                    while let Some(front) = guard.front() {
                                        if front.next_idx.load(Ordering::Relaxed)
                                            >= front.actions.len()
                                        {
                                            guard.pop_front();
                                        } else {
                                            break;
                                        }
                                    }
                                    if let Some(front) = guard.front() {
                                        break Arc::clone(front);
                                    }
                                    guard = pool
                                        .cv
                                        .wait(guard)
                                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                                }
                            };
                            while let Some(idx) = batch.claim_next() {
                                batch.execute_task(idx);
                            }
                        }
                    });
            }
            p
        })
    }

    pub(super) fn run_batch(
        common: BatchCommon,
        actions: Vec<TaskAction>,
    ) -> Vec<finstack_quant_core::Result<Arc<HazardCurve>>> {
        let len = actions.len();
        if len == 0 {
            return Vec::new();
        }
        if len == 1 {
            let batch = Cs01Batch::new(common, actions, 0);
            batch.execute_task(0);
            return batch.take_range(0, 1);
        }
        let batch = Cs01Batch::new(common, actions, 0);
        let p = pool();
        {
            let mut guard = p
                .queue
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            guard.push_back(Arc::clone(&batch));
            p.cv.notify_all();
        }
        batch.wait_all();
        batch.take_range(0, len)
    }

    #[cfg(test)]
    mod tests {
        use super::*;
        use crate::recalibration::{
            DiscountCurveRecalibrationRequest, HazardSpreadRiskBucket,
            RateMarketRecalibrationRequest,
        };
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::term_structures::DiscountCurve;
        use std::sync::mpsc;
        use std::time::Duration;

        struct UnwindOnFirstCallProvider {
            hazard: Arc<HazardCurve>,
            entered_tx: Mutex<Option<mpsc::Sender<()>>>,
            release_rx: Mutex<Option<mpsc::Receiver<()>>>,
        }

        impl RecalibrationProvider for UnwindOnFirstCallProvider {
            fn rebuild_rate_market(
                &self,
                _: &RateMarketRecalibrationRequest,
            ) -> finstack_quant_core::Result<Arc<MarketContext>> {
                Err(finstack_quant_core::Error::Validation("unused".into()))
            }

            fn rebuild_discount_curve(
                &self,
                _: &DiscountCurveRecalibrationRequest,
            ) -> finstack_quant_core::Result<Arc<DiscountCurve>> {
                Err(finstack_quant_core::Error::Validation("unused".into()))
            }

            fn rebuild_hazard_curve(
                &self,
                req: &HazardRecalibrationRequest,
            ) -> finstack_quant_core::Result<Arc<HazardCurve>> {
                if let HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(bp)) = req.action
                    && bp > 0.0
                {
                    if let Some(tx) = self
                        .entered_tx
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .take()
                    {
                        let _ = tx.send(());
                    }
                    if let Some(rx) = self
                        .release_rx
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .take()
                    {
                        let _ = rx.recv_timeout(Duration::from_secs(5));
                    }
                    std::panic::resume_unwind(Box::new("simulated worker unwind"));
                }
                Ok(Arc::clone(&self.hazard))
            }

            fn get_hazard_discount_curve_id(
                &self,
                _: &HazardCurve,
            ) -> finstack_quant_core::Result<CurveId> {
                Ok(CurveId::new("DISC"))
            }

            fn hazard_spread_risk_buckets(
                &self,
                _: &HazardCurve,
            ) -> finstack_quant_core::Result<Vec<HazardSpreadRiskBucket>> {
                Ok(Vec::new())
            }
        }

        fn make_batch(
            parallel_count: usize,
        ) -> finstack_quant_core::Result<(Arc<Cs01Batch>, mpsc::Receiver<()>, mpsc::Sender<()>)>
        {
            let as_of = time::macros::date!(2025 - 01 - 01);
            let hazard = Arc::new(HazardCurve::flat(
                "CREDIT",
                as_of,
                0.02,
                0.4,
                DayCount::Act365F,
            )?);
            let market = Arc::new(MarketContext::new());
            let (entered_tx, entered_rx) = mpsc::channel();
            let (release_tx, release_rx) = mpsc::channel();
            let provider = Arc::new(UnwindOnFirstCallProvider {
                hazard: Arc::clone(&hazard),
                entered_tx: Mutex::new(Some(entered_tx)),
                release_rx: Mutex::new(Some(release_rx)),
            });
            let batch = Cs01Batch::new(
                BatchCommon {
                    provider,
                    hazard,
                    source_market: Arc::clone(&market),
                    target_market: market,
                    discount_curve_id: CurveId::new("DISC"),
                    doc_clause: None,
                    cds_valuation_convention: None,
                    deal_quote_override: None,
                },
                vec![TaskAction::Parallel(1.0), TaskAction::Parallel(-1.0)],
                parallel_count,
            );
            Ok((batch, entered_rx, release_tx))
        }

        #[test]
        fn completion_guard_wakes_wait_parallel_and_records_error_on_unwind()
        -> finstack_quant_core::Result<()> {
            let (batch, entered_rx, release_tx) = make_batch(2)?;
            // Pre-claim both slots so task 0 runs on the worker and task 1 on the caller.
            assert_eq!(batch.claim_next(), Some(0));
            assert_eq!(batch.claim_next(), Some(1));
            assert_eq!(batch.claim_next(), None);

            let worker_batch = Arc::clone(&batch);
            let worker = std::thread::spawn(move || worker_batch.execute_task(0));
            entered_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("worker entered rebuild_hazard_curve");

            batch.execute_task(1);
            let trigger = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(20));
                let _ = release_tx.send(());
            });

            batch.wait_parallel();
            assert!(worker.join().is_err(), "worker should have unwound");
            trigger.join().expect("trigger thread exited");
            assert_eq!(batch.parallel_remaining.load(Ordering::Acquire), 0);
            assert_eq!(batch.remaining.load(Ordering::Acquire), 0);
            assert!(
                *batch
                    .done_lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
            );
            let mut results = batch.take_range(0, 2);
            let down = results.pop().expect("down result");
            let up = results.pop().expect("up result");
            assert!(down.is_ok());
            let err = up.expect_err("unwound task must record calibration error");
            assert!(err.to_string().contains("aborted unexpectedly"));
            Ok(())
        }

        #[test]
        fn completion_guard_wakes_wait_all_and_records_error_on_unwind()
        -> finstack_quant_core::Result<()> {
            let (batch, entered_rx, release_tx) = make_batch(0)?;
            assert_eq!(batch.claim_next(), Some(0));
            assert_eq!(batch.claim_next(), Some(1));
            assert_eq!(batch.claim_next(), None);

            let worker_batch = Arc::clone(&batch);
            let worker = std::thread::spawn(move || worker_batch.execute_task(0));
            entered_rx
                .recv_timeout(Duration::from_secs(5))
                .expect("worker entered rebuild_hazard_curve");

            batch.execute_task(1);
            let trigger = std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(20));
                let _ = release_tx.send(());
            });

            batch.wait_all();
            assert!(worker.join().is_err(), "worker should have unwound");
            trigger.join().expect("trigger thread exited");
            assert_eq!(batch.remaining.load(Ordering::Acquire), 0);
            assert!(
                *batch
                    .done_lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
            );
            let mut results = batch.take_range(0, 2);
            let down = results.pop().expect("down result");
            let up = results.pop().expect("up result");
            assert!(down.is_ok());
            let err = up.expect_err("unwound task must record calibration error");
            assert!(err.to_string().contains("aborted unexpectedly"));
            Ok(())
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) use parallel_pool::PrefetchedCs01Batch;

#[cfg(not(target_arch = "wasm32"))]
fn start_cs01_prefetch(
    context: &mut MetricContext,
    hazard_id: &CurveId,
    request: &Cs01Request,
    include_parallel: bool,
    include_bucketed: bool,
) {
    let bump_bp = request.bump_bp;
    if !bump_bp.is_finite() || bump_bp <= 0.0 {
        return;
    }
    let curves = Arc::clone(&context.curves);
    let Ok(hazard) = curves.get_hazard(hazard_id.as_str()) else {
        return;
    };
    if require_hazard_replay(hazard.as_ref(), "cs01").is_err() {
        return;
    }
    let Ok(provider) = context.recalibration_provider("cs01") else {
        return;
    };
    let quote_indices = if include_bucketed {
        let Ok(buckets) = context.hazard_spread_risk_buckets(hazard.as_ref()) else {
            return;
        };
        buckets.into_iter().map(|b| b.quote_index).collect()
    } else {
        Vec::new()
    };
    if !include_parallel && quote_indices.is_empty() {
        return;
    }
    if let Some(batch) = parallel_pool::submit_prefetch(
        parallel_pool::BatchCommon {
            provider,
            hazard,
            source_market: Arc::clone(&curves),
            target_market: curves,
            discount_curve_id: request.discount_curve_id.clone(),
            doc_clause: request.doc_clause,
            cds_valuation_convention: request.cds_valuation_convention,
            deal_quote_override: request.deal_quote_override,
        },
        bump_bp,
        include_parallel,
        quote_indices,
    ) {
        context.prefetched_cs01 = Some(batch);
    }
}

#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn try_prefetch_bond_cs01(
    context: &mut MetricContext,
    include_parallel: bool,
    include_bucketed: bool,
) {
    if (!include_parallel && !include_bucketed) || context.prefetched_cs01.is_some() {
        return;
    }
    let model = context
        .pricing_model()
        .unwrap_or_else(|| context.instrument.default_model());
    if !matches!(
        model,
        crate::pricer::ModelKey::HazardRate | crate::pricer::ModelKey::RatesCredit
    ) {
        return;
    }
    let Ok(Some((hazard_id, Some(discount_id)))) =
        resolve_optional_cs01_curves(context.instrument.as_ref(), true, "cs01")
    else {
        return;
    };
    let Ok(defaults) = bump_config::resolve(context) else {
        return;
    };
    let request = Cs01Request::generic(defaults.credit_spread_bump_bp, discount_id);
    start_cs01_prefetch(
        context,
        &hazard_id,
        &request,
        include_parallel,
        include_bucketed,
    );
}

/// Prefetch parallel and/or bucketed hazard curve recalibrations into
/// `context.prefetched_cs01` when not already active.
///
/// # Arguments
///
/// * `context` - Active metric evaluation context checked for paired CS01 hints.
/// * `hazard_id` - Primary hazard curve identifier targeted by the instrument.
/// * `request` - Canonical CS01 shock and CDS bootstrap convention settings.
/// * `include_parallel` - Whether to prefetch parallel spread bumps (`+/- bump_bp`).
/// * `include_bucketed` - Whether to prefetch all per-bucket quote bumps.
#[doc(hidden)]
pub fn ensure_cs01_prefetch(
    context: &mut MetricContext,
    hazard_id: &CurveId,
    request: &Cs01Request,
    include_parallel: bool,
    include_bucketed: bool,
) {
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (want_p, want_b) = context.requested_cs01;
        let p = want_p || include_parallel;
        let b = want_b || include_bucketed;
        if (p || b) && context.prefetched_cs01.is_none() {
            start_cs01_prefetch(context, hazard_id, request, p, b);
        }
    }
    #[cfg(target_arch = "wasm32")]
    let _ = (
        context,
        hazard_id,
        request,
        include_parallel,
        include_bucketed,
    );
}

fn validate_bump_bp(bump_bp: f64) -> finstack_quant_core::Result<()> {
    if !bump_bp.is_finite() || bump_bp <= 0.0 {
        return Err(finstack_quant_core::Error::Validation(format!(
            "CS01 bump size must be finite and positive, got {bump_bp}"
        )));
    }
    Ok(())
}

/// Require a lossless calibration recipe for a sensitivity that holds or
/// moves the par-spread quotes and recalibrates (CS01 and `recovery01`).
pub fn require_hazard_replay(
    hazard: &HazardCurve,
    operation: &str,
) -> finstack_quant_core::Result<()> {
    if hazard.hazard_calibration().is_some() {
        return Ok(());
    }
    Err(finstack_quant_core::Error::Calibration {
        message: format!(
            "{operation} requires a lossless calibration recipe for hazard curve '{}' \
             (a curve produced by the calibration pipeline, not one built directly from \
             hazard rates)",
            hazard.id()
        ),
        category: "hazard_replay".to_string(),
    })
}

/// Bump size and CDS bootstrap convention shared by the parallel and
/// key-rate quote-space CS01 engines.
pub struct Cs01Request {
    /// Symmetric bump applied to each par-spread quote, in basis points.
    pub bump_bp: f64,
    /// Discount curve used when re-bootstrapping the hazard curve.
    pub discount_curve_id: CurveId,
    /// Deal doc clause, when the instrument specifies one.
    pub doc_clause: Option<CdsDocClause>,
    /// Deal valuation convention, when the instrument specifies one.
    pub cds_valuation_convention: Option<CdsValuationConvention>,
    /// Optional deal-level clean-spread override.
    pub deal_quote_override: Option<DealCdsQuoteOverride>,
}

impl Cs01Request {
    /// Request with no deal-specific convention (generic calculators).
    pub fn generic(bump_bp: f64, discount_curve_id: CurveId) -> Self {
        Self {
            bump_bp,
            discount_curve_id,
            doc_clause: None,
            cds_valuation_convention: None,
            deal_quote_override: None,
        }
    }
}

/// Price with a replacement hazard curve and restore the original curve after repricing.
///
/// # Arguments
///
/// * `scratch` - Mutable pricing context holding the original hazard curve and any dependent credit indices.
/// * `bumped` - Replacement under the original hazard curve's market identifier.
/// * `original` - Shared hazard curve to restore after the pricing callback returns.
/// * `revalue_raw` - Pricing callback run once after a successful replacement. Its result is the bumped PV.
///
/// # Errors
///
/// Propagates insertion, repricing, and restoration errors. A rejected replacement prevents repricing.
pub fn reprice_with_hazard<B, F>(
    scratch: &mut MarketContext,
    bumped: B,
    original: &Arc<HazardCurve>,
    mut revalue_raw: F,
) -> finstack_quant_core::Result<f64>
where
    B: Into<finstack_quant_core::market_data::context::CurveStorage>,
    F: FnMut(&MarketContext) -> finstack_quant_core::Result<f64>,
{
    scratch.insert_mut(bumped)?;
    let pv = revalue_raw(scratch);
    scratch.insert_mut(Arc::clone(original))?;
    pv
}

/// Compute parallel quote-space CS01 through an explicit recalibration provider.
///
/// This is the common engine for direct pricer APIs and registered metrics. It
/// owns the symmetric quote bumps, replay requests, error classification, and
/// one-basis-point normalization; callers own only the bumped-hazard repricing
/// closure.
///
/// # Arguments
///
/// * `provider` - Recalibration backend used to rebuild the hazard curve after
///   symmetric par-spread quote bumps.
/// * `hazard` - Replayable base hazard curve whose calibration quotes are bumped.
/// * `source_market` - Market context used as the source for hazard recalibration.
/// * `target_market` - Market context supplying ancillary curves for the request.
/// * `request` - Bump size in basis points and CDS bootstrap conventions.
/// * `revalue_raw` - Callback returning the unrounded instrument PV for a bumped
///   hazard curve.
///
/// # Errors
///
/// Returns an error when the hazard is not replayable, the bump is invalid,
/// recalibration fails, or `revalue_raw` cannot price a bumped hazard curve.
pub fn compute_parallel_cs01_with_provider_raw<RevalFn>(
    provider: &dyn crate::recalibration::RecalibrationProvider,
    hazard: Arc<HazardCurve>,
    source_market: Arc<MarketContext>,
    target_market: Arc<MarketContext>,
    request: &Cs01Request,
    mut revalue_raw: RevalFn,
) -> finstack_quant_core::Result<f64>
where
    RevalFn: FnMut(Arc<HazardCurve>) -> finstack_quant_core::Result<f64>,
{
    let Cs01Request {
        bump_bp,
        discount_curve_id,
        doc_clause,
        cds_valuation_convention,
        deal_quote_override,
    } = request;
    let bump_bp = *bump_bp;
    require_hazard_replay(hazard.as_ref(), "quote-space CS01")?;
    validate_bump_bp(bump_bp)?;

    let rebuild = |bump: QuoteBump, direction: &str| {
        provider
            .rebuild_hazard_curve(&crate::recalibration::HazardRecalibrationRequest {
                hazard: Arc::clone(&hazard),
                source_market: Arc::clone(&source_market),
                target_market: Arc::clone(&target_market),
                discount_curve_id: discount_curve_id.clone(),
                doc_clause: *doc_clause,
                cds_valuation_convention: *cds_valuation_convention,
                deal_quote_override: *deal_quote_override,
                action: crate::recalibration::HazardRecalibrationAction::SpreadBump(bump),
            })
            .map_err(|error| finstack_quant_core::Error::Calibration {
                message: format!(
                    "CS01 {direction}-bumped hazard curve re-calibration failed for '{}': {error}",
                    hazard.id()
                ),
                category: "cs01_rebootstrap".to_string(),
            })
    };

    let bumped_up = rebuild(QuoteBump::ParallelBp(bump_bp), "up")?;
    let bumped_down = rebuild(QuoteBump::ParallelBp(-bump_bp), "down")?;
    let pv_up = revalue_raw(bumped_up)?;
    let pv_down = revalue_raw(bumped_down)?;
    sensitivity_central_diff(pv_up, pv_down, bump_bp)
}

/// Compute parallel CS01 by bumping par spreads and re-calibrating.
///
/// Calculates credit spread sensitivity by shifting the par spreads in parallel
/// and re-bootstrapping the hazard curve.
///
/// # Arguments
///
/// * `context` - Metric context containing instrument and market data
/// * `hazard_id` - ID of the hazard curve to bump
/// * `discount_id` - ID of the discount curve used for calibration (optional)
/// * `bump_bp` - Bump size in basis points (typically 1.0 for CS01)
/// * `revalue_raw` - Closure that reprices the instrument with a bumped context,
///   returning raw f64 for precision
///
/// # Errors
///
/// Returns an error if hazard curve re-calibration fails. This ensures that CS01
/// is computed under a consistent definition (par spread bump + rebootstrap) rather
/// than silently falling back to a different methodology.
pub fn compute_parallel_cs01_with_context_raw<RevalFn>(
    context: &mut MetricContext,
    hazard_id: &CurveId,
    request: &Cs01Request,
    mut revalue_raw: RevalFn,
) -> finstack_quant_core::Result<f64>
where
    RevalFn: FnMut(&MarketContext) -> finstack_quant_core::Result<f64>,
{
    let curves = Arc::clone(&context.curves);
    let base_ctx = curves.as_ref();
    let hazard = base_ctx.get_hazard(hazard_id.as_str())?;
    // Preserve the quote-space contract before looking up the execution
    // provider, so an unreplayable curve reports the primary input defect.
    require_hazard_replay(hazard.as_ref(), "quote-space CS01")?;
    let provider = context.recalibration_provider("cs01")?;
    #[cfg(not(target_arch = "wasm32"))]
    {
        let Cs01Request {
            bump_bp,
            discount_curve_id,
            doc_clause,
            cds_valuation_convention,
            deal_quote_override,
        } = request;
        let bump_bp = *bump_bp;
        validate_bump_bp(bump_bp)?;
        let mut rebuilt = context
            .prefetched_cs01
            .as_ref()
            .and_then(|prefetched| prefetched.take_parallel(&hazard, &curves, request))
            .unwrap_or_else(|| {
                parallel_pool::run_batch(
                    parallel_pool::BatchCommon {
                        provider,
                        hazard: Arc::clone(&hazard),
                        source_market: Arc::clone(&curves),
                        target_market: curves,
                        discount_curve_id: discount_curve_id.clone(),
                        doc_clause: *doc_clause,
                        cds_valuation_convention: *cds_valuation_convention,
                        deal_quote_override: *deal_quote_override,
                    },
                    vec![
                        parallel_pool::TaskAction::Parallel(bump_bp),
                        parallel_pool::TaskAction::Parallel(-bump_bp),
                    ],
                )
            });
        let mut iter = rebuilt.drain(..);
        let bumped_up = iter
            .next()
            .transpose()
            .map_err(|error| finstack_quant_core::Error::Calibration {
                message: format!(
                    "CS01 up-bumped hazard curve re-calibration failed for '{}': {error}",
                    hazard.id()
                ),
                category: "cs01_rebootstrap".to_string(),
            })?
            .ok_or_else(|| finstack_quant_core::Error::Calibration {
                message: "missing CS01 up-bumped hazard curve".to_string(),
                category: "cs01_rebootstrap".to_string(),
            })?;
        let bumped_down = iter
            .next()
            .transpose()
            .map_err(|error| finstack_quant_core::Error::Calibration {
                message: format!(
                    "CS01 down-bumped hazard curve re-calibration failed for '{}': {error}",
                    hazard.id()
                ),
                category: "cs01_rebootstrap".to_string(),
            })?
            .ok_or_else(|| finstack_quant_core::Error::Calibration {
                message: "missing CS01 down-bumped hazard curve".to_string(),
                category: "cs01_rebootstrap".to_string(),
            })?;
        let (pv_up, pv_down) = context.with_market_scratch(|_, scratch| {
            let pv_up = reprice_with_hazard(scratch, bumped_up, &hazard, &mut revalue_raw)?;
            let pv_down = reprice_with_hazard(scratch, bumped_down, &hazard, &mut revalue_raw)?;
            Ok((pv_up, pv_down))
        })?;
        sensitivity_central_diff(pv_up, pv_down, bump_bp)
    }
    #[cfg(target_arch = "wasm32")]
    compute_parallel_cs01_with_provider_raw(
        provider.as_ref(),
        Arc::clone(&hazard),
        Arc::clone(&curves),
        curves,
        request,
        |bumped_hazard| {
            context.with_market_scratch(|_, scratch| {
                reprice_with_hazard(scratch, bumped_hazard, &hazard, &mut revalue_raw)
            })
        },
    )
}

/// Compute key-rate CS01 series by bumping par spreads at specific tenors.
///
/// - Buckets are the exact ordered `spread_risk_inputs` replay bindings.
/// - Each bucket bumps one atomic replay quote by identity, never by tenor proximity.
/// - `bump_bp` is the bump size in basis points (typically 1.0 for CS01)
///
/// # Errors
///
/// Returns an error if hazard curve re-calibration fails. This ensures that CS01
/// is computed under a consistent definition rather than silently falling back.
/// `series_id` names the bucketed series stored on the context; `request`
/// carries the bump size and CDS bootstrap convention.
pub fn compute_key_rate_cs01_series_with_context_raw<RevalFn>(
    context: &mut MetricContext,
    hazard_id: &CurveId,
    series_id: MetricId,
    request: &Cs01Request,
    revalue_raw: RevalFn,
) -> finstack_quant_core::Result<f64>
where
    RevalFn: FnMut(&MarketContext) -> finstack_quant_core::Result<f64>,
{
    let hazard = context.curves.get_hazard(hazard_id.as_str())?;
    compute_key_rate_cs01_series_for_hazard(context, hazard, series_id, request, revalue_raw)
}

/// The same exact-quote bucketing for a hazard embedded in a credit index.
pub fn compute_key_rate_cs01_series_for_hazard<RevalFn>(
    context: &mut MetricContext,
    hazard: Arc<HazardCurve>,
    series_id: MetricId,
    request: &Cs01Request,
    mut revalue_raw: RevalFn,
) -> finstack_quant_core::Result<f64>
where
    RevalFn: FnMut(&MarketContext) -> finstack_quant_core::Result<f64>,
{
    let Cs01Request {
        bump_bp,
        discount_curve_id,
        doc_clause,
        cds_valuation_convention,
        deal_quote_override,
    } = request;
    let bump_bp = *bump_bp;
    validate_bump_bp(bump_bp)?;
    let curves = Arc::clone(&context.curves);
    let hazard_ref = hazard.as_ref();
    require_hazard_replay(hazard_ref, "quote-space bucketed CS01")?;
    let buckets = context.hazard_spread_risk_buckets(hazard_ref)?;

    #[cfg(not(target_arch = "wasm32"))]
    let prebuilt = if buckets.is_empty() {
        Vec::new()
    } else if let Some(prefetched_results) = context
        .prefetched_cs01
        .as_ref()
        .and_then(|prefetched| prefetched.take_bucketed(&hazard, &curves, request, &buckets))
    {
        prefetched_results
    } else {
        let provider = context.recalibration_provider("bucketed_cs01")?;
        let mut actions = Vec::with_capacity(buckets.len() * 2);
        for bucket in &buckets {
            actions.push(parallel_pool::TaskAction::ExactQuote {
                quote_index: bucket.quote_index,
                bump_bp,
            });
            actions.push(parallel_pool::TaskAction::ExactQuote {
                quote_index: bucket.quote_index,
                bump_bp: -bump_bp,
            });
        }
        parallel_pool::run_batch(
            parallel_pool::BatchCommon {
                provider,
                hazard: Arc::clone(&hazard),
                source_market: Arc::clone(&curves),
                target_market: Arc::clone(&curves),
                discount_curve_id: discount_curve_id.clone(),
                doc_clause: *doc_clause,
                cds_valuation_convention: *cds_valuation_convention,
                deal_quote_override: *deal_quote_override,
            },
            actions,
        )
    };

    let series = context.with_market_scratch(|context, scratch| {
        let mut series: Vec<(std::borrow::Cow<'static, str>, f64)> =
            Vec::with_capacity(buckets.len());

        #[cfg(not(target_arch = "wasm32"))]
        let mut prebuilt_iter = prebuilt.into_iter();

        for bucket in &buckets {
            let label = std::borrow::Cow::Owned(bucket.get_metric_label(&buckets));

            #[cfg(not(target_arch = "wasm32"))]
            let (bumped_hazard_up, bumped_hazard_down) = {
                let up_res = prebuilt_iter.next().ok_or_else(|| {
                    finstack_quant_core::Error::Calibration {
                        message: "missing prebuilt CS01 up curve".to_string(),
                        category: "cs01_rebootstrap".to_string(),
                    }
                })?;
                let down_res = prebuilt_iter.next().ok_or_else(|| {
                    finstack_quant_core::Error::Calibration {
                        message: "missing prebuilt CS01 down curve".to_string(),
                        category: "cs01_rebootstrap".to_string(),
                    }
                })?;
                let bumped_hazard_up =
                    up_res.map_err(|e| finstack_quant_core::Error::Calibration {
                        message: format!(
                            "CS01 bucket '{}' up-bump hazard re-calibration failed: {}",
                            label, e
                        ),
                        category: "cs01_rebootstrap".to_string(),
                    })?;
                let bumped_hazard_down =
                    down_res.map_err(|e| finstack_quant_core::Error::Calibration {
                        message: format!(
                            "CS01 bucket '{}' down-bump hazard re-calibration failed: {}",
                            label, e
                        ),
                        category: "cs01_rebootstrap".to_string(),
                    })?;
                (bumped_hazard_up, bumped_hazard_down)
            };

            #[cfg(target_arch = "wasm32")]
            let (bumped_hazard_up, bumped_hazard_down) = {
                let rebuild = |bp: f64, direction: &str| {
                    context
                        .rebuild_hazard_curve(
                            crate::recalibration::HazardRecalibrationRequest {
                                hazard: Arc::clone(&hazard),
                                source_market: Arc::clone(&curves),
                                target_market: Arc::clone(&curves),
                                discount_curve_id: discount_curve_id.clone(),
                                doc_clause: *doc_clause,
                                cds_valuation_convention: *cds_valuation_convention,
                                deal_quote_override: *deal_quote_override,
                                action:
                                    crate::recalibration::HazardRecalibrationAction::ExactQuoteIndexBump {
                                        quote_index: bucket.quote_index,
                                        bump_bp: bp,
                                    },
                            },
                            "bucketed_cs01",
                        )
                        .map_err(|e| finstack_quant_core::Error::Calibration {
                            message: format!(
                                "CS01 bucket '{}' {direction}-bump hazard re-calibration failed: {}",
                                label, e
                            ),
                            category: "cs01_rebootstrap".to_string(),
                        })
                };
                (rebuild(bump_bp, "up")?, rebuild(-bump_bp, "down")?)
            };

            let _ = context;
            let pv_bumped_up =
                reprice_with_hazard(scratch, bumped_hazard_up, &hazard, &mut revalue_raw)?;
            let pv_bumped_down =
                reprice_with_hazard(scratch, bumped_hazard_down, &hazard, &mut revalue_raw)?;

            let cs01 = sensitivity_central_diff(pv_bumped_up, pv_bumped_down, bump_bp)?;
            series.push((label, cs01));
        }

        Ok(series)
    })?;

    let total = super::bucket_total(&series)?;
    context.store_bucketed_series(series_id, series)?;
    Ok(total)
}

use crate::instruments::Instrument;
use crate::metrics::MetricCalculator;

/// Resolve all distinct declared credit curves and the primary discount curve ID
/// from an instrument's declared dependencies.
fn resolve_all_cs01_curves(
    instrument: &dyn Instrument,
) -> finstack_quant_core::Result<(Vec<CurveId>, Option<CurveId>)> {
    let curves = instrument.market_dependencies()?.curves;
    let mut unique_credit = Vec::new();
    for id in curves.credit_curves {
        if !unique_credit.contains(&id) {
            unique_credit.push(id);
        }
    }
    Ok((unique_credit, curves.discount_curves.first().cloned()))
}

/// Build the validation error raised when a CS01 calculator that requires a
/// credit curve is applied to an instrument that declares none.
fn missing_credit_curve_error(
    instrument: &dyn Instrument,
    metric_name: &str,
) -> finstack_quant_core::Error {
    finstack_quant_core::Error::Validation(format!(
        "Instrument {} has no credit curve dependencies for {} calculation",
        instrument.id(),
        metric_name
    ))
}

/// Resolve an instrument's hazard and optional discount curve identifiers for CS01.
///
/// # Arguments
///
/// * `instrument` - Instrument whose declared credit and discount curve
///   dependencies are inspected.
/// * `empty_credit_curve_zero` - When `true`, returns `Ok(None)` if the
///   instrument declares no credit curve so callers can report zero; when
///   `false`, returns a validation error.
/// * `metric_name` - Metric label embedded in the missing-credit-curve error
///   message (for example, `"CS01"` or `"bucketed CS01"`).
///
/// # Errors
///
/// Returns a validation error if dependency extraction fails, or when no credit
/// curve is declared and `empty_credit_curve_zero` is `false`.
pub fn resolve_optional_cs01_curves(
    instrument: &dyn Instrument,
    empty_credit_curve_zero: bool,
    metric_name: &str,
) -> finstack_quant_core::Result<Option<(CurveId, Option<CurveId>)>> {
    let (credit_curves, discount_id) = resolve_all_cs01_curves(instrument)?;
    match credit_curves.into_iter().next() {
        Some(hazard_id) => Ok(Some((hazard_id, discount_id))),
        None if empty_credit_curve_zero => Ok(None),
        None => Err(missing_credit_curve_error(instrument, metric_name)),
    }
}

/// Generic BucketedCs01 calculator for any instrument that declares a credit
/// curve dependency.
#[derive(Default)]
pub struct GenericBucketedCs01;

/// Generic parallel CS01 calculator that returns a scalar (not bucketed).
///
/// Computes CS01 by applying a parallel bump to the entire hazard curve.
#[derive(Default)]
pub struct GenericParallelCs01;

impl GenericParallelCs01 {
    /// Compute parallel quote-space CS01 using a caller-supplied repricing callback.
    ///
    /// # Arguments
    ///
    /// * `context` - Metric context carrying the instrument, base market, and valuation date.
    /// * `reval` - Repricing callback evaluated against each bumped market context.
    ///
    /// # Errors
    ///
    /// Returns an error if the instrument has no credit/discount curve dependency,
    /// hazard curve recalibration fails, or `reval` returns an error.
    pub fn calculate_with_reval<RevalFn>(
        &self,
        context: &mut MetricContext,
        mut reval: RevalFn,
    ) -> finstack_quant_core::Result<f64>
    where
        RevalFn: FnMut(&MarketContext) -> finstack_quant_core::Result<f64>,
    {
        let (hazard_ids, deal_discount_id) = resolve_all_cs01_curves(context.instrument.as_ref())?;
        if hazard_ids.is_empty() {
            return Err(missing_credit_curve_error(
                context.instrument.as_ref(),
                "CS01",
            ));
        }

        let bump_bp = bump_config::resolve(context)?.credit_spread_bump_bp;
        let provider = context.recalibration_provider("cs01").ok();
        let mut total = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for hazard_id in hazard_ids {
            let discount_id = provider
                .as_ref()
                .and_then(|p| {
                    let h = context.curves.get_hazard(hazard_id.as_str()).ok()?;
                    p.get_hazard_discount_curve_id(&h).ok()
                })
                .or_else(|| deal_discount_id.clone())
                .ok_or_else(|| finstack_quant_core::Error::Calibration {
                    message: "CS01 requires a discount curve identifier".to_string(),
                    category: "cs01_rebootstrap".to_string(),
                })?;

            let request = Cs01Request::generic(bump_bp, discount_id);
            let cs01 =
                compute_parallel_cs01_with_context_raw(context, &hazard_id, &request, &mut reval)?;
            context.insert_computed(
                MetricId::composite(&MetricId::Cs01, &[hazard_id.as_str()]),
                cs01,
            )?;
            total.add(cs01)?;
        }

        total.get_total()
    }
}

impl MetricCalculator for GenericParallelCs01 {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let reval = cs01_reval(context);
        self.calculate_with_reval(context, reval)
    }
}

impl GenericBucketedCs01 {
    /// Compute key-rate bucketed quote-space CS01 using a caller-supplied repricing callback.
    ///
    /// # Arguments
    ///
    /// * `context` - Metric context carrying the instrument, base market, and valuation date.
    /// * `reval` - Repricing callback evaluated against each bumped market context.
    ///
    /// # Errors
    ///
    /// Returns an error if the instrument has no credit/discount curve dependency,
    /// hazard curve recalibration fails, or `reval` returns an error.
    pub fn calculate_with_reval<RevalFn>(
        &self,
        context: &mut MetricContext,
        mut reval: RevalFn,
    ) -> finstack_quant_core::Result<f64>
    where
        RevalFn: FnMut(&MarketContext) -> finstack_quant_core::Result<f64>,
    {
        let (hazard_ids, deal_discount_id) = resolve_all_cs01_curves(context.instrument.as_ref())?;
        if hazard_ids.is_empty() {
            return Err(missing_credit_curve_error(
                context.instrument.as_ref(),
                "bucketed CS01",
            ));
        }

        let defaults = bump_config::resolve(context)?;
        let bump_bp = defaults.credit_spread_bump_bp;
        let provider = context.recalibration_provider("bucketed_cs01").ok();
        let mut total = finstack_quant_core::math::summation::NeumaierAccumulator::new();
        for hazard_id in hazard_ids {
            let discount_id = provider
                .as_ref()
                .and_then(|p| {
                    let h = context.curves.get_hazard(hazard_id.as_str()).ok()?;
                    p.get_hazard_discount_curve_id(&h).ok()
                })
                .or_else(|| deal_discount_id.clone())
                .ok_or_else(|| finstack_quant_core::Error::Calibration {
                    message: "bucketed CS01 requires a discount curve identifier".to_string(),
                    category: "cs01_rebootstrap".to_string(),
                })?;

            let series_id = MetricId::composite(&MetricId::BucketedCs01, &[hazard_id.as_str()]);
            let request = Cs01Request::generic(bump_bp, discount_id);
            let curve_total = compute_key_rate_cs01_series_with_context_raw(
                context, &hazard_id, series_id, &request, &mut reval,
            )?;
            total.add(curve_total)?;
        }

        total.get_total()
    }
}

impl MetricCalculator for GenericBucketedCs01 {
    fn calculate(&self, context: &mut MetricContext) -> finstack_quant_core::Result<f64> {
        let reval = cs01_reval(context);
        self.calculate_with_reval(context, reval)
    }
}

/// Build the reval closure used by CS01 calculators.
pub fn cs01_reval(
    context: &MetricContext,
) -> impl FnMut(&MarketContext) -> finstack_quant_core::Result<f64> + use<> {
    let inst_arc = Arc::clone(&context.instrument);
    let dispatch = context.clone_pricer_dispatch();
    let as_of = context.as_of;
    move |temp_ctx: &MarketContext| dispatch.price_raw(inst_arc.as_ref(), temp_ctx, as_of)
}

#[cfg(test)]
mod tests {

    #[test]
    fn rejected_hazard_swap_returns_before_repricing() -> finstack_quant_core::Result<()> {
        use finstack_quant_core::dates::DayCount;
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::{DiscountCurve, HazardCurve};
        use std::sync::Arc;
        let date = time::macros::date!(2025 - 01 - 01);
        let hazard = Arc::new(HazardCurve::flat(
            "CREDIT",
            date,
            0.02,
            0.4,
            DayCount::Act365F,
        )?);
        let discount = DiscountCurve::flat("CREDIT", date, 0.03, DayCount::Act365F)?;
        let mut scratch = MarketContext::new().insert(discount)?;
        let mut repriced = false;
        let result = super::reprice_with_hazard(&mut scratch, Arc::clone(&hazard), &hazard, |_| {
            repriced = true;
            Ok(0.0)
        });
        assert!(result.is_err());
        assert!(!repriced);
        assert!(scratch.get_discount("CREDIT").is_ok());
        Ok(())
    }

    #[test]
    fn cs01_reports_per_bp_for_a_fractional_quote_shock() {
        // PV samples from a quadratic at 1.1 and 0.9 bp. Its midpoint
        // slope is exactly 2 currency units per bp. Allow binary64 roundoff.
        let risk = super::sensitivity_central_diff(1.21, 0.81, 0.1).expect("finite samples");
        assert!((risk - 2.0).abs() < 1e-14);
    }

    #[test]
    fn bucketed_cs01_rejects_invalid_bump_bp_upfront() -> finstack_quant_core::Result<()> {
        use crate::instruments::{Instrument, MarketDependencies};
        use crate::metrics::{MetricContext, MetricId};
        use crate::pricer::InstrumentType;
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::{Date, DayCount};
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::HazardCurve;
        use finstack_quant_core::money::Money;
        use finstack_quant_core::types::{Attributes, CurveId};
        use std::sync::Arc;

        #[derive(Clone, Default)]
        struct NoopInstrument {
            attrs: Attributes,
        }

        crate::impl_empty_cashflow_provider!(
            NoopInstrument,
            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
        );

        impl Instrument for NoopInstrument {
            fn includes_valuation_date_cashflows(&self) -> bool {
                false
            }

            fn id(&self) -> &str {
                "noop"
            }

            fn key(&self) -> InstrumentType {
                InstrumentType::Cds
            }

            fn default_model(&self) -> crate::pricer::ModelKey {
                crate::pricer::ModelKey::Discounting
            }

            fn as_any(&self) -> &dyn std::any::Any {
                self
            }

            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }

            fn attributes(&self) -> &Attributes {
                &self.attrs
            }

            fn attributes_mut(&mut self) -> &mut Attributes {
                &mut self.attrs
            }

            fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
                Ok(MarketDependencies::new())
            }

            fn base_value(&self, _: &MarketContext, _: Date) -> finstack_quant_core::Result<Money> {
                Money::new(0.0, Currency::USD)
            }

            fn clone_box(&self) -> Box<dyn Instrument> {
                Box::new(self.clone())
            }
        }

        let as_of = time::macros::date!(2025 - 01 - 01);
        let hazard = Arc::new(HazardCurve::flat(
            "CREDIT",
            as_of,
            0.02,
            0.4,
            DayCount::Act365F,
        )?);
        let market = Arc::new(MarketContext::new().insert(Arc::clone(&hazard))?);
        let mut context = MetricContext::new(
            Arc::new(NoopInstrument::default()),
            market,
            as_of,
            Money::new(0.0, Currency::USD)?,
            MetricContext::default_config(),
        );
        let series_id = MetricId::composite(&MetricId::BucketedCs01, &["CREDIT"]);

        for invalid_bump in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            let request = super::Cs01Request::generic(invalid_bump, CurveId::new("DISC"));
            let mut repriced = false;
            let err = super::compute_key_rate_cs01_series_for_hazard(
                &mut context,
                Arc::clone(&hazard),
                series_id.clone(),
                &request,
                |_| {
                    repriced = true;
                    Ok(0.0)
                },
            )
            .expect_err("invalid bump_bp must return validation error");
            assert!(!repriced);
            assert!(
                matches!(err, finstack_quant_core::Error::Validation(_)),
                "expected Validation error for bump_bp={invalid_bump}, got {err:?}"
            );
            assert!(err.to_string().contains("CS01 bump size must be finite"));
        }
        Ok(())
    }

    #[test]
    fn generic_parallel_cs01_aggregates_all_active_credit_curves() -> finstack_quant_core::Result<()>
    {
        use crate::instruments::{Instrument, MarketDependencies};
        use crate::metrics::traits::MetricCalculator;
        use crate::metrics::{MetricContext, MetricId};
        use crate::pricer::InstrumentType;
        use crate::recalibration::{
            DiscountCurveRecalibrationRequest, HazardRecalibrationAction,
            HazardRecalibrationRequest, HazardSpreadRiskBucket, QuoteBump,
            RateMarketRecalibrationRequest, RecalibrationProvider,
        };
        use finstack_quant_core::currency::Currency;
        use finstack_quant_core::dates::{Date, DayCount};
        use finstack_quant_core::market_data::context::MarketContext;
        use finstack_quant_core::market_data::term_structures::{
            DiscountCurve, HazardCalibrationInput, HazardCalibrationOrigin,
            HazardCalibrationRecipe, HazardCurve,
        };
        use finstack_quant_core::money::Money;
        use finstack_quant_core::types::{Attributes, CurveId};
        use std::sync::Arc;

        struct LinearSpreadProvider;
        impl RecalibrationProvider for LinearSpreadProvider {
            fn rebuild_rate_market(
                &self,
                _request: &RateMarketRecalibrationRequest,
            ) -> finstack_quant_core::Result<Arc<MarketContext>> {
                Err(finstack_quant_core::Error::Validation("unused".into()))
            }
            fn rebuild_discount_curve(
                &self,
                _request: &DiscountCurveRecalibrationRequest,
            ) -> finstack_quant_core::Result<Arc<DiscountCurve>> {
                Err(finstack_quant_core::Error::Validation("unused".into()))
            }
            fn hazard_spread_risk_buckets(
                &self,
                _hazard: &HazardCurve,
            ) -> finstack_quant_core::Result<Vec<HazardSpreadRiskBucket>> {
                Ok(Vec::new())
            }
            fn get_hazard_discount_curve_id(
                &self,
                _hazard: &HazardCurve,
            ) -> finstack_quant_core::Result<CurveId> {
                Ok(CurveId::new("USD-OIS"))
            }
            fn rebuild_hazard_curve(
                &self,
                request: &HazardRecalibrationRequest,
            ) -> finstack_quant_core::Result<Arc<HazardCurve>> {
                let HazardRecalibrationAction::SpreadBump(QuoteBump::ParallelBp(bp)) =
                    request.action
                else {
                    return Err(finstack_quant_core::Error::Validation(
                        "unexpected action".into(),
                    ));
                };
                let base_lambda = request.hazard.knots()[0].max(0.0);
                // Store bumped spread as flat hazard shifted by bp * 1e-4.
                let base_rate = request.hazard.hazard_rate(base_lambda)?;
                Ok(Arc::new(HazardCurve::flat(
                    request.hazard.id().as_str(),
                    request.hazard.base_date(),
                    (base_rate + bp * 1e-4).max(0.0),
                    0.4,
                    DayCount::Act365F,
                )?))
            }
        }

        #[derive(Clone, Default)]
        struct TwoCreditStub {
            attrs: Attributes,
        }
        crate::impl_empty_cashflow_provider!(
            TwoCreditStub,
            finstack_quant_cashflows::builder::CashflowRepresentation::NoResidual
        );
        impl Instrument for TwoCreditStub {
            fn includes_valuation_date_cashflows(&self) -> bool {
                false
            }
            fn id(&self) -> &str {
                "two-credit"
            }
            fn key(&self) -> InstrumentType {
                InstrumentType::Cds
            }

            fn default_model(&self) -> crate::pricer::ModelKey {
                crate::pricer::ModelKey::Discounting
            }
            fn as_any(&self) -> &dyn std::any::Any {
                self
            }
            fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
                self
            }
            fn attributes(&self) -> &Attributes {
                &self.attrs
            }
            fn attributes_mut(&mut self) -> &mut Attributes {
                &mut self.attrs
            }
            fn market_dependencies(&self) -> finstack_quant_core::Result<MarketDependencies> {
                let mut deps = MarketDependencies::new();
                deps.add_discount_curve("USD-OIS");
                deps.add_credit_curve("CR-A");
                deps.add_credit_curve("CR-B");
                Ok(deps)
            }
            fn base_value(
                &self,
                market: &MarketContext,
                _: Date,
            ) -> finstack_quant_core::Result<Money> {
                Money::new(
                    self.base_value_raw(market, time::macros::date!(2025 - 01 - 01))?,
                    Currency::USD,
                )
            }
            fn base_value_raw_with_currency(
                &self,
                market: &MarketContext,
                _: Date,
            ) -> finstack_quant_core::Result<(f64, Currency)> {
                // Exact linear sensitivity: -2.0 per bp on CR-A, -5.0 per bp on CR-B.
                let a = market.get_hazard("CR-A")?.hazard_rate(1.0)?;
                let b = market.get_hazard("CR-B")?.hazard_rate(1.0)?;
                Ok((-20_000.0 * a - 50_000.0 * b, Currency::USD))
            }
            fn clone_box(&self) -> Box<dyn Instrument> {
                Box::new(self.clone())
            }
        }

        let as_of = time::macros::date!(2025 - 01 - 01);
        let pillar = as_of + time::Duration::days(365);
        let recipe = || {
            let input = HazardCalibrationInput {
                quote: serde_json::json!({"id": "q1", "type": "cds_par_spread", "entity": "ACME", "convention": {"currency": "USD", "doc_clause": "isda_na"}, "recovery_rate": 0.4, "spread_bp": 200.0, "pillar": {"date": "2026-01-01"}}),
                pillar_date: pillar,
                pillar_time: 1.0,
            };
            HazardCalibrationRecipe::new(
                HazardCalibrationOrigin::Benchmark,
                serde_json::json!({}),
                vec![input.clone()],
                vec![input],
                serde_json::json!({}),
            )
            .expect("valid test recipe")
        };
        let disc = DiscountCurve::flat("USD-OIS", as_of, 0.03, DayCount::Act365F)?;
        let cr_a = HazardCurve::builder("CR-A")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.4)
            .knots([(1.0, 0.02)])
            .hazard_calibration(recipe())
            .build()?;
        let cr_b = HazardCurve::builder("CR-B")
            .base_date(as_of)
            .day_count(DayCount::Act365F)
            .recovery_rate(0.4)
            .knots([(1.0, 0.03)])
            .hazard_calibration(recipe())
            .build()?;
        let market = Arc::new(
            MarketContext::new()
                .insert(disc)?
                .insert(cr_a)?
                .insert(cr_b)?,
        );
        let mut reg = crate::pricer::PricerRegistry::new();
        reg.replace(crate::instruments::pricing::GenericInstrumentPricer::<
            TwoCreditStub,
        >::discounting(InstrumentType::Cds));
        let mut ctx = MetricContext::new(
            Arc::new(TwoCreditStub::default()),
            market,
            as_of,
            Money::new(0.0, Currency::USD)?,
            MetricContext::default_config(),
        );
        ctx.set_pricer_dispatch(crate::pricer::PricingDispatch::registered(
            crate::pricer::ModelKey::Discounting,
            Arc::new(reg),
        ));
        ctx.set_recalibration_provider(Some(Arc::new(LinearSpreadProvider)));

        let total = super::GenericParallelCs01.calculate(&mut ctx)?;
        let a_key = MetricId::composite(&MetricId::Cs01, &["CR-A"]);
        let b_key = MetricId::composite(&MetricId::Cs01, &["CR-B"]);
        assert!((ctx.computed[&a_key] - (-2.0)).abs() < 1e-9);
        assert!((ctx.computed[&b_key] - (-5.0)).abs() < 1e-9);
        assert!((total - (-7.0)).abs() < 1e-9);
        Ok(())
    }
}
