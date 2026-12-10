//! Bounds-based smart alignment and nearest clear gaps, in millimetres.
#[derive(Debug, Clone, Copy)]
pub struct Guide {
    pub from: [f64; 2],
    pub to: [f64; 2],
    pub gap: bool,
}
pub fn correction(b: [f64; 4], others: &[[f64; 4]], tolerance: f64) -> [f64; 2] {
    let mut result = [0.0; 2];
    for axis in 0..2 {
        let mut best = tolerance;
        for o in others {
            for a in [b[axis], (b[axis] + b[axis + 2]) / 2.0, b[axis + 2]] {
                for c in [o[axis], (o[axis] + o[axis + 2]) / 2.0, o[axis + 2]] {
                    if (c - a).abs() < best {
                        best = (c - a).abs();
                        result[axis] = c - a;
                    }
                }
            }
        }
    }
    result
}
pub fn guides(b: [f64; 4], others: &[[f64; 4]], tolerance: f64) -> Vec<Guide> {
    let mut out = Vec::new();
    for axis in 0..2 {
        let cross = 1 - axis;
        let mut nearest: Option<(f64, Guide)> = None;
        for o in others {
            for a in [b[axis], (b[axis] + b[axis + 2]) / 2.0, b[axis + 2]] {
                for c in [o[axis], (o[axis] + o[axis + 2]) / 2.0, o[axis + 2]] {
                    if (a - c).abs() <= tolerance && out.len() < 12 {
                        let mut from = [0.0; 2];
                        let mut to = from;
                        from[axis] = a;
                        to[axis] = a;
                        from[cross] = b[cross].min(o[cross]);
                        to[cross] = b[cross + 2].max(o[cross + 2]);
                        out.push(Guide {
                            from,
                            to,
                            gap: false,
                        });
                    }
                }
            }
            if b[cross] <= o[cross + 2] && o[cross] <= b[cross + 2] {
                let ends = if b[axis + 2] < o[axis] {
                    Some((b[axis + 2], o[axis]))
                } else if o[axis + 2] < b[axis] {
                    Some((o[axis + 2], b[axis]))
                } else {
                    None
                };
                if let Some((a, c)) = ends {
                    let distance = c - a;
                    if nearest.is_none_or(|(d, _)| distance < d) {
                        let mut from = [0.0; 2];
                        let mut to = from;
                        from[axis] = a;
                        to[axis] = c;
                        from[cross] =
                            (b[cross].max(o[cross]) + b[cross + 2].min(o[cross + 2])) / 2.0;
                        to[cross] = from[cross];
                        nearest = Some((
                            distance,
                            Guide {
                                from,
                                to,
                                gap: true,
                            },
                        ));
                    }
                }
            }
        }
        if let Some((_, g)) = nearest {
            out.push(g);
        }
    }
    out
}
/// The line a constrained drag (Shift held) follows through its start point.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragAxis {
    Horizontal,
    Vertical,
    Diagonal,
    AntiDiagonal,
}

/// Shift while dragging: the drag offset is projected on the nearest of the horizontal, the vertical and the two
/// 45° diagonals, so the selection moves along a straight line from where it was picked up.
pub fn constrain(delta: [f64; 2]) -> ([f64; 2], DragAxis) {
    let (ax, ay) = (delta[0].abs(), delta[1].abs());
    // tan(22.5°): within it of an axis the drag is that axis, otherwise a diagonal
    let t = std::f64::consts::FRAC_PI_8.tan();
    if ay <= ax * t {
        return ([delta[0], 0.0], DragAxis::Horizontal);
    }
    if ax <= ay * t {
        return ([0.0, delta[1]], DragAxis::Vertical);
    }
    if delta[0].signum() == delta[1].signum() {
        let m = (delta[0] + delta[1]) / 2.0;
        ([m, m], DragAxis::Diagonal)
    } else {
        let m = (delta[0] - delta[1]) / 2.0;
        ([m, -m], DragAxis::AntiDiagonal)
    }
}

/// Shift while rotating: the angle rounded to whole steps (15° in the canvas).
pub fn snap_angle(deg: f64, step: f64) -> f64 {
    if step > 0.0 {
        (deg / step).round() * step
    } else {
        deg
    }
}

#[cfg(test)]
mod constrain_tests {
    use super::*;
    #[test]
    fn a_drag_follows_the_nearest_of_eight_directions() {
        assert_eq!(constrain([10.0, 3.0]), ([10.0, 0.0], DragAxis::Horizontal));
        assert_eq!(
            constrain([-10.0, 4.0]),
            ([-10.0, 0.0], DragAxis::Horizontal)
        );
        assert_eq!(constrain([2.0, -9.0]), ([0.0, -9.0], DragAxis::Vertical));
        assert_eq!(constrain([10.0, 8.0]), ([9.0, 9.0], DragAxis::Diagonal));
        assert_eq!(constrain([-6.0, -8.0]), ([-7.0, -7.0], DragAxis::Diagonal));
        assert_eq!(
            constrain([10.0, -8.0]),
            ([9.0, -9.0], DragAxis::AntiDiagonal)
        );
        assert_eq!(
            constrain([-8.0, 10.0]),
            ([-9.0, 9.0], DragAxis::AntiDiagonal)
        );
        assert_eq!(constrain([0.0, 0.0]).0, [0.0, 0.0]);
    }
    #[test]
    fn rotation_rounds_to_whole_steps() {
        assert_eq!(snap_angle(22.0, 15.0), 15.0);
        assert_eq!(snap_angle(23.0, 15.0), 30.0);
        assert_eq!(snap_angle(-52.0, 15.0), -45.0);
        assert_eq!(snap_angle(7.3, 0.0), 7.3);
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn aligns_axes_and_measures_only_clear_gaps() {
        let b = [0.0, 0.0, 10.0, 10.0];
        let o = [[20.2, 0.3, 30.2, 10.3]];
        assert_eq!(correction(b, &o, 0.5), [0.0, 0.3]);
        assert_eq!(correction(b, &o, 0.1), [0.0, 0.0]);
        let g = guides(b, &o, 0.01);
        let gap = g.iter().find(|g| g.gap).unwrap();
        assert!((gap.to[0] - gap.from[0] - 10.2).abs() < 1e-9);
        assert!(guides(b, &[[1.0, 1.0, 9.0, 9.0]], 0.01)
            .iter()
            .all(|g| !g.gap));
    }
}
