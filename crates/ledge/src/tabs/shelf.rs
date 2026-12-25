use super::*;
use toplark_ui::fmt::bytes;
use std::path::Path as FsPath;

#[derive(Default)]
pub struct Shelf {
    scroll: Scroll,
}
const TILE: f32 = 88.;

/// File name even for Windows paths seen on another system (previews, tests).
pub fn file_name(p: &FsPath) -> String {
    let s = p.to_string_lossy();
    s.trim_end_matches(['\\', '/']).rsplit(['\\', '/']).next().unwrap_or("").to_string()
}
fn extension(name: &str) -> String {
    name.rsplit_once('.').map(|x| x.1.to_uppercase()).filter(|e| !e.is_empty() && e.len() <= 4).unwrap_or_default()
}
/// Drawn stand-in for a file or folder, fitted in `r`: a paper sleeve or a ruled index card.
pub fn file_icon(c: &mut Canvas, r: Rect, name: &str, dir: bool) {
    let paper = Color::hex(0xf3ecdd);
    if dir {
        let b = r.centered(r.w, r.w * 0.76);
        let kraft = Color::hex(0xc89a62);
        c.fill_rrect(rect(b.x + b.w * 0.5, b.y, b.w * 0.42, b.h * 0.4), b.w * 0.05, kraft.mix(Color::BLACK, 0.3));
        c.fill_rect(rect(b.x + b.w * 0.08, b.y + b.h * 0.1, b.w * 0.84, b.h * 0.4), paper);
        let f = rect(b.x, b.y + b.h * 0.22, b.w, b.h * 0.78);
        c.fill_rrect(f, b.w * 0.05, kraft);
        c.fill_rect(rect(f.x + f.w * 0.12, f.y + f.h * 0.62, f.w * 0.42, (f.h * 0.07).max(1.)), kraft.mix(Color::BLACK, 0.4));
        return;
    }
    let ext = extension(name);
    let col = Color::hex(match ext.as_str() {
        "PDF" => 0xb5493a,
        "PNG" | "JPG" | "JPEG" | "WEBP" | "GIF" | "SVG" | "PSD" => 0x5f7f56,
        "MP4" | "MOV" | "MKV" | "WEBM" | "AVI" => 0x6b5a8c,
        "MP3" | "WAV" | "FLAC" | "OGG" => 0xa8577a,
        "ZIP" | "RAR" | "7Z" => 0x8d6a2f,
        "XLS" | "XLSX" | "CSV" => 0x3f7a6b,
        _ => 0x47637d,
    });
    let b = r.centered(r.w * 0.74, r.w * 0.94);
    c.fill_rrect(b, b.w * 0.06, paper);
    // A band across the top, then ruled lines with the kind written on them.
    c.fill_rrect(rect(b.x, b.y, b.w, b.h * 0.16), Radii(b.w * 0.06, b.w * 0.06, 0., 0.), col);
    for i in 0..3 {
        c.fill_rect(rect(b.x + b.w * 0.14, b.y + b.h * (0.32 + 0.12 * i as f32), b.w * if i == 2 { 0.4 } else { 0.72 }, (b.h * 0.025).max(0.8)), col.fade(0.35));
    }
    let label = if ext.is_empty() { "file".to_string() } else { ext.to_lowercase() };
    c.text_mid(&label, rect(b.x + b.w * 0.12, b.y + b.h * 0.68, b.w * 0.86, b.h * 0.26), &TextStyle::new(b.w * 0.3, col).label());
}

impl TabView for Shelf {
    fn height(&self, cx: &Cx) -> f32 {
        if cx.state.share.is_some() { 210. } else { 178. }
    }
    fn update(&mut self, dt: f32, _cx: &Cx) -> Redraw {
        if self.scroll.step(dt) { Redraw::Now } else { Redraw::Idle }
    }
    fn wheel(&mut self, _p: Point, d: f32) -> bool {
        self.scroll.wheel(d)
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        let (s, t) = (ui.cx.state, ui.t);
        let mut right = R;
        if let Some(sh) = &s.share {
            right = R - 178.;
            share(ui, sh, rect(right + 10., TOP - 4., 168., h - TOP + 4. - 10.));
        }
        if s.shelf.is_empty() {
            let r = rect(L, TOP - 2., right - L, h - TOP + 2. - 12.);
            ui.c.stroke_dashed(&Path::rrect(r, 9.), 1.4, Some((5., 6.)), t.text_faint.fade(0.6));
            return ui.empty(r, Icon::Download, "Drop files on the ledge", "They wait here until you drag them out again.");
        }
        let n = s.shelf.len();
        let total: u64 = s.shelf.iter().map(|i| i.size).sum();
        let count = format!("{n} item{}{}", if n == 1 { "" } else { "s" }, if total > 0 { format!(", {}", bytes(total as f64)) } else { String::new() });
        let end = heading_to(ui, "Shelf", &count, right);
        if n > 1 {
            // Drag this handle to take everything at once.
            let r = rect(end + 6., TOP - 1., 24., 24.);
            let g = ui.hot_tip(Id("all", 0), r, What::Msg, "Drag to take all");
            if let Some(hit) = ui.hits.last_mut() {
                hit.drag = Some(Action::DragFiles(s.shelf.iter().map(|i| i.path.clone()).collect()));
            }
            ui.c.icon(Icon::GripVertical, r.centered(14., 14.), 2.2, t.text_faint.mix(t.text, g));
        }
        ui.icon_btn(Id("clear", 0), rect(right - 27., TOP - 4., 27., 27.), Icon::Trash, 15., "Empty the shelf", What::Act(Action::ShelfClear));
        if s.share.is_none() {
            ui.icon_pill(Id("send", 0), rect(right - 27. - 6. - 126., TOP - 3., 126., 25.), Icon::Smartphone, "To a phone", true, What::Act(Action::ShareStart));
        }
        let view = rect(L, TOP + 36., right - L, 112.);
        ui.scrolled_x(view, &self.scroll, n as f32 * (TILE + 6.) - 6., |ui, x| {
            for (i, it) in s.shelf.iter().enumerate() {
                let r = rect(x + i as f32 * (TILE + 6.), view.y, TILE, 108.);
                if r.right() < view.x || r.x > view.right() {
                    continue;
                }
                let name = file_name(&it.path);
                let path = it.path.to_string_lossy().into_owned();
                let g = ui.hot(Id("file", i as u64), r, What::Act(Action::Launch(path)));
                if let Some(hit) = ui.hits.last_mut().filter(|h| h.id == Id("file", i as u64)) {
                    hit.drag = Some(Action::DragFiles(vec![it.path.clone()]));
                }
                let xid = Id("take", i as u64);
                let g = g.max(ui.touch.glow(xid));
                if g > 0.01 {
                    ui.c.stroke_rrect(r.inset(0.5), RAD, 1., t.text.fade(0.3 * g));
                }
                let q = rect(r.x + 13., r.y + 9. - g * 2., TILE - 26., 62.);
                match &it.thumb {
                    Some(img) => {
                        let k = (q.w / img.width() as f32).min(q.h / img.height() as f32);
                        ui.c.image_cover(img, q.centered(img.width() as f32 * k, img.height() as f32 * k), 8., 1.);
                    }
                    None => file_icon(ui.c, q, &name, it.is_dir),
                }
                let st = ui.st(12.).center();
                let short = middle(&name, &st, TILE - 8.);
                ui.c.text_mid(&short, rect(r.x + 2., r.y + 75., TILE - 4., 16.), &st);
                let sub = if it.is_dir { "Folder".into() } else { bytes(it.size as f64) };
                ui.c.text_mid(&sub, rect(r.x, r.y + 90., TILE, 14.), &ui.dim(10.5).center());
                ui.close_x(xid, pt(r.right() - 13., r.y + 13.), g, "Take off", What::Act(Action::ShelfRemove(it.path.clone())));
            }
        });
    }
}

/// QR card with the running transfer page.
fn share(ui: &mut Ui, s: &Share, r: Rect) {
    plate(ui, r, 0.);
    let q = rect(r.x + (r.w - 94.) / 2., r.y + 8., 94., 94.);
    qr(ui.c, q, &s.qr, s.qr_size);
    ui.c.text_mid("Scan with your phone", rect(r.x, q.bottom() + 4., r.w, 17.), &ui.st(14.).label().center());
    let line = match s.downloads {
        0 => "On this Wi-Fi, in any browser".to_string(),
        1 => "Sent 1 file".into(),
        n => format!("Sent {n} files"),
    };
    ui.c.text_mid(&line, rect(r.x + 4., q.bottom() + 20., r.w - 8., 15.), &ui.dim(11.).center());
    let y = r.bottom() - 32.;
    ui.pill(Id("copy", 0), rect(r.x + 12., y, 70., 25.), "Copy link", false, What::Act(Action::CopyText(s.url.clone())));
    ui.pill(Id("stop", 0), rect(r.x + 88., y, r.w - 100., 25.), "Stop", true, What::Act(Action::ShareStop));
}
