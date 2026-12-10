//! Read-only direction cues derived from actual cutting moves, never from guessed contour winding.
use crate::toolpath::Move;
use std::collections::BTreeMap;
#[derive(Debug, Clone)]
pub struct Cue {
    pub op: usize,
    pub point: [f64; 2],
    pub direction: [f64; 2],
    pub start: bool,
}
pub fn cues(moves: &[Move], spacing: f64, limit: usize) -> Vec<Cue> {
    if limit == 0 {
        return vec![];
    }
    let spacing = if spacing.is_finite() {
        spacing.max(0.01)
    } else {
        20.0
    };
    let mut passes = BTreeMap::new();
    for m in moves
        .iter()
        .filter(|m| m.cut && (m.to[0] - m.from[0]).hypot(m.to[1] - m.from[1]) > 1e-9)
    {
        passes
            .entry(m.op)
            .and_modify(|p: &mut usize| *p = (*p).min(m.pass))
            .or_insert(m.pass);
    }
    let mut progress: BTreeMap<usize, (f64, usize)> = BTreeMap::new();
    let mut out = Vec::new();
    for m in moves {
        if !m.cut || passes.get(&m.op) != Some(&m.pass) {
            continue;
        }
        let dx = m.to[0] - m.from[0];
        let dy = m.to[1] - m.from[1];
        let length = dx.hypot(dy);
        if length < 1e-9 {
            continue;
        }
        let state = progress.entry(m.op).or_default();
        if state.1 >= limit {
            continue;
        }
        let direction = [dx / length, dy / length];
        if state.1 == 0 {
            out.push(Cue {
                op: m.op,
                point: [m.from[0], m.from[1]],
                direction,
                start: true,
            });
            state.1 += 1;
        }
        let mut at = spacing - state.0;
        while at <= length && state.1 < limit {
            out.push(Cue {
                op: m.op,
                point: [m.from[0] + direction[0] * at, m.from[1] + direction[1] * at],
                direction,
                start: false,
            });
            state.1 += 1;
            at += spacing;
        }
        state.0 = (state.0 + length) % spacing;
    }
    out
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cues_follow_real_motion_and_are_bounded_per_operation() {
        let p = crate::load_project(include_str!(
            "../tests/data/two_ops_toolchange.project.json"
        ))
        .unwrap();
        let out = crate::generate(&p.data, crate::Units::Metric).unwrap();
        let c = cues(&out.moves, 10.0, 8);
        for op in 0..2 {
            let mine: Vec<_> = c.iter().filter(|c| c.op == op).collect();
            assert!(!mine.is_empty() && mine.len() <= 8);
            assert_eq!(mine.iter().filter(|c| c.start).count(), 1);
            let first = out
                .moves
                .iter()
                .find(|m| {
                    m.op == op && m.cut && (m.to[0] - m.from[0]).hypot(m.to[1] - m.from[1]) > 1e-9
                })
                .unwrap();
            assert_eq!(mine[0].point, [first.from[0], first.from[1]]);
            assert!(
                (mine[0].direction[0] * (first.to[0] - first.from[0])
                    + mine[0].direction[1] * (first.to[1] - first.from[1]))
                    > 0.0
            );
        }
        assert!(cues(&out.moves, 10.0, 0).is_empty());
    }
}
