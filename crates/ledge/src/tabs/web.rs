use super::*;

pub struct Web {
    input: Input,
    adding: bool,
    scroll: Scroll,
}
impl Default for Web {
    fn default() -> Self {
        Web { input: Input::new("Address, like example.com"), adding: false, scroll: Scroll::default() }
    }
}

const COLS: usize = 4;
const TW: f32 = (R - L - 24.) / 4.;
const TH: f32 = 58.;

/// Adds a scheme when it is missing; `None` if it cannot be a web address.
fn normal(url: &str) -> Option<Site> {
    let url = url.trim();
    if url.is_empty() || url.contains(char::is_whitespace) {
        return None;
    }
    let full = if url.contains("://") { url.to_string() } else { format!("https://{url}") };
    let rest = full.strip_prefix("https://").or(full.strip_prefix("http://"))?;
    let host = host(rest);
    if !host.contains('.') && !host.starts_with("localhost") {
        return None;
    }
    // "news.example.co.uk" -> "Example" is guesswork; the first label that says something will do.
    let label = host.split('.').find(|p| !matches!(*p, "www" | "m" | "open" | "app" | "web" | "music") && !p.is_empty()).unwrap_or(host);
    let mut ch = label.chars();
    let name = ch.next().map(|c| c.to_uppercase().chain(ch).collect()).unwrap_or_default();
    Some(Site { name, url: full })
}
fn host(url: &str) -> &str {
    let u = url.split("://").last().unwrap_or(url);
    u.split(['/', '?', '#']).next().unwrap_or(u).trim_start_matches("www.")
}
/// A steady colour per site.
fn tint(s: &str) -> Color {
    let h = s.bytes().fold(7u32, |h, b| h.wrapping_mul(31).wrapping_add(b as u32));
    Color::hsv((h % 360) as f32, 0.42, 0.84)
}

impl TabView for Web {
    fn height(&self, cx: &Cx) -> f32 {
        let rows = (cx.config.sites.len() + 1).div_ceil(COLS).clamp(1, 3) as f32;
        TOP - 4. + rows * (TH + 8.) + if self.adding { 40. } else { 20. } + 8.
    }
    fn update(&mut self, dt: f32, _cx: &Cx) -> Redraw {
        if self.scroll.step(dt) { Redraw::Now } else { Redraw::Idle }
    }
    fn wheel(&mut self, _p: Point, d: f32) -> bool {
        self.scroll.wheel(d)
    }
    fn typing(&self) -> bool {
        self.input.field.focused
    }
    fn blur(&mut self) {
        self.input.field.focused = false;
        self.adding = false;
    }
    fn click(&mut self, id: Id, p: Point, cx: &Cx, out: &mut Out) {
        match id.0 {
            "add" => {
                self.adding = true;
                self.input.field.focus();
            }
            "field" => self.input.click(p),
            "ok" => self.submit(cx, out),
            "remove" => out.config(cx, |c| {
                if (id.1 as usize) < c.sites.len() {
                    c.sites.remove(id.1 as usize);
                }
            }),
            _ => {}
        }
    }
    fn key(&mut self, e: &Event, cx: &Cx, out: &mut Out) -> bool {
        match self.input.key(e, out) {
            Some(toplark_ui::FieldResult::Submit) => self.submit(cx, out),
            Some(toplark_ui::FieldResult::Cancel) => self.blur(),
            r => return r.is_some(),
        }
        true
    }
    fn draw(&mut self, ui: &mut Ui, h: f32) {
        let sites = &ui.cx.config.sites;
        let foot = h - if self.adding { 42. } else { 27. };
        let view = rect(L, TOP - 4., R - L, foot - 4. - TOP + 4.);
        let rows = (sites.len() + 1).div_ceil(COLS) as f32;
        let spot = |i: usize, y: f32| rect(L + (i % COLS) as f32 * (TW + 8.), y + (i / COLS) as f32 * (TH + 8.), TW, TH);
        ui.scrolled(view, &self.scroll, rows * (TH + 8.) - 8., |ui, y| {
            for (i, s) in sites.iter().enumerate() {
                let r = spot(i, y);
                let id = Id("site", i as u64);
                let g = ui.hot(id, r, What::Act(Action::OpenSite(s.url.clone())));
                let rm = Id("remove", i as u64);
                let g = g.max(ui.touch.glow(rm));
                let k = tint(host(&s.url));
                // Like the tab of a folder: a stroke of the site's colour, its name, its address.
                plate(ui, r, g);
                let k = if ui.t.light { k.mix(Color::BLACK, 0.3) } else { k };
                ui.c.fill_rect(rect(r.x + 11., r.y - 0.5, lerp(22., 40., g), 3.), k);
                ui.c.text_mid(&s.name, rect(r.x + 11., r.y + 11., r.w - 32., 22.), &ui.st(16.).display());
                ui.c.text_mid(host(&s.url), rect(r.x + 11., r.y + 33., r.w - 18., 16.), &ui.dim(11.5));
                ui.close_x(rm, pt(r.right() - 13., r.y + 13.), g, "Remove", What::Msg);
            }
            let r = spot(sites.len(), y);
            let g = ui.hot(Id("add", 0), r, What::Msg);
            ui.c.fill_rrect(r, RAD, ui.t.card.fade(g));
            ui.c.stroke_dashed(&Path::rrect(r.inset(0.7), RAD), 1.2, Some((4., 5.)), ui.t.text_faint.fade(0.6 + 0.4 * g));
            let st = ui.dim(13.).medium();
            let w = measure("Add a site", &st);
            let x = r.x + (r.w - w - 20.) / 2.;
            ui.c.icon(Icon::Plus, rect(x, r.y + r.h / 2. - 7., 14., 14.), 2., ui.t.text_dim);
            ui.c.text_mid("Add a site", rect(x + 20., r.y, w + 2., r.h), &st);
        });
        if self.adding {
            self.input.draw(ui, Id("field", 0), rect(L, foot, R - L - 68., 30.), Some(Icon::Globe));
            ui.pill(Id("ok", 0), rect(R - 60., foot, 60., 30.), "Add", true, What::Msg);
        } else {
            ui.c.text_mid("Sites slide in from the side, over whatever you are doing.", rect(L, foot, R - L, 20.), &ui.dim(12.).color(ui.t.text_faint));
        }
    }
}
impl Web {
    fn submit(&mut self, cx: &Cx, out: &mut Out) {
        if let Some(s) = normal(&self.input.field.text) {
            out.config(cx, |c| c.sites.push(s));
            self.input.field.clear();
            self.blur();
            self.scroll.end();
        } else if self.input.field.text.trim().is_empty() {
            self.blur();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn addresses() {
        assert_eq!(normal("music.youtube.com/watch"), Some(Site { name: "Youtube".into(), url: "https://music.youtube.com/watch".into() }));
        assert_eq!(normal("http://www.rust-lang.org").unwrap().name, "Rust-lang");
        assert!(normal("hello there").is_none() && normal("javascript").is_none() && normal("ftp://a.b").is_none());
    }
}
