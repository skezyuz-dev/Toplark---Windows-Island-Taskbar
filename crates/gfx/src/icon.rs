use crate::{Icon, Path};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local!(static CACHE: RefCell<HashMap<Icon, Path>> = RefCell::default());

/// The icon's outline on its native 24x24 grid, meant to be stroked.
pub fn icon_path(i: Icon) -> Path {
    CACHE.with(|c| c.borrow_mut().entry(i).or_insert_with(|| parse(i.data())).clone())
}

fn parse(d: &str) -> Path {
    use svgtypes::{SimplePathSegment as S, SimplifyingPathParser};
    let mut b = tiny_skia::PathBuilder::new();
    // Sub-paths are parsed one by one: each may open with a relative `m`.
    for seg in d.split('|').flat_map(SimplifyingPathParser::from) {
        match seg {
            Ok(S::MoveTo { x, y }) => b.move_to(x as f32, y as f32),
            Ok(S::LineTo { x, y }) => b.line_to(x as f32, y as f32),
            Ok(S::CurveTo { x1, y1, x2, y2, x, y }) => {
                b.cubic_to(x1 as f32, y1 as f32, x2 as f32, y2 as f32, x as f32, y as f32)
            }
            Ok(S::Quadratic { x1, y1, x, y }) => b.quad_to(x1 as f32, y1 as f32, x as f32, y as f32),
            Ok(S::ClosePath) => b.close(),
            Err(_) => {}
        }
    }
    Path(b.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_icon_parses() {
        for &i in Icon::ALL {
            assert!(i.data().split('|').flat_map(svgtypes::SimplifyingPathParser::from).all(|s| s.is_ok()), "{}", i.name());
            let b = icon_path(i).bounds();
            assert!(b.x >= 0. && b.y >= 0. && b.right() <= 24. && b.bottom() <= 24., "{} {b:?}", i.name());
        }
    }
}
