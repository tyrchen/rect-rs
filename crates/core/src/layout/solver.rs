//! Two-pass layout solver computing exact pixel-snapped target frames from [`LayoutNode`] IR.

use crate::{
    error::{RectError, Result},
    layout::ir::{Direction, LayoutChild, LayoutNode, SizeSpec, WindowSelector},
    model::Rect,
};

/// A solved window placement target produced by [`solve_layout`].
#[derive(Debug, Clone, PartialEq)]
pub struct SolvedSlot {
    /// Original leaf window selector.
    pub selector: WindowSelector,
    /// Zero-based leaf slot ordinal matching the traversal order of the pruned/resolved IR.
    pub leaf_index: usize,
    /// Computed target rectangle in AX coordinates.
    pub frame: Rect,
}

/// Transform a layout tree according to missing-window availability.
///
/// - When `reflow == false` (`keep-slot`): missing window leaves become [`LayoutNode::Empty`],
///   preserving exact slot positions and proportions for the remaining windows.
/// - When `reflow == true` (`reflow`): missing window leaves are pruned from split containers, and
///   containers that become empty are collapsed upward.
#[must_use]
pub fn apply_missing_mask(
    node: &LayoutNode,
    present_flags: &[bool],
    reflow: bool,
) -> Option<LayoutNode> {
    let mut cursor = 0usize;
    apply_missing_mask_inner(node, present_flags, reflow, &mut cursor)
}

fn apply_missing_mask_inner(
    node: &LayoutNode,
    present_flags: &[bool],
    reflow: bool,
    cursor: &mut usize,
) -> Option<LayoutNode> {
    match node {
        LayoutNode::Window(sel) => {
            let is_present = present_flags.get(*cursor).copied().unwrap_or(false);
            *cursor += 1;
            if is_present {
                Some(LayoutNode::Window(sel.clone()))
            } else if reflow {
                None
            } else {
                Some(LayoutNode::Empty)
            }
        }
        LayoutNode::Empty => Some(LayoutNode::Empty),
        LayoutNode::Split {
            direction,
            gap,
            children,
        } => {
            let mut kept = Vec::with_capacity(children.len());
            for child in children {
                if let Some(next_node) =
                    apply_missing_mask_inner(&child.node, present_flags, reflow, cursor)
                {
                    kept.push(LayoutChild::new(child.size, next_node));
                }
            }
            if kept.is_empty() {
                None
            } else {
                Some(LayoutNode::Split {
                    direction: *direction,
                    gap: *gap,
                    children: kept,
                })
            }
        }
    }
}

/// Solve a [`LayoutNode`] inside `visible_frame` with outer `padding` and default inner `gap`.
///
/// Uses the Two-Pass Allocation algorithm from RFC-63:
/// 1. Deduct outer padding and `(n - 1) * gap` to obtain usable length along the split axis.
/// 2. Pass 1: allocate all [`SizeSpec::FixedPx`] and [`SizeSpec::Percent`] children.
/// 3. Pass 2: distribute remaining length across [`SizeSpec::Weight`] and [`SizeSpec::Auto`] (`w =
///    1.0`).
/// 4. Round cumulative floating-point boundaries so adjacent tiles stay flush without 1px drift.
pub fn solve_layout(
    node: &LayoutNode,
    visible_frame: Rect,
    padding: f64,
    default_gap: f64,
) -> Result<Vec<SolvedSlot>> {
    if !padding.is_finite() || padding < 0.0 {
        return Err(RectError::InvalidLayout(format!(
            "padding must be finite and >= 0, got {padding}"
        )));
    }
    if !default_gap.is_finite() || default_gap < 0.0 {
        return Err(RectError::InvalidLayout(format!(
            "gap must be finite and >= 0, got {default_gap}"
        )));
    }

    node.validate()?;
    let container = visible_frame.inset(padding);
    let mut slots = Vec::new();
    let mut leaf_counter = 0usize;
    solve_node(node, container, default_gap, &mut slots, &mut leaf_counter)?;
    Ok(slots)
}

fn solve_node(
    node: &LayoutNode,
    bounds: Rect,
    default_gap: f64,
    out: &mut Vec<SolvedSlot>,
    leaf_counter: &mut usize,
) -> Result<()> {
    match node {
        LayoutNode::Empty => Ok(()),
        LayoutNode::Window(selector) => {
            let snapped = Rect::new(
                bounds.x.round(),
                bounds.y.round(),
                bounds.width.round().max(1.0),
                bounds.height.round().max(1.0),
            );
            let leaf_index = *leaf_counter;
            *leaf_counter += 1;
            out.push(SolvedSlot {
                selector: selector.clone(),
                leaf_index,
                frame: snapped,
            });
            Ok(())
        }
        LayoutNode::Split {
            direction,
            gap,
            children,
        } => {
            let effective_gap = gap.unwrap_or(default_gap);
            let n = children.len();
            let total_axis = match direction {
                Direction::Row => bounds.width,
                Direction::Col => bounds.height,
            };
            let total_gaps = effective_gap * (n.saturating_sub(1) as f64);
            let usable = (total_axis - total_gaps).max(0.0);

            let raw_lengths = allocate_axis(children, usable)?;
            let axis_origin = match direction {
                Direction::Row => bounds.x,
                Direction::Col => bounds.y,
            };

            let mut cursor = axis_origin;
            for (idx, (child, &raw_len)) in children.iter().zip(raw_lengths.iter()).enumerate() {
                let start = cursor.round();
                let next_edge = cursor + raw_len;
                let end = if idx + 1 == n && (next_edge - (axis_origin + total_axis)).abs() <= 1.0 {
                    (axis_origin + total_axis).round()
                } else {
                    next_edge.round()
                };
                let len = (end - start).max(0.0);

                let child_bounds = match direction {
                    Direction::Row => Rect::new(start, bounds.y, len, bounds.height),
                    Direction::Col => Rect::new(bounds.x, start, bounds.width, len),
                };

                solve_node(&child.node, child_bounds, default_gap, out, leaf_counter)?;
                cursor = next_edge + effective_gap;
            }
            Ok(())
        }
    }
}

fn allocate_axis(children: &[LayoutChild], usable: f64) -> Result<Vec<f64>> {
    const EPSILON: f64 = 1e-4;

    let mut lengths = vec![0.0_f64; children.len()];
    let mut percent_sum = 0.0_f64;
    let mut pass1_sum = 0.0_f64;
    let mut total_weight = 0.0_f64;

    // Pass 1: FixedPx and Percent
    for (idx, child) in children.iter().enumerate() {
        match child.size {
            SizeSpec::Percent(pct) => {
                percent_sum += pct;
                let len = usable * (pct / 100.0);
                lengths[idx] = len;
                pass1_sum += len;
            }
            SizeSpec::FixedPx(px) => {
                lengths[idx] = px;
                pass1_sum += px;
            }
            SizeSpec::Weight(w) => {
                total_weight += w;
            }
            SizeSpec::Auto => {
                total_weight += 1.0;
            }
        }
    }

    if percent_sum > 100.0 + EPSILON {
        return Err(RectError::InvalidLayout(format!(
            "percentage sizes sum to {percent_sum:.2}%, exceeding 100%"
        )));
    }
    if pass1_sum > usable + EPSILON {
        return Err(RectError::InvalidLayout(format!(
            "fixed and percentage sizes require {pass1_sum:.1}pt, exceeding usable axis length \
             {usable:.1}pt"
        )));
    }

    // Pass 2: Distribute remaining space across Weight and Auto items
    let remaining = (usable - pass1_sum).max(0.0);
    if total_weight > 0.0 {
        for (idx, child) in children.iter().enumerate() {
            match child.size {
                SizeSpec::Weight(w) => {
                    lengths[idx] = remaining * (w / total_weight);
                }
                SizeSpec::Auto => {
                    lengths[idx] = remaining * (1.0 / total_weight);
                }
                SizeSpec::Percent(_) | SizeSpec::FixedPx(_) => {}
            }
        }
    }

    Ok(lengths)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::parser::{parse_columns, parse_dsl};

    #[test]
    fn test_should_split_three_equal_columns_without_rounding_drift() {
        // 1000px width, 0 padding, 0 gap -> 333, 334, 333 (sums to exact 1000)
        let ir = parse_columns(&["chrome".into(), "ghostty".into(), "axon".into()]).unwrap();
        let screen = Rect::new(0.0, 25.0, 1000.0, 900.0);
        let slots = solve_layout(&ir, screen, 0.0, 0.0).unwrap();
        assert_eq!(slots.len(), 3);
        assert_eq!(slots[0].frame, Rect::new(0.0, 25.0, 333.0, 900.0));
        assert_eq!(slots[1].frame, Rect::new(333.0, 25.0, 334.0, 900.0));
        assert_eq!(slots[2].frame, Rect::new(667.0, 25.0, 333.0, 900.0));
        assert_eq!(slots[2].frame.right(), 1000.0);
    }

    #[test]
    fn test_should_solve_mixed_percent_and_auto_with_padding_and_gap() {
        // visible: 1600x900, padding=8 -> container width 1584, 2 gaps of 8 -> usable 1568
        // ghostty=50% (784), chrome=auto (392), safari=auto (392)
        let ir = parse_columns(&["chrome".into(), "ghostty:50%".into(), "safari".into()]).unwrap();
        let screen = Rect::new(0.0, 25.0, 1600.0, 900.0);
        let slots = solve_layout(&ir, screen, 8.0, 8.0).unwrap();

        assert_eq!(slots.len(), 3);
        assert_eq!(slots[0].frame, Rect::new(8.0, 33.0, 392.0, 884.0));
        assert_eq!(slots[1].frame, Rect::new(408.0, 33.0, 784.0, 884.0));
        assert_eq!(slots[2].frame, Rect::new(1200.0, 33.0, 392.0, 884.0));
        assert_eq!(slots[2].frame.right(), 1592.0);
    }

    #[test]
    fn test_should_preserve_empty_placeholder_space() {
        // `_ ghostty:60% _` on 1000px, no gap/padding -> x=200, w=600
        let ir = parse_columns(&["_".into(), "ghostty:60%".into(), "_".into()]).unwrap();
        let screen = Rect::new(0.0, 0.0, 1000.0, 800.0);
        let slots = solve_layout(&ir, screen, 0.0, 0.0).unwrap();
        assert_eq!(slots.len(), 1);
        assert_eq!(slots[0].frame, Rect::new(200.0, 0.0, 600.0, 800.0));
    }

    #[test]
    fn test_should_solve_2d_nested_layout() {
        let ir = parse_dsl("ghostty:60% | (chrome / safari)").unwrap();
        let screen = Rect::new(0.0, 0.0, 1010.0, 810.0);
        let slots = solve_layout(&ir, screen, 0.0, 10.0).unwrap();
        assert_eq!(slots.len(), 3);
        // Horizontal usable = 1000 -> ghostty 600, right col 400 at x=610
        assert_eq!(slots[0].frame, Rect::new(0.0, 0.0, 600.0, 810.0));
        // Vertical usable = 800 -> chrome 400 at y=0, safari 400 at y=410
        assert_eq!(slots[1].frame, Rect::new(610.0, 0.0, 400.0, 400.0));
        assert_eq!(slots[2].frame, Rect::new(610.0, 410.0, 400.0, 400.0));
    }

    #[test]
    fn test_should_handle_keep_slot_and_reflow_missing_masks() {
        let ir = parse_columns(&["chrome".into(), "ghostty:50%".into(), "safari".into()]).unwrap();
        let screen = Rect::new(0.0, 0.0, 1000.0, 800.0);

        // safari missing, keep-slot -> chrome stays 250, ghostty stays 500
        let keep = apply_missing_mask(&ir, &[true, true, false], false).unwrap();
        let keep_slots = solve_layout(&keep, screen, 0.0, 0.0).unwrap();
        assert_eq!(keep_slots.len(), 2);
        assert_eq!(keep_slots[0].frame.width, 250.0);
        assert_eq!(keep_slots[1].frame.width, 500.0);

        // safari missing, reflow -> ghostty gets 50% (500), chrome expands to remaining 500
        let reflow = apply_missing_mask(&ir, &[true, true, false], true).unwrap();
        let reflow_slots = solve_layout(&reflow, screen, 0.0, 0.0).unwrap();
        assert_eq!(reflow_slots.len(), 2);
        assert_eq!(reflow_slots[0].frame, Rect::new(0.0, 0.0, 500.0, 800.0));
        assert_eq!(reflow_slots[1].frame, Rect::new(500.0, 0.0, 500.0, 800.0));
    }

    #[test]
    fn test_should_reject_percent_sum_over_100() {
        let ir = parse_columns(&["chrome:60%".into(), "ghostty:50%".into()]).unwrap();
        let err = solve_layout(&ir, Rect::new(0.0, 0.0, 1000.0, 800.0), 0.0, 0.0).unwrap_err();
        assert!(matches!(err, RectError::InvalidLayout(_)));
    }
}
