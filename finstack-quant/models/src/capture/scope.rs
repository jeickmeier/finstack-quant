//! Scoped observation of an existing synchronous valuation. A price can call
//! arbitrary registry-selected engines. Nested and failed prices restore the
//! caller's scope, including during unwinding.

use super::{
    CaptureRequest, PathDataset, PathRequest, PricingCapture, PricingEvent, TreeDataset, TreeWindow,
};
use finstack_quant_core::{Error, Result};
use std::cell::RefCell;

type Sink = Box<dyn FnMut(PathDataset) -> Result<()>>;
struct Export {
    consumer: Option<Sink>,
    bound: bool,
    next: usize,
}

struct Scope {
    request: CaptureRequest,
    result: PricingCapture,
}
thread_local! {
    static ACTIVE: RefCell<Option<Scope>> = const {RefCell::new(None)};
    static SINK: RefCell<Option<Export>> = const {RefCell::new(None)};
}

struct Restore {
    parent: Option<Scope>,
    _consumer: Option<Binding>,
}
impl Restore {
    fn replace(next: Option<Scope>, consumer: Option<Binding>) -> Self {
        Self {
            parent: ACTIVE.replace(next),
            _consumer: consumer,
        }
    }
}
impl Drop for Restore {
    fn drop(&mut self) {
        ACTIVE.set(self.parent.take());
    }
}

/// Keep the outer consumer private during an independent valuation. On
/// leaving a preflight that consumed no chunks it is available to the kernel.
struct Binding(Option<Export>);
impl Drop for Binding {
    fn drop(&mut self) {
        if self.0.is_some() {
            SINK.set(self.0.take());
        } else {
            SINK.with_borrow_mut(|sink| {
                if let Some(export) = sink {
                    export.bound = false;
                }
            });
        }
    }
}

fn bind_consumer() -> Option<Binding> {
    SINK.with_borrow_mut(|sink| {
        let export = sink.as_mut()?;
        if export.bound {
            Some(Binding(sink.take()))
        } else {
            export.bound = true;
            Some(Binding(None))
        }
    })
}

/// Isolate an explicit direct Monte Carlo request from its caller.
/// Keep the guard on the pricing thread until the result has been produced.
/// A nested price streams only if it has a fresh consumer.
///
/// # Arguments
///
/// * `request` - Physical path selection supplied directly to the engine.
///   Pass `None` when the registry supplies the selection through its own
///   scope so the engine can publish to that price.
#[doc(hidden)]
#[must_use = "retain the guard for the entire direct price"]
pub fn enter_direct_price(request: Option<PathRequest>) -> Option<impl Drop> {
    request.map(|_| Restore::replace(None, bind_consumer()))
}

/// Execute one base price and return only its own observations. A missing
/// request masks an outer capture, as required for bumped valuations.
///
/// # Arguments
///
/// * `request` - Validated selections for the current base valuation.
/// * `price` - Synchronous price calculation, executed exactly once.
pub fn with_capture<T, E: From<Error>>(
    request: Option<&CaptureRequest>,
    price: impl FnOnce() -> std::result::Result<T, E>,
) -> std::result::Result<(T, Option<PricingCapture>), E> {
    let Some(request) = request else {
        return without_capture(price).map(|value| (value, None));
    };
    request.validate()?;
    // A consumer belongs to one price. Nested independent prices need their
    // own with_path_chunks call, while composite legs share this delivery.
    let _restore = Restore::replace(
        Some(Scope {
            request: request.clone(),
            result: PricingCapture::default(),
        }),
        bind_consumer(),
    );
    let value = price()?;
    let mut result = ACTIVE.take().map(|s| s.result).unwrap_or_default();
    if result.error.is_none() {
        // Some products settle at time zero without simulating or rolling
        // back. An aggregate decision is then the entire numerical result.
        let aggregate_only = !result.events.is_empty()
            && !has_dataset(&result)
            && request.paths.is_some() != request.tree.is_some();
        if !aggregate_only
            && request.paths.is_some()
            && result.paths.is_none()
            && result.streamed_paths == 0
        {
            result = PricingCapture::failed("the base price produced no Monte Carlo paths");
        } else if !aggregate_only && request.tree.is_some() && result.tree.is_none() {
            result = PricingCapture::failed(
                "the base price produced no lattice in the requested window",
            );
        } else if let Err(error) = result.validate() {
            result = PricingCapture::failed(error.to_string());
        }
    }
    Ok((value, Some(result)))
}

fn has_dataset(capture: &PricingCapture) -> bool {
    capture.paths.is_some() || capture.streamed_paths > 0 || capture.tree.is_some()
}

/// Price one component of a composite with its own mutable observations.
/// Only completed observations enter the parent, so a leg cannot annotate a
/// sibling's lattice. The requesting price checks completeness after all legs.
///
/// # Arguments
///
/// * `id` - Instrument ID of the leg, identifying the native, unscaled results.
///   Nested composites preserve the ID of the underlying pricing instrument.
/// * `price` - Synchronous leg valuation, including any inner composites.
pub fn with_capture_leg<T, E>(
    id: &str,
    price: impl FnOnce() -> std::result::Result<T, E>,
) -> std::result::Result<T, E> {
    let request = ACTIVE.with_borrow(|scope| {
        scope
            .as_ref()
            .filter(|s| s.result.error.is_none())
            .map(|s| s.request.clone())
    });
    let Some(request) = request else {
        return price();
    };
    let parent = Restore::replace(
        Some(Scope {
            request,
            result: PricingCapture::default(),
        }),
        None,
    );
    let value = price()?;
    let mut child = ACTIVE.take().map(|s| s.result).unwrap_or_default();
    drop(parent);
    if child.error.is_some() {
        publish(child);
    } else if has_dataset(&child) || !child.events.is_empty() {
        child.source.get_or_insert_with(|| id.to_owned());
        publish(child);
    }
    Ok(value)
}

/// Exclude an internal trial, scenario or risk calculation from outer diagnostics.
///
/// # Arguments
///
/// * `price` - Nested computation whose observations should be discarded.
pub fn without_capture<T>(price: impl FnOnce() -> T) -> T {
    let _restore = Restore::replace(None, None);
    let _sink = RestoreSink(SINK.take());
    price()
}

/// Get the physical path selection at the current pricing boundary.
pub fn path_request() -> Option<PathRequest> {
    ACTIVE.with_borrow(|a| {
        a.as_ref()
            .filter(|s| s.result.error.is_none())
            .and_then(|s| s.request.paths)
    })
}

/// Get the actual level window requested for this price.
pub fn tree_window() -> Option<TreeWindow> {
    ACTIVE.with_borrow(|a| {
        a.as_ref()
            .filter(|s| s.result.error.is_none())
            .and_then(|s| s.request.tree)
    })
}

/// Move an engine's observations to its requesting price. A second dataset
/// of the same kind cannot silently replace one already returned.
///
/// # Arguments
///
/// * `capture` - Finished observations or a diagnostic failure.
pub fn publish(capture: PricingCapture) {
    ACTIVE.with_borrow_mut(|current| {
        let Some(scope) = current else { return };
        let result = &mut scope.result;
        if result.error.is_some() {
            return;
        }
        if let Some(error) = capture.error {
            *result = PricingCapture::failed(error);
            return;
        }
        if result.source.is_some() && capture.source.is_some() && result.source != capture.source {
            // A final-day sibling can have a decision but no trajectories.
            // Only attach the observations of the instrument owning the data.
            match (has_dataset(result), has_dataset(&capture)) {
                (true, false) => {}
                (false, true) => *result = capture,
                _ => {
                    *result = PricingCapture::failed(
                        "multiple composite legs produced independent pricing observations",
                    )
                }
            }
            return;
        }
        if (capture.tree.is_some() && result.tree.is_some())
            || ((capture.paths.is_some() || capture.streamed_paths > 0)
                && (result.paths.is_some() || result.streamed_paths > 0))
        {
            *result = PricingCapture::failed(
                "multiple numerical valuations produced the same diagnostic kind",
            );
            return;
        }
        if capture.tree.is_some() {
            result.tree = capture.tree;
        }
        if capture.paths.is_some() {
            result.paths = capture.paths;
        }
        if capture.streamed_paths > 0 {
            result.streamed_paths = capture.streamed_paths;
        }
        if capture.source.is_some() {
            result.source = capture.source;
        }
        result.events.extend(capture.events);
    });
}

/// Attach a decision based on the entire valuation to the enclosing result.
/// This also works after the consumer has received the final path chunk.
///
/// # Arguments
///
/// * `event` - Decision in the instrument's units with actual exercise and
///   continuation amounts when both alternatives were evaluated.
pub fn publish_event(event: PricingEvent) {
    ACTIVE.with_borrow_mut(|current| {
        if let Some(scope) = current
            && scope.result.error.is_none()
            && (scope.request.tree.is_some() || scope.request.paths.is_some_and(|p| p.events))
        {
            scope.result.events.push(event);
        }
    });
}

/// Publish a finished rollback to the active price.
///
/// # Arguments
///
/// * `tree` - Complete visible levels with their corresponding edges.
pub fn publish_tree(tree: TreeDataset) {
    publish(PricingCapture {
        tree: Some(tree),
        ..Default::default()
    });
}

/// Annotate the last published lattice with valuation-specific metadata.
///
/// # Arguments
///
/// * `update` - Sets units, quantity or adjustments unavailable inside the kernel.
pub fn update_tree(update: impl FnOnce(&mut TreeDataset)) {
    ACTIVE.with_borrow_mut(|a| {
        if let Some(tree) = a.as_mut().and_then(|s| s.result.tree.as_mut()) {
            update(tree);
        }
    });
}

struct RestoreSink(Option<Export>);
impl Drop for RestoreSink {
    fn drop(&mut self) {
        SINK.set(self.0.take());
    }
}

/// Stream an explicit all-path request to a synchronous consumer on the
/// pricing thread. Chunks are provisional until the returned capture reports
/// the complete count. Consumers that write files should commit only then.
///
/// # Arguments
///
/// * `on_chunk` - Receives each owned, ordered block. An error stops export
///   and is reported separately from the price.
/// * `price` - One pricing call using an all-path request.
pub fn with_path_chunks<T>(
    on_chunk: impl FnMut(PathDataset) -> Result<()> + 'static,
    price: impl FnOnce() -> T,
) -> T {
    let _restore = RestoreSink(SINK.replace(Some(Export {
        consumer: Some(Box::new(on_chunk)),
        bound: false,
        next: 0,
    })));
    price()
}

/// Whether an ordered export consumer is installed on the pricing thread.
pub fn streaming() -> bool {
    SINK.with_borrow(Option::is_some)
}

pub(super) fn deliver(data: PathDataset) -> Result<()> {
    let mut sink = RestoreSink(SINK.take());
    let export = sink
        .0
        .as_mut()
        .ok_or_else(|| Error::Validation("path export must run on the requesting thread".into()))?;
    // Taking the consumer closes this export on any error or after the last
    // chunk. A second producer must never append a second run of path IDs.
    let mut consumer = export
        .consumer
        .take()
        .ok_or_else(|| Error::Validation("path export already completed or failed".into()))?;
    if data.chunk_start != Some(export.next) {
        return Err(Error::Validation(
            "path export chunks are out of order".into(),
        ));
    }
    export.next += data.paths.len();
    let more = export.next < data.num_paths_total;
    without_capture(|| consumer(data))?;
    if more {
        export.consumer = Some(consumer);
    }
    Ok(())
}
