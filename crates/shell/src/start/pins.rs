//! Edits to the pinned tiles. Pure functions, so every way of getting there behaves the same.
use toplark_model::StartItem;

/// Where a dragged tile lands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Spot {
    /// Before the tile with this index.
    At(usize),
    /// Onto a tile: makes or joins a folder.
    Into(usize),
}

/// Puts `id` (from the app list) into the pins.
pub fn add(pins: &mut Vec<StartItem>, id: &str, spot: Spot) {
    if crate::common::is_pinned(pins, id) {
        return;
    }
    pins.push(StartItem::App(id.into()));
    let from = pins.len() - 1;
    drop_on(pins, from, spot);
}

/// Moves tile `from` to `spot`.
pub fn drop_on(pins: &mut Vec<StartItem>, from: usize, spot: Spot) {
    if from >= pins.len() {
        return;
    }
    match spot {
        Spot::At(to) => {
            let it = pins.remove(from);
            let to = if to > from { to - 1 } else { to };
            pins.insert(to.min(pins.len()), it);
        }
        Spot::Into(to) if to != from && to < pins.len() => {
            // A folder dropped onto something is only moved: folders do not nest.
            let StartItem::App(id) = pins[from].clone() else { return drop_on(pins, from, Spot::At(to)) };
            match &mut pins[to] {
                StartItem::Folder { apps, .. } => apps.push(id),
                StartItem::App(a) => {
                    let first = a.clone();
                    pins[to] = StartItem::Folder { name: "Folder".into(), apps: vec![first, id] };
                }
            }
            pins.remove(from);
        }
        _ => {}
    }
}

/// Removes an app wherever it is pinned; a folder left with one app becomes that app.
pub fn remove(pins: &mut Vec<StartItem>, id: &str) {
    pins.retain(|p| !matches!(p, StartItem::App(a) if a == id));
    for p in pins.iter_mut() {
        if let StartItem::Folder { apps, .. } = p {
            apps.retain(|a| a != id);
            if apps.len() == 1 {
                *p = StartItem::App(apps[0].clone());
            }
        }
    }
    pins.retain(|p| !matches!(p, StartItem::Folder { apps, .. } if apps.is_empty()));
}

/// Takes an app out of folder `i` and puts it right after the folder.
pub fn take_out(pins: &mut Vec<StartItem>, i: usize, id: &str) {
    let Some(StartItem::Folder { apps, .. }) = pins.get_mut(i) else { return };
    let n = apps.len();
    apps.retain(|a| a != id);
    if apps.len() == n {
        return;
    }
    match apps.len() {
        0 => {
            pins[i] = StartItem::App(id.into());
            return;
        }
        1 => pins[i] = StartItem::App(apps[0].clone()),
        _ => {}
    }
    pins.insert(i + 1, StartItem::App(id.into()));
}

/// Replaces folder `i` with its apps.
pub fn ungroup(pins: &mut Vec<StartItem>, i: usize) {
    if let Some(StartItem::Folder { apps, .. }) = pins.get(i).cloned() {
        pins.splice(i..=i, apps.into_iter().map(StartItem::App));
    }
}

pub fn rename(pins: &mut [StartItem], i: usize, to: &str) {
    if let (Some(StartItem::Folder { name, .. }), false) = (pins.get_mut(i), to.trim().is_empty()) {
        *name = to.trim().into();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn apps(s: &str) -> Vec<StartItem> {
        s.split(' ').map(|a| StartItem::App(a.into())).collect()
    }
    fn show(p: &[StartItem]) -> String {
        p.iter()
            .map(|i| match i {
                StartItem::App(a) => a.clone(),
                StartItem::Folder { apps, .. } => format!("[{}]", apps.join(" ")),
            })
            .collect::<Vec<_>>()
            .join(" ")
    }
    #[test]
    fn moving_grouping_and_ungrouping() {
        let mut p = apps("a b c d");
        drop_on(&mut p, 0, Spot::At(3));
        assert_eq!(show(&p), "b c a d");
        drop_on(&mut p, 3, Spot::At(0));
        assert_eq!(show(&p), "d b c a");
        drop_on(&mut p, 0, Spot::Into(2));
        assert_eq!(show(&p), "b [c d] a");
        drop_on(&mut p, 2, Spot::Into(1));
        assert_eq!(show(&p), "b [c d a]");
        rename(&mut p, 1, " Work ");
        assert!(matches!(&p[1], StartItem::Folder { name, .. } if name == "Work"));
        take_out(&mut p, 1, "d");
        assert_eq!(show(&p), "b [c a] d");
        remove(&mut p, "a");
        assert_eq!(show(&p), "b c d");
        add(&mut p, "e", Spot::Into(0));
        add(&mut p, "e", Spot::At(0));
        assert_eq!(show(&p), "[b e] c d");
        ungroup(&mut p, 0);
        assert_eq!(show(&p), "b e c d");
        drop_on(&mut p, 9, Spot::At(0));
        drop_on(&mut p, 1, Spot::Into(9));
        assert_eq!(show(&p), "b e c d");
    }
}
