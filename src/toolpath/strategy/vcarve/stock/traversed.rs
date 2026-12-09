//! Candidate path generator over previously committed V-bit medial edges.
//!
//! IMPORTANT: `TraversedGraph` is STRICTLY a candidate generator (it quantizes nearby endpoints
//! into graph vertices for bounded Dijkstra connectivity search). It is NEVER sufficient
//! stock-clearance evidence; every segment of any proposed candidate chain MUST be validated
//! independently against committed `StockEvidence`, `Boundary`, and `ObstacleChecker`.

use super::dist2_xy;
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

/// Hard cap on Dijkstra node pops when searching previously traversed medial edges.
const MAX_GRAPH_LINK_POPS: usize = 512;
/// Hard cap on traversed graph edges to keep memory bounded.
const MAX_TRAVERSED_EDGES: usize = 100_000;
/// Maximum allowed XY length (mm) of a single candidate medial-edge backtrack search.
pub(super) const MAX_BACKTRACK_LEN_MM: f64 = 50.0;

#[derive(Clone, Copy, Debug)]
struct TravNode {
    xy: [f64; 2],
    max_depth: f64,
}

#[derive(Clone, Copy, Debug)]
struct TravEdge {
    to: u32,
    min_depth: f64,
    len_xy: f64,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct TraversedCheckpoint {
    nodes: usize,
    edges: usize,
    node_depth_log: usize,
    edge_depth_log: usize,
}

/// Raw unvalidated candidate waypoint chain proposed by `TraversedGraph`.
#[derive(Clone, Debug)]
pub(super) struct CandidateChain {
    /// Node XY positions and their nominal recorded depths (`len >= 2`).
    pub(super) nodes: Vec<([f64; 2], f64)>,
    /// Minimum recorded depth along each edge `nodes[i] -> nodes[i + 1]` (`len == nodes.len() - 1`).
    pub(super) edge_min_depths: Vec<f64>,
}

pub(super) struct TraversedGraph {
    nodes: Vec<TravNode>,
    adj: Vec<Vec<TravEdge>>,
    key_to_node: HashMap<(i32, i32), u32>,
    spatial: HashMap<(i32, i32), Vec<u32>>,
    node_keys: Vec<(i32, i32)>,
    edge_log: Vec<(u32, u32)>,
    node_depth_log: Vec<(u32, f64)>,
    edge_depth_log: Vec<(u32, u32, f64)>,
    edges_total: usize,
}

impl TraversedGraph {
    pub(super) fn new() -> Self {
        Self {
            nodes: Vec::new(),
            adj: Vec::new(),
            key_to_node: HashMap::new(),
            spatial: HashMap::new(),
            node_keys: Vec::new(),
            edge_log: Vec::new(),
            node_depth_log: Vec::new(),
            edge_depth_log: Vec::new(),
            edges_total: 0,
        }
    }

    #[inline]
    pub(super) fn edge_count(&self) -> usize {
        self.edges_total
    }

    pub(super) fn checkpoint(&self) -> TraversedCheckpoint {
        TraversedCheckpoint {
            nodes: self.nodes.len(),
            edges: self.edges_total,
            node_depth_log: self.node_depth_log.len(),
            edge_depth_log: self.edge_depth_log.len(),
        }
    }

    #[inline]
    fn vkey(xy: [f64; 2]) -> (i32, i32) {
        ((xy[0] * 50.0).round() as i32, (xy[1] * 50.0).round() as i32)
    }

    #[inline]
    fn skey(xy: [f64; 2]) -> (i32, i32) {
        ((xy[0] / 4.0).floor() as i32, (xy[1] / 4.0).floor() as i32)
    }

    fn intern(&mut self, xy: [f64; 2], depth: f64, record_log: bool) -> u32 {
        let key = Self::vkey(xy);
        if let Some(&id) = self.key_to_node.get(&key) {
            if depth > self.nodes[id as usize].max_depth {
                if record_log {
                    self.node_depth_log
                        .push((id, self.nodes[id as usize].max_depth));
                }
                self.nodes[id as usize].max_depth = depth;
            }
            return id;
        }
        let id = self.nodes.len() as u32;
        self.nodes.push(TravNode {
            xy,
            max_depth: depth,
        });
        self.adj.push(Vec::new());
        self.key_to_node.insert(key, id);
        self.node_keys.push(key);
        self.spatial.entry(Self::skey(xy)).or_default().push(id);
        id
    }

    pub(super) fn add_edge(
        &mut self,
        a_xy: [f64; 2],
        da: f64,
        b_xy: [f64; 2],
        db: f64,
        record_log: bool,
    ) {
        if self.edges_total >= MAX_TRAVERSED_EDGES {
            return;
        }
        let u = self.intern(a_xy, da, record_log);
        let v = self.intern(b_xy, db, record_log);
        if u == v {
            return;
        }
        let len_xy = dist2_xy(self.nodes[u as usize].xy, self.nodes[v as usize].xy).sqrt();
        if len_xy <= 1e-6 {
            return;
        }
        let min_depth = da.min(db);
        if let Some(e) = self.adj[u as usize].iter_mut().find(|e| e.to == v) {
            if min_depth > e.min_depth {
                if record_log {
                    self.edge_depth_log.push((u, v, e.min_depth));
                }
                e.min_depth = min_depth;
                if let Some(rev) = self.adj[v as usize].iter_mut().find(|e| e.to == u) {
                    rev.min_depth = min_depth;
                }
            }
            return;
        }
        self.adj[u as usize].push(TravEdge {
            to: v,
            min_depth,
            len_xy,
        });
        self.adj[v as usize].push(TravEdge {
            to: u,
            min_depth,
            len_xy,
        });
        self.edge_log.push((u, v));
        self.edges_total += 1;
    }

    pub(super) fn rollback(&mut self, cp: TraversedCheckpoint) {
        while self.edge_depth_log.len() > cp.edge_depth_log {
            let (u, v, old_d) = self.edge_depth_log.pop().unwrap();
            if let Some(e) = self.adj[u as usize].iter_mut().find(|e| e.to == v) {
                e.min_depth = old_d;
            }
            if let Some(rev) = self.adj[v as usize].iter_mut().find(|e| e.to == u) {
                rev.min_depth = old_d;
            }
        }
        while self.edge_log.len() > cp.edges {
            let (u, v) = self.edge_log.pop().unwrap();
            if (u as usize) < self.adj.len() {
                self.adj[u as usize].pop();
            }
            if (v as usize) < self.adj.len() {
                self.adj[v as usize].pop();
            }
        }
        self.edges_total = cp.edges;
        while self.node_depth_log.len() > cp.node_depth_log {
            let (id, old_d) = self.node_depth_log.pop().unwrap();
            if (id as usize) < self.nodes.len() {
                self.nodes[id as usize].max_depth = old_d;
            }
        }
        while self.nodes.len() > cp.nodes {
            let n = self.nodes.pop().unwrap();
            self.adj.pop();
            let key = self.node_keys.pop().unwrap();
            self.key_to_node.remove(&key);
            if let Some(bucket) = self.spatial.get_mut(&Self::skey(n.xy)) {
                bucket.pop();
            }
        }
    }

    fn nearest_node(&self, xy: [f64; 2], max_dist: f64) -> Option<u32> {
        let (cx, cy) = Self::skey(xy);
        let max_d2 = max_dist * max_dist;
        let mut best: Option<(u32, f64)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                let Some(ids) = self.spatial.get(&(cx + dx, cy + dy)) else {
                    continue;
                };
                for &id in ids {
                    let d2 = dist2_xy(xy, self.nodes[id as usize].xy);
                    if d2 <= max_d2
                        && best.is_none_or(|(bid, bd2)| {
                            d2 < bd2 - 1e-12 || ((d2 - bd2).abs() <= 1e-12 && id < bid)
                        })
                    {
                        best = Some((id, d2));
                    }
                }
            }
        }
        best.map(|(id, _)| id)
    }

    /// Propose a bounded shortest-XY candidate chain from near `from_xy` to near `to_xy`.
    /// Caller MUST independently prove every materialized segment safe before accepting.
    pub(super) fn find_candidate_chain(
        &self,
        from_xy: [f64; 2],
        to_xy: [f64; 2],
    ) -> Option<CandidateChain> {
        let start_node = self.nearest_node(from_xy, 1.0)?;
        let goal_node = self.nearest_node(to_xy, 1.0)?;
        if start_node == goal_node {
            return None;
        }
        #[derive(Clone, Copy)]
        struct State {
            dist: f64,
            node: u32,
        }
        impl PartialEq for State {
            fn eq(&self, other: &Self) -> bool {
                self.node == other.node && self.dist.to_bits() == other.dist.to_bits()
            }
        }
        impl Eq for State {}
        impl Ord for State {
            fn cmp(&self, other: &Self) -> Ordering {
                other
                    .dist
                    .total_cmp(&self.dist)
                    .then_with(|| other.node.cmp(&self.node))
            }
        }
        impl PartialOrd for State {
            fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
                Some(self.cmp(other))
            }
        }

        let mut dist: HashMap<u32, f64> = HashMap::new();
        let mut prev: HashMap<u32, u32> = HashMap::new();
        let mut heap = BinaryHeap::new();
        dist.insert(start_node, 0.0);
        heap.push(State {
            dist: 0.0,
            node: start_node,
        });

        let mut pops = 0usize;
        let mut found = false;
        while let Some(State { dist: d, node: u }) = heap.pop() {
            pops += 1;
            if pops > MAX_GRAPH_LINK_POPS {
                return None;
            }
            if u == goal_node {
                found = true;
                break;
            }
            if d > dist.get(&u).copied().unwrap_or(f64::INFINITY) + 1e-12 {
                continue;
            }
            for e in &self.adj[u as usize] {
                let nd = d + e.len_xy;
                if nd > MAX_BACKTRACK_LEN_MM {
                    continue;
                }
                if nd + 1e-9 < dist.get(&e.to).copied().unwrap_or(f64::INFINITY) {
                    dist.insert(e.to, nd);
                    prev.insert(e.to, u);
                    heap.push(State {
                        dist: nd,
                        node: e.to,
                    });
                }
            }
        }
        if !found {
            return None;
        }
        let mut chain = vec![goal_node];
        let mut cur = goal_node;
        while cur != start_node {
            cur = *prev.get(&cur)?;
            chain.push(cur);
        }
        chain.reverse();

        let nodes = chain
            .iter()
            .map(|&id| {
                let n = self.nodes[id as usize];
                (n.xy, n.max_depth)
            })
            .collect();
        let mut edge_min_depths = Vec::with_capacity(chain.len() - 1);
        for pair in chain.windows(2) {
            let edge = self.adj[pair[0] as usize]
                .iter()
                .find(|e| e.to == pair[1])?;
            edge_min_depths.push(edge.min_depth);
        }
        Some(CandidateChain {
            nodes,
            edge_min_depths,
        })
    }
}
