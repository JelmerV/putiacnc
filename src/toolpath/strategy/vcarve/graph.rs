//! Preserved medial-axis graph seam, depth-restricted roughing subgraphs, and
//! topology-aware traversal optimization (Phase 3).
//!
//! Private seam aligned with `docs/devlog/toolpath-architecture-followup/spec.md` R2:
//! retains finite nodes, sampled edges, clearances, target depths and required-vs-transit
//! roles from `medial.rs` so depth roughing and route optimization operate directly on
//! graph connectivity instead of DFS-flattened polylines.
use super::depth::{rough_depth, split_at_thresholds};
use super::medial::{Boundary, CutPath};
use super::route::{estimate_items_time, PathRole, VPath};
use crate::model::{Machine, Tool};
use crate::toolpath::oppath::{Cancel, GenError, MoveKind, PathBuilder};
use crate::toolpath::ToolGeo;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

const EPS: f64 = 1e-6;
const MAX_CYCLIC_ODD_NODES: usize = 64;
const MAX_EXACT_DP_ODD_NODES: usize = 14;

/// One sampled point along a medial-axis edge.
#[derive(Clone, Copy, Debug)]
pub(super) struct AxisSample {
    pub(super) xy_mm: [f64; 2],
    /// Conservative inscribed disk radius after `MARGIN` (finite, `>= 0.0`).
    pub(super) clearance_mm: f64,
}

/// Graph node in stock coordinates (mm).
#[derive(Clone, Copy, Debug)]
pub(super) struct AxisNode {
    pub(super) xy_mm: [f64; 2],
}

/// One undirected medial-axis edge connecting `nodes[from]` and `nodes[to]`.
#[derive(Clone, Debug)]
pub(super) struct AxisEdge {
    pub(super) from: usize,
    pub(super) to: usize,
    /// Polyline samples ordered from `nodes[from]` to `nodes[to]` (`len >= 2`).
    pub(super) samples: Vec<AxisSample>,
    /// Positive target cutting depth (mm) at each sample (`depths_mm.len() == samples.len()`).
    pub(super) depths_mm: Vec<f64>,
    /// True if this edge must be covered by the cut; false for optional transit-only edges.
    pub(super) required_finish: bool,
}

impl AxisEdge {
    /// 3D polyline length of this edge (mm).
    pub(super) fn length_3d(&self) -> f64 {
        let mut total = 0.0;
        for i in 1..self.samples.len() {
            let dx = self.samples[i].xy_mm[0] - self.samples[i - 1].xy_mm[0];
            let dy = self.samples[i].xy_mm[1] - self.samples[i - 1].xy_mm[1];
            let dz = self.depths_mm[i] - self.depths_mm[i - 1];
            total += dx.hypot(dy).hypot(dz);
        }
        total
    }

    pub(super) fn max_depth(&self) -> f64 {
        self.depths_mm.iter().copied().fold(0.0_f64, f64::max)
    }

    fn to_cut_path(&self) -> CutPath {
        self.samples
            .iter()
            .zip(&self.depths_mm)
            .map(|(s, &d)| [s.xy_mm[0], s.xy_mm[1], -d])
            .collect()
    }

    fn append_to_route(&self, route: &mut CutPath, reversed: bool) {
        let skip = usize::from(!route.is_empty());
        if reversed {
            route.extend(
                self.samples
                    .iter()
                    .zip(&self.depths_mm)
                    .rev()
                    .skip(skip)
                    .map(|(s, &d)| [s.xy_mm[0], s.xy_mm[1], -d]),
            );
        } else {
            route.extend(
                self.samples
                    .iter()
                    .zip(&self.depths_mm)
                    .skip(skip)
                    .map(|(s, &d)| [s.xy_mm[0], s.xy_mm[1], -d]),
            );
        }
    }

    fn bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.samples.len() * std::mem::size_of::<AxisSample>()
            + self.depths_mm.len() * std::mem::size_of::<f64>()
    }
}

/// Validated medial-axis graph for one connected design region.
#[derive(Clone, Debug)]
pub(super) struct MedialGraph {
    pub(super) nodes: Vec<AxisNode>,
    pub(super) edges: Vec<AxisEdge>,
}

impl MedialGraph {
    /// Downstream safety/integrity check: verifies finite coordinates, non-negative clearances
    /// and depths, valid node indices, and endpoint alignment.
    pub(super) fn validate(&self) -> bool {
        if self.nodes.iter().any(|n| !n.xy_mm[0].is_finite() || !n.xy_mm[1].is_finite()) {
            return false;
        }
        for e in &self.edges {
            if e.from >= self.nodes.len() || e.to >= self.nodes.len() {
                return false;
            }
            if e.samples.len() < 2 || e.samples.len() != e.depths_mm.len() {
                return false;
            }
            if e.samples.iter().any(|s| {
                !s.xy_mm[0].is_finite()
                    || !s.xy_mm[1].is_finite()
                    || !s.clearance_mm.is_finite()
                    || s.clearance_mm < -1e-9
            }) {
                return false;
            }
            if e.depths_mm.iter().any(|&d| !d.is_finite() || d < -1e-9) {
                return false;
            }
            let a = self.nodes[e.from].xy_mm;
            let b = self.nodes[e.to].xy_mm;
            let first = e.samples[0].xy_mm;
            let last = e.samples.last().unwrap().xy_mm;
            if (a[0] - first[0]).hypot(a[1] - first[1]) > 1e-3
                || (b[0] - last[0]).hypot(b[1] - last[1]) > 1e-3
            {
                return false;
            }
        }
        true
    }

    pub(super) fn max_depth(&self) -> f64 {
        self.edges
            .iter()
            .filter(|e| e.required_finish)
            .map(AxisEdge::max_depth)
            .fold(0.0_f64, f64::max)
    }

    pub(super) fn bytes(&self) -> usize {
        std::mem::size_of::<Self>()
            + self.nodes.len() * std::mem::size_of::<AxisNode>()
            + self.edges.iter().map(AxisEdge::bytes).sum::<usize>()
    }

    /// Construct the depth-restricted roughing subgraph for roughing `level >= 1` (`threshold = level * P`),
    /// splitting edges at exact `k * P` crossings, retaining active component connectivity, and
    /// revalidating every split subsegment against `boundary.permits_cone` and same-centerline axial
    /// stepdown proof. Returns `None` if any safety proof fails (triggering conservative fallback).
    pub(super) fn roughing_subgraph(
        &self,
        level: usize,
        pass_depth: f64,
        boundary: &Boundary,
        geo: &ToolGeo,
    ) -> Option<MedialGraph> {
        let threshold = level as f64 * pass_depth;
        let mut nodes = self.nodes.clone();
        let mut edges = Vec::new();

        for edge in &self.edges {
            if !edge.required_finish {
                continue;
            }
            if edge.max_depth() <= threshold + EPS {
                continue;
            }
            let raw = edge.to_cut_path();
            let split = split_at_thresholds(&raw, pass_depth);
            if split.len() < 2 {
                continue;
            }
            let seg_count = split.len() - 1;
            let mut cur: Option<(bool, Vec<[f64; 3]>)> = None;

            for (seg_idx, seg) in split.windows(2).enumerate() {
                let u = seg[0];
                let v = seg[1];
                let du = -u[2];
                let dv = -v[2];
                let active = du.max(dv) > threshold + EPS;
                if active {
                    let ru = rough_depth(du, level, pass_depth);
                    let rv = rough_depth(dv, level, pass_depth);
                    let prev_u = if level == 1 { 0.0 } else { rough_depth(du, level - 1, pass_depth) };
                    let prev_v = if level == 1 { 0.0 } else { rough_depth(dv, level - 1, pass_depth) };
                    if ru > prev_u + pass_depth + EPS || rv > prev_v + pass_depth + EPS {
                        return None;
                    }
                    if !boundary.permits_cone([u[0], u[1]], [v[0], v[1]], geo.r_at(ru), geo.r_at(rv)) {
                        return None;
                    }
                    let pu = [u[0], u[1], ru];
                    let pv = [v[0], v[1], rv];
                    match &mut cur {
                        Some((_, pts)) => {
                            if pts.last().is_none_or(|p| (p[0] - pv[0]).abs() > 1e-9 || (p[1] - pv[1]).abs() > 1e-9 || (p[2] - pv[2]).abs() > 1e-9) {
                                pts.push(pv);
                            }
                        }
                        None => {
                            cur = Some((seg_idx == 0, vec![pu, pv]));
                        }
                    }
                    if seg_idx + 1 == seg_count {
                        if let Some((touches_from, pts)) = cur.take() {
                            push_sub_edge(&mut nodes, &mut edges, edge.from, edge.to, touches_from, true, pts, geo);
                        }
                    }
                } else if let Some((touches_from, pts)) = cur.take() {
                    push_sub_edge(&mut nodes, &mut edges, edge.from, edge.to, touches_from, false, pts, geo);
                }
            }
            if let Some((touches_from, pts)) = cur.take() {
                push_sub_edge(&mut nodes, &mut edges, edge.from, edge.to, touches_from, false, pts, geo);
            }
        }

        Some(compact_graph(nodes, edges))
    }

    /// Constructively verify that after `levels` roughing levels, every split subsegment of
    /// every required edge obeys `d_f <= prior_rough + pass_depth + EPS`.
    pub(super) fn verify_final_axial_proof(&self, levels: usize, pass_depth: f64) -> bool {
        for edge in &self.edges {
            if !edge.required_finish {
                continue;
            }
            let raw = edge.to_cut_path();
            let split = split_at_thresholds(&raw, pass_depth);
            for seg in split.windows(2) {
                let du = -seg[0][2];
                let dv = -seg[1][2];
                let prior_u = if levels == 0 { 0.0 } else { rough_depth(du, levels, pass_depth) };
                let prior_v = if levels == 0 { 0.0 } else { rough_depth(dv, levels, pass_depth) };
                if du > prior_u + pass_depth + EPS || dv > prior_v + pass_depth + EPS {
                    return false;
                }
            }
        }
        true
    }

    /// Convert this graph into one optimized `VPath` per connected component of required edges,
    /// comparing the topology-optimized traversal against the validated DFS baseline using the
    /// exact machine-time model (`estimate_items_time`) and retaining the cheaper equally-safe route.
    pub(super) fn plan_paths(
        &self,
        tool: &Tool,
        machine: &Machine,
        z0: f64,
        cancel: &Cancel,
    ) -> Result<Vec<VPath>, GenError> {
        let components = required_components(self);
        let mut out = Vec::with_capacity(components.len());
        for comp in components {
            if cancel.is_cancelled() {
                return Err(GenError::Cancelled);
            }
            let dfs_route = dfs_component_route(self, &comp);
            let opt_route = optimize_component_route(self, &comp, cancel)?;
            let chosen = match (opt_route, dfs_route) {
                (Some(opt), Some(dfs)) => {
                    let t_opt = best_route_time_min(&opt, tool, machine, z0);
                    let t_dfs = best_route_time_min(&dfs, tool, machine, z0);
                    if t_opt + 1e-9 < t_dfs { opt } else { dfs }
                }
                (Some(opt), None) => opt,
                (None, Some(dfs)) => dfs,
                (None, None) => continue,
            };
            if chosen.len() >= 2 {
                out.push(VPath::with_role(chosen, PathRole::Medial, true));
            }
        }
        Ok(out)
    }
}

#[allow(clippy::too_many_arguments)]
fn push_sub_edge(
    nodes: &mut Vec<AxisNode>,
    edges: &mut Vec<AxisEdge>,
    orig_from: usize,
    orig_to: usize,
    touches_from: bool,
    touches_to: bool,
    pts: Vec<[f64; 3]>,
    geo: &ToolGeo,
) {
    if pts.len() < 2 {
        return;
    }
    let from = if touches_from {
        orig_from
    } else {
        let id = nodes.len();
        nodes.push(AxisNode { xy_mm: [pts[0][0], pts[0][1]] });
        id
    };
    let to = if touches_to {
        orig_to
    } else {
        let last = *pts.last().unwrap();
        let id = nodes.len();
        nodes.push(AxisNode { xy_mm: [last[0], last[1]] });
        id
    };
    let samples = pts
        .iter()
        .map(|&[x, y, d]| AxisSample { xy_mm: [x, y], clearance_mm: geo.r_at(d) })
        .collect();
    let depths_mm = pts.iter().map(|p| p[2]).collect();
    edges.push(AxisEdge { from, to, samples, depths_mm, required_finish: true });
}

fn compact_graph(nodes: Vec<AxisNode>, edges: Vec<AxisEdge>) -> MedialGraph {
    let mut remap = vec![usize::MAX; nodes.len()];
    let mut new_nodes = Vec::new();
    let mut map_node = |old: usize| -> usize {
        if remap[old] == usize::MAX {
            remap[old] = new_nodes.len();
            new_nodes.push(nodes[old]);
        }
        remap[old]
    };
    let new_edges = edges
        .into_iter()
        .map(|mut e| {
            e.from = map_node(e.from);
            e.to = map_node(e.to);
            e
        })
        .collect();
    MedialGraph { nodes: new_nodes, edges: new_edges }
}

/// Connected component of required edges plus any transit edges whose endpoints lie inside it.
struct RequiredComponent {
    nodes: Vec<usize>,
    req_edges: Vec<usize>,
    all_edges: Vec<usize>,
}

fn required_components(graph: &MedialGraph) -> Vec<RequiredComponent> {
    let n = graph.nodes.len();
    let mut req_adj: Vec<Vec<(usize, usize)>> = vec![Vec::new(); n];
    for (ei, e) in graph.edges.iter().enumerate() {
        if e.required_finish {
            req_adj[e.from].push((ei, e.to));
            req_adj[e.to].push((ei, e.from));
        }
    }
    let mut comp_of = vec![usize::MAX; n];
    let mut components = Vec::new();
    for start in 0..n {
        if req_adj[start].is_empty() || comp_of[start] != usize::MAX {
            continue;
        }
        let cid = components.len();
        let mut stack = vec![start];
        comp_of[start] = cid;
        let mut nodes = Vec::new();
        while let Some(u) = stack.pop() {
            nodes.push(u);
            for &(_, v) in &req_adj[u] {
                if comp_of[v] == usize::MAX {
                    comp_of[v] = cid;
                    stack.push(v);
                }
            }
        }
        nodes.sort_unstable();
        components.push(RequiredComponent {
            nodes,
            req_edges: Vec::new(),
            all_edges: Vec::new(),
        });
    }
    for (ei, e) in graph.edges.iter().enumerate() {
        let ca = comp_of[e.from];
        let cb = comp_of[e.to];
        if ca != usize::MAX && ca == cb {
            components[ca].all_edges.push(ei);
            if e.required_finish {
                components[ca].req_edges.push(ei);
            }
        }
    }
    components
}

/// Validated deterministic DFS baseline matching `medial.rs` (degree-1 roots first, backtrack on dead ends,
/// truncate trailing return moves after the last newly-covered edge).
fn dfs_component_route(graph: &MedialGraph, comp: &RequiredComponent) -> Option<CutPath> {
    if comp.req_edges.is_empty() {
        return None;
    }
    let mut local_idx: HashMap<usize, usize> = HashMap::with_capacity(comp.nodes.len());
    for (i, &u) in comp.nodes.iter().enumerate() {
        local_idx.insert(u, i);
    }
    let v_count = comp.nodes.len();
    let mut adj: Vec<Vec<(usize, usize, bool)>> = vec![Vec::new(); v_count];
    for &ei in &comp.req_edges {
        let e = &graph.edges[ei];
        let a = local_idx[&e.from];
        let b = local_idx[&e.to];
        adj[a].push((ei, b, false));
        adj[b].push((ei, a, true));
    }
    let mut roots: Vec<usize> = (0..v_count).collect();
    roots.sort_by_key(|&i| (adj[i].len() != 1, i));
    let start = roots[0];

    let mut used = vec![false; graph.edges.len()];
    let mut route = Vec::new();
    let mut last_cut = 0usize;
    let mut stack = Vec::new();
    let mut node = start;
    loop {
        if let Some((ei, next, rev)) = adj[node].pop() {
            if used[ei] {
                continue;
            }
            used[ei] = true;
            graph.edges[ei].append_to_route(&mut route, rev);
            last_cut = route.len();
            stack.push((node, ei, rev));
            node = next;
        } else if let Some((prev, ei, rev)) = stack.pop() {
            graph.edges[ei].append_to_route(&mut route, !rev);
            node = prev;
        } else {
            break;
        }
    }
    route.truncate(last_cut);
    (!route.is_empty()).then_some(route)
}

/// Topology-aware route optimizer for one connected required component:
/// - Acyclic tree (`E == V - 1`): exact weighted diameter (`2*sum(w) - weighted_diameter`).
/// - Eulerian (`0` odd nodes) or semi-Eulerian (`2` odd nodes): deterministic Hierholzer (`0` repeats).
/// - General cyclic (`>= 4` odd nodes): bounded deterministic Open Route Inspection (exact bitmask
///   DP matching for `<= 14` odd nodes, greedy nearest-odd dropping heaviest pair for `16..=64` odd
///   nodes) using shortest paths over required + transit edges, then Hierholzer.
fn optimize_component_route(
    graph: &MedialGraph,
    comp: &RequiredComponent,
    cancel: &Cancel,
) -> Result<Option<CutPath>, GenError> {
    if comp.req_edges.is_empty() {
        return Ok(None);
    }
    let v_count = comp.nodes.len();
    let e_count = comp.req_edges.len();
    let mut local_idx: HashMap<usize, usize> = HashMap::with_capacity(v_count);
    for (i, &u) in comp.nodes.iter().enumerate() {
        local_idx.insert(u, i);
    }

    // Check if the required edges form a tree (connected, E == V - 1, no self-loops).
    let has_self_loop = comp.req_edges.iter().any(|&ei| graph.edges[ei].from == graph.edges[ei].to);
    if !has_self_loop && e_count + 1 == v_count {
        return Ok(Some(tree_diameter_route(graph, comp, &local_idx)));
    }

    // Count required degrees to find odd-degree vertices.
    let mut deg = vec![0usize; v_count];
    for &ei in &comp.req_edges {
        let e = &graph.edges[ei];
        deg[local_idx[&e.from]] += 1;
        deg[local_idx[&e.to]] += 1;
    }
    let odd: Vec<usize> = (0..v_count).filter(|&i| deg[i] % 2 == 1).collect();

    if odd.is_empty() || odd.len() == 2 {
        let start = odd.first().copied().unwrap_or(0);
        return Ok(hierholzer_route(graph, &local_idx, v_count, &comp.req_edges, &[], start));
    }

    if odd.len() > MAX_CYCLIC_ODD_NODES {
        // Bounded safety guard: fall back to validated DFS on huge cyclic meshes.
        return Ok(None);
    }

    // General cyclic graph with >= 4 odd vertices: Open Route Inspection (Open Chinese Postman).
    let mut all_adj: Vec<Vec<(usize, usize, f64)>> = vec![Vec::new(); v_count];
    for &ei in &comp.all_edges {
        let e = &graph.edges[ei];
        let a = local_idx[&e.from];
        let b = local_idx[&e.to];
        let w = e.length_3d();
        all_adj[a].push((b, ei, w));
        all_adj[b].push((a, ei, w));
    }

    let k = odd.len();
    let mut dist_mat = vec![vec![f64::INFINITY; k]; k];
    let mut sp_edges: Vec<Vec<Vec<usize>>> = vec![vec![Vec::new(); k]; k];
    for i in 0..k {
        if cancel.is_cancelled() {
            return Err(GenError::Cancelled);
        }
        let (dists, parents) = dijkstra(&all_adj, odd[i]);
        for j in (i + 1)..k {
            let target = odd[j];
            if !dists[target].is_finite() {
                return Ok(None);
            }
            let path = reconstruct_edge_path(&parents, odd[i], target);
            dist_mat[i][j] = dists[target];
            dist_mat[j][i] = dists[target];
            sp_edges[i][j] = path.clone();
            sp_edges[j][i] = path;
        }
    }

    // Choose 2 unpaired odd endpoints and minimum-weight pairing of the remaining k - 2 odd nodes.
    let (unpaired_start, pairs) = if k <= MAX_EXACT_DP_ODD_NODES {
        exact_open_matching(&dist_mat, cancel)?
    } else {
        greedy_open_matching(&dist_mat)
    };

    let mut transit_edges = Vec::new();
    for (i, j) in pairs {
        transit_edges.extend_from_slice(&sp_edges[i][j]);
    }
    Ok(hierholzer_route(graph, &local_idx, v_count, &comp.req_edges, &transit_edges, odd[unpaired_start]))
}

/// Exact O(V) weighted-diameter open edge-covering route for a tree component.
/// Under symmetric edge weights, achieves exact cost `2 * sum(w(e)) - weighted_diameter`.
fn tree_diameter_route(
    graph: &MedialGraph,
    comp: &RequiredComponent,
    local_idx: &HashMap<usize, usize>,
) -> CutPath {
    let v_count = comp.nodes.len();
    let mut adj: Vec<Vec<(usize, usize, bool, f64)>> = vec![Vec::new(); v_count];
    for &ei in &comp.req_edges {
        let e = &graph.edges[ei];
        let a = local_idx[&e.from];
        let b = local_idx[&e.to];
        let w = e.length_3d();
        adj[a].push((b, ei, false, w));
        adj[b].push((a, ei, true, w));
    }

    type TreeParent = Option<(usize, usize, bool)>;
    // Two-pass DFS to find the exact weighted diameter path `(u_star -> ... -> v_star)`.
    let farthest = |src: usize| -> (usize, Vec<TreeParent>) {
        let mut dist = vec![f64::NEG_INFINITY; v_count];
        let mut parent: Vec<TreeParent> = vec![None; v_count];
        dist[src] = 0.0;
        let mut stack = vec![src];
        let mut best_u = src;
        let mut best_d = 0.0;
        while let Some(u) = stack.pop() {
            let du = dist[u];
            if du > best_d + 1e-12 || ((du - best_d).abs() <= 1e-12 && u < best_u) {
                best_d = du;
                best_u = u;
            }
            for &(v, ei, rev, w) in &adj[u] {
                if dist[v].is_sign_negative() {
                    dist[v] = du + w;
                    parent[v] = Some((u, ei, rev));
                    stack.push(v);
                }
            }
        }
        (best_u, parent)
    };

    let (u_star, _) = farthest(0);
    let (v_star, parent) = farthest(u_star);

    // Reconstruct spine from u_star to v_star.
    let mut spine_nodes = vec![v_star];
    let mut spine_edges: Vec<(usize, bool)> = Vec::new();
    let mut on_spine = vec![false; v_count];
    on_spine[v_star] = true;
    let mut cur = v_star;
    while cur != u_star {
        let (p, ei, rev) = parent[cur].unwrap();
        spine_edges.push((ei, rev));
        spine_nodes.push(p);
        on_spine[p] = true;
        cur = p;
    }
    spine_nodes.reverse();
    spine_edges.reverse();

    // Compute subtree weight for deterministic off-spine branch ordering.
    fn subtree_weight(
        u: usize,
        parent: usize,
        adj: &[Vec<(usize, usize, bool, f64)>],
        on_spine: &[bool],
    ) -> f64 {
        let mut total = 0.0;
        for &(v, _, _, w) in &adj[u] {
            if v != parent && !on_spine[v] {
                total += w + subtree_weight(v, u, adj, on_spine);
            }
        }
        total
    }

    // Recursively traverse an off-spine subtree out and back to `u`.
    fn emit_subtree(
        u: usize,
        parent: usize,
        graph: &MedialGraph,
        adj: &[Vec<(usize, usize, bool, f64)>],
        on_spine: &[bool],
        route: &mut CutPath,
    ) {
        let mut children: Vec<(f64, usize, usize, bool)> = adj[u]
            .iter()
            .filter(|&&(v, _, _, _)| v != parent && !on_spine[v])
            .map(|&(v, ei, rev, w)| (w + subtree_weight(v, u, adj, on_spine), ei, v, rev))
            .collect();
        children.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        for (_, ei, v, rev) in children {
            graph.edges[ei].append_to_route(route, rev);
            emit_subtree(v, u, graph, adj, on_spine, route);
            graph.edges[ei].append_to_route(route, !rev);
        }
    }

    let mut route = Vec::new();
    for (idx, &u) in spine_nodes.iter().enumerate() {
        emit_subtree(u, usize::MAX, graph, &adj, &on_spine, &mut route);
        if idx < spine_edges.len() {
            let (ei, rev) = spine_edges[idx];
            graph.edges[ei].append_to_route(&mut route, rev);
        }
    }
    route
}

/// Deterministic Hierholzer trail over `req_edges` + `transit_edges` starting at `start`.
fn hierholzer_route(
    graph: &MedialGraph,
    local_idx: &HashMap<usize, usize>,
    v_count: usize,
    req_edges: &[usize],
    transit_edges: &[usize],
    start: usize,
) -> Option<CutPath> {
    let total_m = req_edges.len() + transit_edges.len();
    if total_m == 0 {
        return None;
    }
    // Each multigraph edge has a unique id `mid in 0..total_m` pointing to `graph.edges[ei]`.
    let mut adj: Vec<Vec<(usize, usize, usize, bool)>> = vec![Vec::new(); v_count];
    let mut mid = 0usize;
    for &ei in req_edges.iter().chain(transit_edges.iter()) {
        let e = &graph.edges[ei];
        let a = local_idx[&e.from];
        let b = local_idx[&e.to];
        adj[a].push((mid, b, ei, false));
        adj[b].push((mid, a, ei, true));
        mid += 1;
    }
    // Sort adjacency deterministically (pop from back visits smaller edge indices first).
    for list in &mut adj {
        list.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| b.0.cmp(&a.0)));
    }

    let mut used = vec![false; total_m];
    let mut node_stack: Vec<(usize, Option<(usize, bool)>)> = vec![(start, None)];
    let mut trail_edges: Vec<(usize, bool)> = Vec::with_capacity(total_m);

    while let Some(&(u, _)) = node_stack.last() {
        let mut stepped = false;
        while let Some((m, v, ei, rev)) = adj[u].pop() {
            if !used[m] {
                used[m] = true;
                node_stack.push((v, Some((ei, rev))));
                stepped = true;
                break;
            }
        }
        if !stepped {
            let (_, incoming) = node_stack.pop().unwrap();
            if let Some(edge_step) = incoming {
                trail_edges.push(edge_step);
            }
        }
    }
    trail_edges.reverse();
    if trail_edges.len() != total_m {
        return None;
    }
    let mut route = Vec::new();
    for (ei, rev) in trail_edges {
        graph.edges[ei].append_to_route(&mut route, rev);
    }
    (!route.is_empty()).then_some(route)
}

#[derive(Clone, Copy)]
struct HeapItem {
    dist: f64,
    node: usize,
}
impl PartialEq for HeapItem {
    fn eq(&self, other: &Self) -> bool {
        self.dist.to_bits() == other.dist.to_bits() && self.node == other.node
    }
}
impl Eq for HeapItem {}
impl PartialOrd for HeapItem {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for HeapItem {
    fn cmp(&self, other: &Self) -> Ordering {
        other.dist.total_cmp(&self.dist).then_with(|| other.node.cmp(&self.node))
    }
}

fn dijkstra(
    adj: &[Vec<(usize, usize, f64)>],
    src: usize,
) -> (Vec<f64>, Vec<Option<(usize, usize)>>) {
    let n = adj.len();
    let mut dist = vec![f64::INFINITY; n];
    let mut parent = vec![None; n];
    dist[src] = 0.0;
    let mut heap = BinaryHeap::new();
    heap.push(HeapItem { dist: 0.0, node: src });
    while let Some(HeapItem { dist: d, node: u }) = heap.pop() {
        if d > dist[u] + 1e-12 {
            continue;
        }
        for &(v, ei, w) in &adj[u] {
            let nd = d + w;
            if nd + 1e-12 < dist[v] {
                dist[v] = nd;
                parent[v] = Some((u, ei));
                heap.push(HeapItem { dist: nd, node: v });
            }
        }
    }
    (dist, parent)
}

fn reconstruct_edge_path(parent: &[Option<(usize, usize)>], src: usize, dst: usize) -> Vec<usize> {
    let mut edges = Vec::new();
    let mut cur = dst;
    while cur != src {
        let Some((p, ei)) = parent[cur] else {
            return Vec::new();
        };
        edges.push(ei);
        cur = p;
    }
    edges.reverse();
    edges
}

/// Exact Open Route Inspection matching for `k <= 14` odd vertices (`k` even):
/// picks 2 unpaired endpoints `(a, b)` and minimum-weight perfect matching of the remaining `k - 2`.
fn exact_open_matching(
    dist: &[Vec<f64>],
    cancel: &Cancel,
) -> Result<(usize, Vec<(usize, usize)>), GenError> {
    let k = dist.len();
    let full = (1usize << k) - 1;
    let mut dp = vec![f64::INFINITY; 1 << k];
    let mut choice: Vec<(u8, u8)> = vec![(0, 0); 1 << k];
    dp[0] = 0.0;

    for mask in 1usize..=full {
        if mask.count_ones() % 2 != 0 {
            continue;
        }
        if mask.is_multiple_of(1024) && cancel.is_cancelled() {
            return Err(GenError::Cancelled);
        }
        let i = mask.trailing_zeros() as usize;
        let rest = mask ^ (1 << i);
        let mut best_cost = f64::INFINITY;
        let mut best_j = 0usize;
        let mut sub = rest;
        while sub != 0 {
            let j = sub.trailing_zeros() as usize;
            sub &= sub - 1;
            let cand = dp[rest ^ (1 << j)] + dist[i][j];
            if cand + 1e-12 < best_cost {
                best_cost = cand;
                best_j = j;
            }
        }
        dp[mask] = best_cost;
        choice[mask] = (i as u8, best_j as u8);
    }

    let mut best_total = f64::INFINITY;
    let mut best_unpaired = (0usize, 1usize);
    for a in 0..k {
        for b in (a + 1)..k {
            let rem = full ^ (1 << a) ^ (1 << b);
            if dp[rem] + 1e-12 < best_total {
                best_total = dp[rem];
                best_unpaired = (a, b);
            }
        }
    }

    let mut pairs = Vec::with_capacity(k / 2 - 1);
    let mut mask = full ^ (1 << best_unpaired.0) ^ (1 << best_unpaired.1);
    while mask != 0 {
        let (i, j) = choice[mask];
        pairs.push((i as usize, j as usize));
        mask ^= (1 << i) | (1 << j);
    }
    Ok((best_unpaired.0, pairs))
}

/// Deterministic bounded greedy matching for `16 <= k <= 64` odd vertices:
/// pairs closest odd vertices iteratively, then drops the heaviest matched pair so 2 remain unpaired.
fn greedy_open_matching(dist: &[Vec<f64>]) -> (usize, Vec<(usize, usize)>) {
    let k = dist.len();
    let mut used = vec![false; k];
    let mut pairs: Vec<(usize, usize, f64)> = Vec::with_capacity(k / 2);
    for _ in 0..(k / 2) {
        let mut best = (0usize, 1usize, f64::INFINITY);
        for i in 0..k {
            if used[i] {
                continue;
            }
            for j in (i + 1)..k {
                if !used[j] && dist[i][j] + 1e-12 < best.2 {
                    best = (i, j, dist[i][j]);
                }
            }
        }
        used[best.0] = true;
        used[best.1] = true;
        pairs.push(best);
    }
    // Drop the heaviest matched pair so its two vertices become the open trail endpoints.
    let drop_idx = pairs
        .iter()
        .enumerate()
        .max_by(|a, b| a.1 .2.total_cmp(&b.1 .2).then_with(|| b.0.cmp(&a.0)))
        .map_or(0, |(idx, _)| idx);
    let dropped = pairs.remove(drop_idx);
    (dropped.0, pairs.into_iter().map(|(a, b, _)| (a, b)).collect())
}

/// Evaluate the faster orientation (forward vs reversed) of a single route under the exact
/// `motion::retime` + `cap_speed` machine model.
fn best_route_time_min(pts: &[[f64; 3]], tool: &Tool, machine: &Machine, z0: f64) -> f64 {
    if pts.len() < 2 {
        return 0.0;
    }
    let eval_dir = |rev: bool| -> f64 {
        let at = |i: usize| pts[if rev { pts.len() - 1 - i } else { i }];
        let p0 = at(0);
        let start = [p0[0], p0[1], z0 + p0[2]];
        let mut b = PathBuilder::new(0, start);
        for i in 1..pts.len() {
            let [px, py, pz] = at(i);
            let z = z0 + pz;
            let dz = b.cur[2] - z;
            let len = (px - b.cur[0]).hypot(py - b.cur[1]).hypot(dz);
            let feed = if dz > 0.0 {
                tool.feed.min(tool.plunge * len / dz)
            } else {
                tool.feed
            };
            b.feed(Some(px), Some(py), Some(z), feed, MoveKind::Cut);
        }
        estimate_items_time(&b.items, start, machine)
    };
    eval_dir(false).min(eval_dir(true))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clip::Path;
    use crate::toolpath::geom::S;

    fn mk_edge(nodes: &[AxisNode], from: usize, to: usize, da: f64, db: f64, req: bool) -> AxisEdge {
        AxisEdge {
            from,
            to,
            samples: vec![
                AxisSample { xy_mm: nodes[from].xy_mm, clearance_mm: da },
                AxisSample { xy_mm: nodes[to].xy_mm, clearance_mm: db },
            ],
            depths_mm: vec![da, db],
            required_finish: req,
        }
    }

    fn route_length_3d(pts: &[[f64; 3]]) -> f64 {
        pts.windows(2)
            .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]).hypot(w[1][2] - w[0][2]))
            .sum()
    }

    fn test_tool_and_machine() -> (Tool, ToolGeo, Machine) {
        let t = Tool {
            id: "v90".into(),
            name: "90 deg".into(),
            sys: "mm".into(),
            shape: "vbit".into(),
            angle: 90.0,
            flutes: 2,
            dia: 16.0,
            rpm: 16000.0,
            feed: 1200.0,
            plunge: 400.0,
            so: 40.0,
            pd: 2.0,
            notes: String::new(),
            tip: 0.0,
            arc: 0.0,
            concave: false,
            flute: 0.0,
            shank: 0.0,
            stick: 0.0,
            color: None,
            number: None,
            length_offset: None,
        };
        let geo = ToolGeo::new(&t);
        let m = Machine {
            rapid: 3000.0,
            tsc: 1.0,
            accel: Some(300.0),
            accel_y: Some(300.0),
            accel_z: Some(100.0),
            rate: Some(3000.0),
            rate_y: Some(3000.0),
            rate_z: Some(800.0),
            junction: Some(0.01),
            ..Machine::default()
        };
        (t, geo, m)
    }

    fn covers_all_required_edges(graph: &MedialGraph, paths: &[VPath]) -> bool {
        let seg_match = |a: [f64; 2], b: [f64; 2], p: [f64; 2], q: [f64; 2]| {
            ((a[0] - p[0]).hypot(a[1] - p[1]) < 1e-4 && (b[0] - q[0]).hypot(b[1] - q[1]) < 1e-4)
                || ((a[0] - q[0]).hypot(a[1] - q[1]) < 1e-4 && (b[0] - p[0]).hypot(b[1] - p[1]) < 1e-4)
        };
        for e in graph.edges.iter().filter(|e| e.required_finish) {
            for w in e.samples.windows(2) {
                let found = paths.iter().any(|vp| {
                    vp.points.windows(2).any(|pw| {
                        seg_match(w[0].xy_mm, w[1].xy_mm, [pw[0][0], pw[0][1]], [pw[1][0], pw[1][1]])
                    })
                });
                if !found {
                    return false;
                }
            }
        }
        true
    }

    #[test]
    fn synthetic_weighted_tree_attains_exact_2l_minus_diameter() {
        // Asymmetric branching tree (flat depth 2.0 so 3D weight == XY length):
        // Edges: 0(0,0)-1(10,0) [10], 1(10,0)-2(90,0) [80], 2(90,0)-3(100,0) [10],
        //        1(10,0)-4(10,8) [8], 2(90,0)-5(90,12) [12], 2(90,0)-6(90,-6) [6].
        // Total edge weight L = 126. True weighted diameter is 0->1->2->5 = 10 + 80 + 12 = 102.
        // Exact optimal open edge-covering length = 2*L - diameter = 252 - 102 = 150.
        let nodes = vec![
            AxisNode { xy_mm: [0.0, 0.0] },
            AxisNode { xy_mm: [10.0, 0.0] },
            AxisNode { xy_mm: [90.0, 0.0] },
            AxisNode { xy_mm: [100.0, 0.0] },
            AxisNode { xy_mm: [10.0, 8.0] },
            AxisNode { xy_mm: [90.0, 12.0] },
            AxisNode { xy_mm: [90.0, -6.0] },
        ];
        let edges = vec![
            mk_edge(&nodes, 0, 1, 2.0, 2.0, true),
            mk_edge(&nodes, 1, 2, 2.0, 2.0, true),
            mk_edge(&nodes, 2, 3, 2.0, 2.0, true),
            mk_edge(&nodes, 1, 4, 2.0, 2.0, true),
            mk_edge(&nodes, 2, 5, 2.0, 2.0, true),
            mk_edge(&nodes, 2, 6, 2.0, 2.0, true),
        ];
        let g = MedialGraph { nodes, edges };
        assert!(g.validate());
        let comps = required_components(&g);
        assert_eq!(comps.len(), 1);
        let cancel = Cancel::never();
        let opt = optimize_component_route(&g, &comps[0], &cancel).unwrap().unwrap();
        let opt_len = route_length_3d(&opt);
        let total_w: f64 = g.edges.iter().map(AxisEdge::length_3d).sum();
        let expected = 2.0 * total_w - 102.0;
        assert!((opt_len - expected).abs() < 1e-6, "tree route {opt_len:.6} != exact 2L - diameter {expected:.6}");
        assert!(covers_all_required_edges(&g, &[VPath::with_role(opt, PathRole::Medial, true)]));
    }

    #[test]
    fn euler_cycle_and_semi_euler_cover_all_edges_with_zero_repeats() {
        let (tool, _, machine) = test_tool_and_machine();
        let cancel = Cancel::never();

        // 0 odd nodes: 4-cycle (square of side 20, total L = 80).
        let nodes = vec![
            AxisNode { xy_mm: [0.0, 0.0] },
            AxisNode { xy_mm: [20.0, 0.0] },
            AxisNode { xy_mm: [20.0, 20.0] },
            AxisNode { xy_mm: [0.0, 20.0] },
        ];
        let edges = vec![
            mk_edge(&nodes, 0, 1, 2.0, 2.0, true),
            mk_edge(&nodes, 1, 2, 2.0, 2.0, true),
            mk_edge(&nodes, 2, 3, 2.0, 2.0, true),
            mk_edge(&nodes, 3, 0, 2.0, 2.0, true),
        ];
        let g = MedialGraph { nodes, edges };
        let paths = g.plan_paths(&tool, &machine, 0.0, &cancel).unwrap();
        assert_eq!(paths.len(), 1);
        assert!((route_length_3d(&paths[0].points) - 80.0).abs() < 1e-6);
        assert!(covers_all_required_edges(&g, &paths));

        // 2 odd nodes: 4-cycle + diagonal (0-2, len 20*sqrt(2)). Total L = 80 + 28.28427...
        let mut g2 = g.clone();
        g2.edges.push(mk_edge(&g2.nodes, 0, 2, 2.0, 2.0, true));
        let paths2 = g2.plan_paths(&tool, &machine, 0.0, &cancel).unwrap();
        assert_eq!(paths2.len(), 1);
        let expected2: f64 = g2.edges.iter().map(AxisEdge::length_3d).sum();
        assert!((route_length_3d(&paths2[0].points) - expected2).abs() < 1e-6);
        assert!(covers_all_required_edges(&g2, &paths2));
    }

    #[test]
    fn cyclic_graph_with_odd_nodes_uses_optimal_open_route_inspection() {
        let (tool, _, machine) = test_tool_and_machine();
        let cancel = Cancel::never();
        // Square 0-1-2-3 (side 30) with 4 short corner whiskers (len 5 each):
        // corners (deg 3) + tips (deg 1) = 8 odd nodes. Optimal Open Chinese Postman pairs
        // 3 whisker pairs (3 * 5 = 15) and leaves 1 corner+tip unpaired -> total = 140 + 15 = 155!
        let nodes = vec![
            AxisNode { xy_mm: [0.0, 0.0] },
            AxisNode { xy_mm: [30.0, 0.0] },
            AxisNode { xy_mm: [30.0, 30.0] },
            AxisNode { xy_mm: [0.0, 30.0] },
            AxisNode { xy_mm: [-5.0, 0.0] },
            AxisNode { xy_mm: [35.0, 0.0] },
            AxisNode { xy_mm: [35.0, 30.0] },
            AxisNode { xy_mm: [-5.0, 30.0] },
        ];
        let edges = vec![
            mk_edge(&nodes, 0, 1, 2.0, 2.0, true),
            mk_edge(&nodes, 1, 2, 2.0, 2.0, true),
            mk_edge(&nodes, 2, 3, 2.0, 2.0, true),
            mk_edge(&nodes, 3, 0, 2.0, 2.0, true),
            mk_edge(&nodes, 0, 4, 2.0, 2.0, true),
            mk_edge(&nodes, 1, 5, 2.0, 2.0, true),
            mk_edge(&nodes, 2, 6, 2.0, 2.0, true),
            mk_edge(&nodes, 3, 7, 2.0, 2.0, true),
        ];
        let g = MedialGraph { nodes, edges };
        let comps = required_components(&g);
        let opt = optimize_component_route(&g, &comps[0], &cancel).unwrap().unwrap();
        let opt_len = route_length_3d(&opt);
        assert!((opt_len - 155.0).abs() < 1e-6, "expected optimal open postman length 155.0, got {opt_len:.3}");
        let paths = g.plan_paths(&tool, &machine, 0.0, &cancel).unwrap();
        assert!(covers_all_required_edges(&g, &paths));
    }

    #[test]
    fn disconnected_components_produce_separate_paths_without_invented_edges() {
        let (tool, _, machine) = test_tool_and_machine();
        let cancel = Cancel::never();
        let nodes = vec![
            AxisNode { xy_mm: [0.0, 0.0] },
            AxisNode { xy_mm: [20.0, 0.0] },
            AxisNode { xy_mm: [100.0, 0.0] },
            AxisNode { xy_mm: [120.0, 0.0] },
        ];
        let edges = vec![
            mk_edge(&nodes, 0, 1, 2.0, 2.0, true),
            mk_edge(&nodes, 2, 3, 2.0, 2.0, true),
        ];
        let g = MedialGraph { nodes, edges };
        let paths = g.plan_paths(&tool, &machine, 0.0, &cancel).unwrap();
        assert_eq!(paths.len(), 2, "must preserve 2 separate components without connecting edge");
        assert!(covers_all_required_edges(&g, &paths));
    }

    #[test]
    fn roughing_subgraph_clips_at_thresholds_preserving_connectivity_and_full_finish() {
        let (_, geo, _) = test_tool_and_machine();
        let s = S as i64;
        let big: Path = vec![[-100 * s, -100 * s], [300 * s, -100 * s], [300 * s, 300 * s], [-100 * s, 300 * s]];
        let boundary = Boundary::new(&[big]);
        // Y-shaped tree:
        // 0(0,0,d=0) -> 1(30,0,d=6) -> 2(60,0,d=6) -> 3(90,0,d=0)
        // plus shallow branch 1(30,0,d=6) -> 4(30,10,d=1.5)
        let nodes = vec![
            AxisNode { xy_mm: [0.0, 0.0] },
            AxisNode { xy_mm: [30.0, 0.0] },
            AxisNode { xy_mm: [60.0, 0.0] },
            AxisNode { xy_mm: [90.0, 0.0] },
            AxisNode { xy_mm: [30.0, 10.0] },
        ];
        let edges = vec![
            mk_edge(&nodes, 0, 1, 0.0, 6.0, true),
            mk_edge(&nodes, 1, 2, 6.0, 6.0, true),
            mk_edge(&nodes, 2, 3, 6.0, 0.0, true),
            mk_edge(&nodes, 1, 4, 6.0, 1.5, true),
        ];
        let g = MedialGraph { nodes, edges };
        assert!(g.validate());
        assert!(g.verify_final_axial_proof(2, 2.0));

        let r1 = g.roughing_subgraph(1, 2.0, &boundary, &geo).unwrap();
        assert!(r1.validate());
        // All 4 clipped edges meet at junction 1 -> still 1 connected component!
        assert_eq!(required_components(&r1).len(), 1);
        assert!(r1.max_depth() <= 2.0 + 1e-6);

        let r2 = g.roughing_subgraph(2, 2.0, &boundary, &geo).unwrap();
        assert!(r2.validate());
        assert_eq!(required_components(&r2).len(), 1);
        assert!(r2.max_depth() <= 4.0 + 1e-6);

        // Full finish graph untouched: still covers 0..90 and 0..6 mm!
        assert_eq!(g.edges.len(), 4);
        assert!((g.max_depth() - 6.0).abs() < 1e-6);
    }

    #[test]
    fn malformed_graph_fails_validation() {
        let bad = MedialGraph {
            nodes: vec![AxisNode { xy_mm: [f64::NAN, 0.0] }, AxisNode { xy_mm: [10.0, 0.0] }],
            edges: vec![AxisEdge {
                from: 0,
                to: 1,
                samples: vec![
                    AxisSample { xy_mm: [0.0, 0.0], clearance_mm: 1.0 },
                    AxisSample { xy_mm: [10.0, 0.0], clearance_mm: 1.0 },
                ],
                depths_mm: vec![1.0, 1.0],
                required_finish: true,
            }],
        };
        assert!(!bad.validate());
    }
}
