//! Merged piecewise-linear functions for exact continuous curve adjustments.

use crate::market_data::bumps::BumpType;
use crate::math::interp::exact_f64_eq;
use crate::math::summation::NeumaierAccumulator;

/// A flat function representation: repeated shocks merge on a breakpoint union
/// rather than forming a recursively nested transformation history.
#[derive(Clone, Debug, Default, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub(crate) struct PiecewiseLinearAdjustment {
    /// Constant value before the first breakpoint.
    initial_value: f64,
    /// Sorted, merged linear segments.
    segments: Vec<Segment>,
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "json-schema", derive(schemars::JsonSchema))]
#[cfg_attr(feature = "json-schema", schemars(rename = "CurveAdjustmentSegment"))]
#[serde(deny_unknown_fields)]
struct Segment {
    /// Segment origin in the source curve's time coordinates.
    start: f64,
    /// Right-hand function value at the segment origin.
    value: f64,
    /// Function slope on this segment.
    slope: f64,
}

impl PiecewiseLinearAdjustment {
    pub(crate) fn is_zero(&self) -> bool {
        self.segments.is_empty() && exact_f64_eq(self.initial_value, 0.0)
    }

    fn coefficients(&self, x: f64) -> (f64, f64) {
        let index = self.segments.partition_point(|segment| segment.start <= x);
        if index == 0 {
            (self.initial_value, 0.0)
        } else {
            let segment = &self.segments[index - 1];
            (
                segment.value + segment.slope * (x - segment.start),
                segment.slope,
            )
        }
    }

    /// Right-hand limit of the adjustment function at `x`.
    #[inline]
    pub(crate) fn value_right(&self, x: f64) -> f64 {
        self.coefficients(x).0
    }

    /// Left-hand limit of the adjustment function at `x`.
    #[inline]
    pub(crate) fn value_left(&self, x: f64) -> f64 {
        let index = self.segments.partition_point(|segment| segment.start < x);
        if index == 0 {
            self.initial_value
        } else {
            let segment = &self.segments[index - 1];
            segment.value + segment.slope * (x - segment.start)
        }
    }

    /// Breakpoint coordinates in source-clock years.
    #[inline]
    pub(crate) fn breakpoints(&self) -> impl Iterator<Item = f64> + '_ {
        self.segments.iter().map(|segment| segment.start)
    }

    /// Slope on the unbounded right tail beyond the last breakpoint.
    #[inline]
    pub(crate) fn tail_slope(&self) -> f64 {
        self.segments.last().map_or(0.0, |segment| segment.slope)
    }

    pub(crate) fn value_with_left_interior(&self, x: f64, source_first_knot: f64) -> f64 {
        let index = if x <= source_first_knot {
            self.segments.partition_point(|segment| segment.start <= x)
        } else {
            self.segments.partition_point(|segment| segment.start < x)
        };
        if index == 0 {
            self.initial_value
        } else {
            let segment = &self.segments[index - 1];
            segment.value + segment.slope * (x - segment.start)
        }
    }

    pub(crate) fn checked_integral(&self, from: f64, to: f64) -> crate::Result<f64> {
        let total = self.integral(from, to);
        if !total.is_finite() {
            return Err(crate::Error::Validation(format!(
                "curve adjustment integral over [{from}, {to}] is non-finite: {total}"
            )));
        }
        Ok(total)
    }

    #[inline]
    pub(crate) fn integral(&self, from: f64, to: f64) -> f64 {
        if from.total_cmp(&to).is_eq() {
            return 0.0;
        }
        if self.segments.is_empty() {
            return (to - from) * self.initial_value;
        }
        if to < from {
            return -self.integral(to, from);
        }
        let first = self
            .segments
            .partition_point(|segment| segment.start <= from);
        let (mut value, mut slope) = if first == 0 {
            (self.initial_value, 0.0)
        } else {
            let segment = &self.segments[first - 1];
            (
                segment.value + segment.slope * (from - segment.start),
                segment.slope,
            )
        };
        if self.segments.get(first).is_none_or(|seg| seg.start >= to) {
            let width = to - from;
            return width * (value + 0.5 * slope * width);
        }
        let mut sum = NeumaierAccumulator::new();
        let mut fallback = false;
        let mut raw = 0.0_f64;
        let mut current = from;
        for segment in &self.segments[first..] {
            if segment.start >= to {
                break;
            }
            let width = segment.start - current;
            let term = width * (value + 0.5 * slope * width);
            raw += term;
            if !fallback && sum.add(term).is_err() {
                fallback = true;
            }
            current = segment.start;
            value = segment.value;
            slope = segment.slope;
        }
        let width = to - current;
        let term = width * (value + 0.5 * slope * width);
        raw += term;
        if !fallback && sum.add(term).is_err() {
            fallback = true;
        }
        if fallback {
            raw
        } else {
            sum.get_total().unwrap_or(raw)
        }
    }

    fn add_constant(&mut self, value: f64) -> crate::Result<()> {
        self.initial_value += value;
        for segment in &mut self.segments {
            segment.value += value;
        }
        self.validate()
    }

    /// Add `rate` times the bump shape `w(t)` as a continuous-zero shock,
    /// in coordinates relative to `offset`.
    pub(crate) fn add_bump(
        &mut self,
        offset: f64,
        rate: f64,
        shape: BumpType,
    ) -> crate::Result<()> {
        // Function value where the shape is flat at one.
        let flat = -rate;
        let BumpType::TriangularKeyRate {
            prev_bucket: prev,
            target_bucket: target,
            next_bucket: next,
        } = shape
        else {
            return self.add_constant(flat);
        };
        let coefficients = |x: f64| {
            let t = x - offset;
            if let Some(p) = prev {
                if x < offset + p {
                    return (0.0, 0.0);
                }
                if x < offset + target {
                    let coefficient = -rate / (target - p);
                    return (coefficient * (2.0 * t - p), 2.0 * coefficient);
                }
            } else if x < offset + target {
                return (flat, 0.0);
            }
            if let Some(n) = next {
                if x < offset + n {
                    let coefficient = rate / (n - target);
                    (coefficient * (2.0 * t - n), 2.0 * coefficient)
                } else {
                    (0.0, 0.0)
                }
            } else {
                (flat, 0.0)
            }
        };
        self.merge(
            if prev.is_none() { flat } else { 0.0 },
            prev.into_iter()
                .chain([target])
                .chain(next)
                .map(|t| offset + t),
            coefficients,
        )
    }

    /// Add `shift * w(u - offset)` as a continuous piecewise-linear intensity
    /// overlay on `u >= offset` (leaving expired history `u < offset` untouched).
    pub(crate) fn add_intensity_bump(
        &mut self,
        offset: f64,
        shift: f64,
        shape: BumpType,
    ) -> crate::Result<()> {
        match shape {
            BumpType::Parallel => {
                if exact_f64_eq(offset, 0.0) {
                    return self.add_constant(shift);
                }
                self.merge(0.0, [offset].into_iter(), |x| {
                    if x < offset { (0.0, 0.0) } else { (shift, 0.0) }
                })
            }
            BumpType::TriangularKeyRate {
                prev_bucket: prev,
                target_bucket: target,
                next_bucket: next,
            } => {
                let initial = if prev.is_none() && exact_f64_eq(offset, 0.0) {
                    shift
                } else {
                    0.0
                };
                let offset_break = (prev.is_none() && offset > 0.0).then_some(offset);
                let coefficients = |x: f64| {
                    if x < offset {
                        return (0.0, 0.0);
                    }
                    let t = x - offset;
                    if let Some(p) = prev {
                        if x < offset + p {
                            return (0.0, 0.0);
                        }
                        if x < offset + target {
                            let slope = shift / (target - p);
                            return (slope * (t - p), slope);
                        }
                    } else if x < offset + target {
                        return (shift, 0.0);
                    }
                    if let Some(n) = next {
                        if x < offset + n {
                            let slope = -shift / (n - target);
                            (shift + slope * (t - target), slope)
                        } else {
                            (0.0, 0.0)
                        }
                    } else {
                        (shift, 0.0)
                    }
                };
                self.merge(
                    initial,
                    offset_break
                        .into_iter()
                        .chain(prev.map(|t| offset + t))
                        .chain([offset + target])
                        .chain(next.map(|t| offset + t)),
                    coefficients,
                )
            }
        }
    }

    fn merge(
        &mut self,
        initial: f64,
        extra: impl Iterator<Item = f64>,
        coefficients: impl Fn(f64) -> (f64, f64),
    ) -> crate::Result<()> {
        let mut breakpoints: Vec<f64> = self.segments.iter().map(|segment| segment.start).collect();
        breakpoints.extend(extra);
        if breakpoints.iter().any(|time| !time.is_finite()) {
            return Err(crate::Error::Validation(
                "adjustment breakpoints must be finite".to_string(),
            ));
        }
        breakpoints.sort_by(f64::total_cmp);
        breakpoints.dedup();
        let initial_value = self.initial_value + initial;
        let mut segments: Vec<Segment> = Vec::with_capacity(breakpoints.len());
        for start in breakpoints {
            let (old_value, old_slope) = self.coefficients(start);
            let (added_value, added_slope) = coefficients(start);
            let value = old_value + added_value;
            let slope = old_slope + added_slope;
            let (previous_value, previous_slope) =
                segments.last().map_or((initial_value, 0.0), |previous| {
                    (
                        previous.value + previous.slope * (start - previous.start),
                        previous.slope,
                    )
                });
            if !value.total_cmp(&previous_value).is_eq()
                || !slope.total_cmp(&previous_slope).is_eq()
            {
                segments.push(Segment {
                    start,
                    value,
                    slope,
                });
            }
        }
        self.initial_value = initial_value;
        self.segments = segments;
        self.validate()
    }

    pub(crate) fn validate(&self) -> crate::Result<()> {
        if !self.initial_value.is_finite()
            || self.segments.iter().any(|segment| {
                !segment.start.is_finite()
                    || !segment.value.is_finite()
                    || !segment.slope.is_finite()
            })
            || self
                .segments
                .windows(2)
                .any(|pair| pair[0].start >= pair[1].start)
        {
            return Err(crate::Error::Validation(
                "invalid piecewise-linear curve adjustment".into(),
            ));
        }
        Ok(())
    }
}
