//! What pointer and keyboard do, per face.
use crate::view::Out;
use crate::*;

impl Ledge {
    pub(crate) fn pointer(&mut self, p: Point, cx: &Cx) {
        self.inside = self.hit(p, cx);
        if self.inside {
            self.away = 0.;
            self.linger = 0.;
        } else {
            self.armed = true;
            self.hover = 0.;
        }
    }
    pub(crate) fn on_card(&mut self, e: &Event, cx: &Cx, out: &mut Out) {
        let e = match e {
            Event::Move(p) => Event::Move(self.local(*p, cx)),
            Event::Down(p, b) => Event::Down(self.local(*p, cx), *b),
            // Windows reports the second press of a quick pair as a double click.
            Event::DoubleClick(p) if !self.touch.busy() => Event::Down(self.local(*p, cx), Button::Left),
            Event::Up(p, b) => Event::Up(self.local(*p, cx), *b),
            Event::Wheel(p, d) => Event::Wheel(self.local(*p, cx), *d),
            e => e.clone(),
        };
        let geo = self.geo(cx);
        let mine = self.touch.busy();
        if !mine && !self.index && self.tabs.get(self.tab).raw(&e, &geo, cx, out) {
            if let Event::Move(p) = e {
                self.touch.pointer = Some(p);
                self.touch.hover = None;
            }
            return;
        }
        let mut clicked = None;
        match &e {
            Event::Move(p) => self.touch.moved(*p, &self.hits, out),
            Event::Down(p, Button::Left) => match self.touch.down(*p, &self.hits, out) {
                Some(f) => clicked = Some((f, *p)),
                None if !self.touch.busy() => self.tabs.get(self.tab).blur(),
                None => {}
            },
            Event::Up(p, Button::Left) => clicked = self.touch.up(*p, &self.hits, out).map(|id| (id, *p)),
            Event::Wheel(p, _) if self.index && card::on_dial(*p, geo.bottom) => {}
            Event::Wheel(p, d) if card::on_dial(*p, geo.bottom) => {
                let list = card::visible(cx);
                let i = list.iter().position(|t| *t == self.tab).unwrap_or(0) as i64;
                let n = (i - d.signum() as i64).clamp(0, list.len() as i64 - 1);
                self.pick(list[n as usize], cx);
            }
            Event::Wheel(p, d) => {
                if !self.touch.wheel(*p, *d, &self.hits, out) && !self.index {
                    self.tabs.get(self.tab).wheel(*p, *d);
                }
            }
            Event::Key(..) | Event::Text(_) | Event::Shortcut(..) => {
                if self.index || !self.tabs.get(self.tab).key(&e, cx, out) {
                    self.card_key(&e, cx);
                }
            }
            _ => {}
        }
        if let Some((id, p)) = clicked {
            match id.0 {
                "tab" => {
                    if let Some(t) = card::visible(cx).get(id.1 as usize) {
                        self.pick(*t, cx);
                    }
                }
                "index" => {
                    self.index = !self.index;
                    self.tabs.get(self.tab).blur();
                }
                "pin" => self.pinned = !self.pinned,
                _ => self.tabs.get(self.tab).click(id, p, cx, out),
            }
        }
        if let Some(t) = out.go.take() {
            self.go(t, cx);
        }
        // Things that need the screen, or bring up another window, send the card away.
        let leaves = |a: &Action| {
            use Action::*;
            matches!(
                a,
                OpenSite(_) | Launch(_) | Screenshot | Snip | PickColor | ToggleRecording | OpenSettings(_) | MediaOpenApp | UseClip { paste: true, .. } | FocusProcess(_)
            )
        };
        if out.actions.iter().any(leaves) {
            self.shut();
        }
    }
    pub(crate) fn card_key(&mut self, e: &Event, cx: &Cx) {
        let step = match e {
            Event::Key(Key::Escape, _) if self.index => {
                self.index = false;
                return;
            }
            Event::Key(Key::Escape, _) => return self.shut(),
            Event::Key(Key::Left, _) => -1,
            Event::Key(Key::Right, _) => 1,
            _ => return,
        };
        let list = card::visible(cx);
        let i = list.iter().position(|t| *t == self.tab).unwrap_or(0) as i64;
        self.pick(list[(i + step).rem_euclid(list.len() as i64) as usize], cx);
    }
    pub(crate) fn on_banner(&mut self, e: &Event, cx: &Cx, out: &mut Out) {
        match e {
            Event::Move(p) => self.touch.moved(self.local(*p, cx), &self.hits, out),
            Event::Down(p, Button::Left) | Event::DoubleClick(p) => {
                self.touch.down(self.local(*p, cx), &self.hits, out);
            }
            Event::Up(p, Button::Left) => {
                let on_button = self.touch.busy();
                self.touch.up(self.local(*p, cx), &self.hits, out);
                let t = match &self.face {
                    Face::Banner(Banner::Claude { .. }) if self.hit(*p, cx) => {
                        self.notice = None;
                        self.open_on(Tab::Claude, false, cx);
                        return;
                    }
                    Face::Banner(Banner::Toast(t)) => t,
                    _ => return,
                };
                if on_button || t.kind != ToastKind::Notification || !self.hit(*p, cx) {
                    return;
                }
                // A click on a notification does what the notification offers, or shows the list.
                let n = cx.state.notifications.iter().find(|n| n.title == t.title && n.body == t.body);
                match n.and_then(|n| n.action.clone()) {
                    Some(a) => out.push(a),
                    None => self.asked = Some(Tab::Notifications),
                }
            }
            _ => {}
        }
    }
    pub(crate) fn on_pill(&mut self, e: &Event, cx: &Cx, out: &mut Out) {
        match e {
            Event::Down(p, Button::Left) if self.hit(*p, cx) => self.start(cx),
            Event::Down(_, Button::Middle) if cx.state.media.is_some() => out.push(Action::MediaPlayPause),
            Event::Wheel(_, d) => out.push(Action::SetVolume((cx.state.audio.volume + d.signum() * 0.02).clamp(0., 1.))),
            _ => {}
        }
    }
}
