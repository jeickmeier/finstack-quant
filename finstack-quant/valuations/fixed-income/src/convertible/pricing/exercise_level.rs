//! Kink-corrected exercise values of one convertible lattice level.
//!
//! Both convertible lattices decide conversion, issuer call and holder put
//! node by node. Each decision is a `max` or `min` of two values that cross
//! somewhere between two nodes, and where that crossing sits moves with the
//! share price, so the price ripples at the node spacing and a spot bump
//! reads lattice noise as gamma. [`corrected_values`] applies the zero-mean
//! correction of
//! [`kink_smoothing`](finstack_quant_models::trees::kink_smoothing) to the
//! exercise boundaries of the combined payoff.
//!
//! The nodes of a CRR level are uniformly spaced in log-spot, which is what
//! the correction requires.

use finstack_quant_models::trees::kink_smoothing::{smoothed_max, smoothed_min};

/// Exercise terms of one node, before any coupon due there.
#[derive(Debug, Clone, Copy)]
pub(super) struct NodeExercise {
    /// Value of holding the bond: the discounted continuation, or the cash
    /// redemption at maturity.
    pub(super) hold: f64,
    /// Conversion value, when the holder may convert here.
    pub(super) conversion: Option<f64>,
    /// Cash call price before the holder's conversion response, if callable.
    pub(super) call: Option<f64>,
    /// Probability that the call may be exercised here: `1.0` for an
    /// unconditional call, the soft-call trigger probability otherwise.
    pub(super) call_probability: f64,
    /// Put price, when the holder may put here.
    pub(super) put: Option<f64>,
}

/// Values of one level after conversion, call and put, kink-corrected.
///
/// The issuer can cap the debt but neither the conversion right nor the put. A
/// soft call mixes the callable and uncallable values, each resolved in full,
/// by the trigger probability. A decision applies over each run of adjacent nodes that carry it; a run boundary is a jump in the
/// contract terms (a conversion window or soft-call trigger), not a kink,
/// and is left alone.
///
/// # Arguments
///
/// * `nodes` - Exercise terms per node, ordered by share price.
pub(super) fn corrected_values(nodes: &[NodeExercise]) -> Vec<f64> {
    let hold: Vec<f64> = nodes.iter().map(|node| node.hold).collect();
    // min(max(H, P, X), max(K, P, X)) = max(min(H, K), P, X). Resolve the
    // cash bounds first: smoothing a superseded H/X crossing otherwise
    // leaves spurious sensitivity to the debt extinguished at exercise.
    let holder_response = |mut values: Vec<f64>, split_on_call_regime: bool| {
        if split_on_call_regime {
            let mut start = 0;
            while start < nodes.len() {
                let callable_regime = nodes[start].call.is_some();
                let mut end = start + 1;
                while end < nodes.len() && nodes[end].call.is_some() == callable_regime {
                    end += 1;
                }
                over_runs(
                    &mut values[start..end],
                    &nodes[start..end],
                    |node| node.put,
                    smoothed_max,
                );
                over_runs(
                    &mut values[start..end],
                    &nodes[start..end],
                    |node| node.conversion,
                    smoothed_max,
                );
                start = end;
            }
        } else {
            over_runs(&mut values, nodes, |node| node.put, smoothed_max);
            over_runs(&mut values, nodes, |node| node.conversion, smoothed_max);
        }
        values
    };
    let mut callable = hold.clone();
    over_runs(&mut callable, nodes, |node| node.call, smoothed_min);
    let mut values = holder_response(callable, true);
    if nodes
        .iter()
        .any(|n| n.call.is_some() && n.call_probability < 1.0)
    {
        let held = holder_response(hold, false);
        for ((value, held), node) in values.iter_mut().zip(held).zip(nodes) {
            *value = held + node.call_probability * (*value - held);
        }
    }
    values
}

/// Overwrite the total of every deciding node of a level with its
/// kink-corrected value plus the cash due at the level.
///
/// # Arguments
///
/// * `level` - Exercise terms per node, ordered by share price; `None` for a
///   node with no decision (its stored total is kept).
/// * `cash_due` - Coupon and principal paid at this level, added after the
///   exercise decision.
/// * `states` - Lattice state per node, in the same order as `level`.
/// * `total` - Accessor for the total value inside one node's state.
pub(super) fn apply_corrected_totals<S>(
    level: &[Option<NodeExercise>],
    cash_due: f64,
    states: &mut [S],
    total: impl Fn(&mut S) -> &mut f64,
) {
    // A node without a decision breaks the run on both sides of it.
    let mut start = 0;
    while start < level.len() {
        let run: Vec<NodeExercise> = level[start..].iter().map_while(|node| *node).collect();
        if run.is_empty() {
            start += 1;
            continue;
        }
        for (state, value) in states[start..].iter_mut().zip(corrected_values(&run)) {
            *total(state) = value + cash_due;
        }
        start += run.len();
    }
}

/// Apply `smooth` over each run of adjacent nodes for which `alternative`
/// is present.
fn over_runs(
    values: &mut [f64],
    nodes: &[NodeExercise],
    alternative: impl Fn(&NodeExercise) -> Option<f64>,
    smooth: fn(&mut [f64], &[f64]),
) {
    let mut start = 0;
    while start < nodes.len() {
        let run: Vec<f64> = nodes[start..].iter().map_while(&alternative).collect();
        if run.is_empty() {
            start += 1;
            continue;
        }
        let end = start + run.len();
        smooth(&mut values[start..end], &run);
        start = end;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(
        hold: f64,
        conversion: Option<f64>,
        call: Option<f64>,
        put: Option<f64>,
    ) -> NodeExercise {
        NodeExercise {
            hold,
            conversion,
            call,
            call_probability: 1.0,
            put,
        }
    }

    #[test]
    fn nodes_away_from_a_crossing_keep_the_plain_decision_bit_for_bit() {
        // The call caps continuation at every node. Neither the holder's
        // conversion response nor the put improves the cash call price.
        let nodes: Vec<NodeExercise> = [(120.0_f64, 90.0_f64), (130.0, 95.0), (141.5, 99.0)]
            .into_iter()
            .map(|(hold, conversion)| node(hold, Some(conversion), Some(110.0), Some(80.0)))
            .collect();
        for value in corrected_values(&nodes) {
            assert_eq!(value.to_bits(), 110.0_f64.to_bits());
        }

        // A node without a decision keeps its stored total and splits the level.
        let level = [Some(nodes[0]), None, Some(nodes[2])];
        let mut states = [(1.0, 0.0), (7.25, 0.0), (3.0, 0.0)];
        apply_corrected_totals(&level, 2.5, &mut states, |state| &mut state.0);
        assert_eq!(states, [(112.5, 0.0), (7.25, 0.0), (112.5, 0.0)]);
    }

    #[test]
    fn a_binding_cash_exit_removes_the_continuation_crossing() {
        // A call below the debt or a put above it leaves the same choice
        // as redemption at 100. Neither may cap conversion at 100.
        let spots = [85.0, 95.0, 105.0, 115.0];
        let redemption = spots.map(|x| node(100.0, Some(x), None, None));
        let called = spots.map(|x| node(108.0, Some(x), Some(100.0), None));
        let put = spots.map(|x| node(92.0, Some(x), None, Some(100.0)));
        assert_eq!(corrected_values(&called), corrected_values(&redemption));
        assert_eq!(corrected_values(&put), corrected_values(&redemption));
    }

    #[test]
    fn a_soft_call_resolves_the_put_before_mixing_by_trigger_probability() {
        let soft = |mut node: NodeExercise, probability: f64| {
            node.call_probability = probability;
            node
        };
        // The put above the debt leaves redemption at 100 whether or not the
        // nonbinding call can be exercised, and whatever the debt is worth.
        let spots = [85.0, 95.0, 105.0, 115.0];
        let redemption = corrected_values(&spots.map(|x| node(100.0, Some(x), None, None)));
        for probability in [0.0, 0.5, 1.0] {
            for hold in [90.0, 92.0, 94.0] {
                let nodes =
                    spots.map(|x| soft(node(hold, Some(x), Some(108.0), Some(100.0)), probability));
                assert_eq!(corrected_values(&nodes), redemption);
            }
        }
        // Away from any crossing: debt 120 called at 110, then the holder
        // putting at 100 in response to a call at 90.
        for (probability, called, put) in [
            (0.0, 120.0, 110.0),
            (0.25, 117.5, 107.5),
            (1.0, 110.0, 100.0),
        ] {
            let nodes =
                [80.0, 85.0].map(|x| soft(node(120.0, Some(x), Some(110.0), None), probability));
            assert_eq!(corrected_values(&nodes), [called; 2]);
            let nodes = [80.0, 85.0]
                .map(|x| soft(node(110.0, Some(x), Some(90.0), Some(100.0)), probability));
            assert_eq!(corrected_values(&nodes), [put; 2]);
        }
    }

    #[test]
    fn a_crossing_is_corrected_only_inside_a_run() {
        // Conversion crosses the hold value between nodes 1 and 2.
        let crossing = [
            node(100.0, Some(80.0), None, None),
            node(100.0, Some(95.0), None, None),
            node(100.0, Some(110.0), None, None),
            node(100.0, Some(125.0), None, None),
        ];
        let corrected = corrected_values(&crossing);
        let plain = [100.0_f64, 100.0, 110.0, 125.0];
        assert_eq!(corrected[0].to_bits(), plain[0].to_bits());
        assert_eq!(corrected[3].to_bits(), plain[3].to_bits());
        assert!((corrected[1] - plain[1]).abs() > 1e-6 || (corrected[2] - plain[2]).abs() > 1e-6);
        // The correction is bounded by a fraction of the node-to-node rise.
        for i in [1, 2] {
            assert!((corrected[i] - plain[i]).abs() < 15.0 / 8.0);
        }

        // The same values with conversion barred below node 2: the boundary
        // of the conversion window is not a kink.
        let windowed = [
            node(100.0, None, None, None),
            node(100.0, None, None, None),
            node(100.0, Some(110.0), None, None),
            node(100.0, Some(125.0), None, None),
        ];
        let corrected = corrected_values(&windowed);
        for (value, expected) in corrected.iter().zip(plain) {
            assert_eq!(value.to_bits(), expected.to_bits());
        }
    }
}
