use crate::error::CompileError;
use codey_plan_ir::{Binding, Plan};
use petgraph::algo::toposort;
use petgraph::graphmap::DiGraphMap;
use std::collections::{BTreeMap, HashSet};

pub(crate) fn collect_refs(b: &Binding, out: &mut HashSet<String>) {
    match b {
        Binding::Lit { .. } => {}
        Binding::Ref { r#ref } => {
            out.insert(r#ref.node.clone());
        }
        Binding::Local { .. } => {}
        Binding::Coalesce { coalesce } => {
            for x in coalesce {
                collect_refs(x, out);
            }
        }
        Binding::When { when } => {
            collect_refs(&when.cond, out);
            collect_refs(&when.then, out);
            if let Some(e) = &when.else_branch {
                collect_refs(e, out);
            }
        }
        Binding::Map { map } => {
            collect_refs(&map.over, out);
            collect_refs(&map.r#do, out);
        }
    }
}

pub fn topo_levels(plan: &Plan) -> Result<Vec<Vec<String>>, CompileError> {
    // All node IDs as owned strings — graph nodes are indices into this Vec
    // so we avoid borrowing across function boundaries.
    let ids: Vec<String> = plan.nodes.iter().map(|n| n.id.clone()).collect();
    let id_to_idx: BTreeMap<String, usize> = ids
        .iter()
        .enumerate()
        .map(|(i, s)| (s.clone(), i))
        .collect();

    let mut g: DiGraphMap<usize, ()> = DiGraphMap::new();
    for i in 0..ids.len() {
        g.add_node(i);
    }
    for n in &plan.nodes {
        let to = id_to_idx[&n.id];
        let mut refs = HashSet::new();
        for b in n.inputs.values() {
            collect_refs(b, &mut refs);
        }
        for r in &refs {
            match id_to_idx.get(r) {
                None => return Err(CompileError::UnknownNodeRef(r.clone())),
                Some(&from) => {
                    g.add_edge(from, to, ());
                }
            }
        }
    }
    let mut output_refs = HashSet::new();
    collect_refs(&plan.output, &mut output_refs);
    for r in &output_refs {
        if !id_to_idx.contains_key(r) {
            return Err(CompileError::UnknownNodeRef(r.clone()));
        }
    }
    if let Err(c) = toposort(&g, None) {
        return Err(CompileError::Cycle(ids[c.node_id()].clone()));
    }
    // Kahn's algorithm for level computation. Each level's nodes are sorted
    // alphabetically for deterministic output (golden tests + cache stability).
    let mut indeg: BTreeMap<usize, usize> = (0..ids.len()).map(|i| (i, 0)).collect();
    for (_, v, _) in g.all_edges() {
        *indeg.get_mut(&v).unwrap() += 1;
    }
    let mut levels: Vec<Vec<String>> = Vec::new();
    let mut current: Vec<usize> = indeg
        .iter()
        .filter(|&(_, &d)| d == 0)
        .map(|(k, _)| *k)
        .collect();
    sort_by_id(&mut current, &ids);
    while !current.is_empty() {
        levels.push(current.iter().map(|&i| ids[i].clone()).collect());
        let mut next: Vec<usize> = Vec::new();
        for &u in &current {
            let neighbors: Vec<usize> = g.neighbors(u).collect();
            for v in neighbors {
                let d = indeg.get_mut(&v).unwrap();
                *d -= 1;
                if *d == 0 {
                    next.push(v);
                }
            }
            indeg.remove(&u);
        }
        sort_by_id(&mut next, &ids);
        current = next;
    }
    Ok(levels)
}

fn sort_by_id(indices: &mut [usize], ids: &[String]) {
    indices.sort_by(|&a, &b| ids[a].cmp(&ids[b]));
}
