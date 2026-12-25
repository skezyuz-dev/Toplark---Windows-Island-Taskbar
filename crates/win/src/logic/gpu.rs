//! Reading PDH's "GPU Engine" and "GPU Adapter Memory" instance names.
use std::collections::HashMap;

/// `pid_1234_luid_0x00000000_0x0000D1D3_phys_0_eng_3_engtype_3D` -> (adapter, engine).
pub fn parse_engine(name: &str) -> Option<(u64, u32)> {
    let eng = name.split("_eng_").nth(1)?.split('_').next()?.parse().ok()?;
    Some((parse_luid(name)?, eng))
}
pub fn parse_luid(name: &str) -> Option<u64> {
    let mut p = name.split("luid_").nth(1)?.split('_');
    let hex = |s: &str| u64::from_str_radix(s.trim_start_matches("0x").trim_start_matches("0X"), 16).ok();
    Some(hex(p.next()?)? << 32 | hex(p.next()?)?)
}

/// Load per adapter the way Task Manager shows it: processes are summed per engine, the busiest engine counts.
pub fn load_per_adapter<'a>(samples: impl Iterator<Item = (&'a str, f64)>) -> HashMap<u64, f32> {
    let mut engines: HashMap<(u64, u32), f64> = HashMap::new();
    for (name, v) in samples {
        if let Some(k) = parse_engine(name) {
            *engines.entry(k).or_default() += if v.is_finite() { v.max(0.) } else { 0. };
        }
    }
    let mut out: HashMap<u64, f32> = HashMap::new();
    for ((luid, _), v) in engines {
        let e = out.entry(luid).or_default();
        *e = e.max(v.min(100.) as f32);
    }
    out
}

/// Which adapter to show: `adapters` is (luid, dedicated bytes). The biggest card, unless it sleeps while another works.
pub fn pick_adapter(adapters: &[(u64, u64)], load: &HashMap<u64, f32>) -> Option<u64> {
    let of = |l: &u64| load.get(l).copied().unwrap_or(0.);
    let main = adapters.iter().max_by_key(|a| a.1)?.0;
    let busiest = adapters.iter().map(|a| a.0).max_by(|a, b| of(a).total_cmp(&of(b)))?;
    Some(if of(&main) < 1. && of(&busiest) >= 5. { busiest } else { main })
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: &str = "pid_10_luid_0x00000000_0x0000D1D3_phys_0_eng_0_engtype_3D";
    #[test]
    fn names() {
        assert_eq!(parse_engine(A), Some((0xD1D3, 0)));
        assert_eq!(parse_luid("luid_0x00000001_0x0000000A_phys_0"), Some(1 << 32 | 10));
        for bad in ["", "luid_", "pid_1_luid_zz_1_eng_x", "_eng_"] {
            assert_eq!(parse_engine(bad), None);
        }
    }
    #[test]
    fn busiest_engine_not_the_sum() {
        let copy = A.replace("eng_0", "eng_1");
        let other = A.replace("pid_10", "pid_11");
        let l = load_per_adapter([(A, 30.), (other.as_str(), 20.), (copy.as_str(), 40.), ("junk", 99.)].into_iter());
        assert_eq!(l[&0xD1D3], 50.);
    }
    #[test]
    fn adapter_choice() {
        let a = [(1, 8 << 30), (2, 128 << 20)];
        assert_eq!(pick_adapter(&a, &HashMap::from([(1, 0.), (2, 30.)])), Some(2));
        assert_eq!(pick_adapter(&a, &HashMap::from([(1, 3.), (2, 30.)])), Some(1));
        assert_eq!(pick_adapter(&[], &HashMap::new()), None);
    }
}
