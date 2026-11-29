//! Bounds-based smart alignment and nearest clear gaps, in millimetres.
#[derive(Debug, Clone, Copy)]
pub struct Guide { pub from: [f64; 2], pub to: [f64; 2], pub gap: bool }
pub fn correction(b: [f64; 4], others: &[[f64; 4]], tolerance: f64) -> [f64; 2] {
    let mut result = [0.0; 2];
    for axis in 0..2 {
        let mut best = tolerance;
        for o in others { for a in [b[axis], (b[axis]+b[axis+2])/2.0, b[axis+2]] { for c in [o[axis], (o[axis]+o[axis+2])/2.0, o[axis+2]] {
            if (c-a).abs() < best { best=(c-a).abs(); result[axis]=c-a; }
        } } }
    }
    result
}
pub fn guides(b: [f64; 4], others: &[[f64; 4]], tolerance: f64) -> Vec<Guide> {
    let mut out=Vec::new();
    for axis in 0..2 {
        let cross=1-axis;
        let mut nearest: Option<(f64,Guide)>=None;
        for o in others {
            for a in [b[axis], (b[axis]+b[axis+2])/2.0, b[axis+2]] { for c in [o[axis], (o[axis]+o[axis+2])/2.0, o[axis+2]] {
                if (a-c).abs() <= tolerance && out.len()<12 { let mut from=[0.0;2];let mut to=from;from[axis]=a;to[axis]=a;from[cross]=b[cross].min(o[cross]);to[cross]=b[cross+2].max(o[cross+2]);out.push(Guide{from,to,gap:false}); }
            } }
            if b[cross] <= o[cross+2] && o[cross] <= b[cross+2] {
                let ends=if b[axis+2]<o[axis] {Some((b[axis+2],o[axis]))}else if o[axis+2]<b[axis]{Some((o[axis+2],b[axis]))}else{None};
                if let Some((a,c))=ends {let distance=c-a;if nearest.is_none_or(|(d,_)|distance<d){let mut from=[0.0;2];let mut to=from;from[axis]=a;to[axis]=c;from[cross]=(b[cross].max(o[cross])+b[cross+2].min(o[cross+2]))/2.0;to[cross]=from[cross];nearest=Some((distance,Guide{from,to,gap:true}));}}
            }
        }
        if let Some((_,g))=nearest{out.push(g);}
    }
    out
}
#[cfg(test)] mod tests {use super::*;
#[test] fn aligns_axes_and_measures_only_clear_gaps(){
 let b=[0.0,0.0,10.0,10.0];let o=[[20.2,0.3,30.2,10.3]];
 assert_eq!(correction(b,&o,0.5),[0.0,0.3]);assert_eq!(correction(b,&o,0.1),[0.0,0.0]);
 let g=guides(b,&o,0.01);let gap=g.iter().find(|g|g.gap).unwrap();assert!((gap.to[0]-gap.from[0]-10.2).abs()<1e-9);
 assert!(guides(b,&[[1.0,1.0,9.0,9.0]],0.01).iter().all(|g|!g.gap));
}}
