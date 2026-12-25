//! Volumes, devices, per-app sessions and who is using the microphone.
use crate::audio_events::*;
use crate::ctx::Ctx;
use crate::util::*;
use crate::{icons, policy, process};
use toplark_model::{AppVolume, Audio, Call, Device, ToastKind, Update};
use std::collections::HashMap;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::core::{Interface, GUID};
use windows::Win32::Devices::Properties::DEVPKEY_Device_FriendlyName;
use windows::Win32::Foundation::{PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL, STGM_READ};

/// Marks changes we made ourselves, so they do not pop up a volume banner.
pub const OURS: GUID = GUID::from_u128(0x7e1c_9d52_0b1f_4c58_9a53_50455243480a);

pub enum Msg {
    VolumeChanged { mic: bool, volume: f32, muted: bool, ours: bool },
    Devices,
    Sessions,
    /// Levels were switched on or off, or settings changed.
    Refresh,
    SetVolume(f32),
    ToggleMute,
    SetApp(u32, f32),
    ToggleApp(u32),
    Output(String),
    Input(String),
    MicVolume(f32),
    ToggleMic,
    Quit,
}

struct Endpoint {
    dev: IMMDevice,
    vol: IAudioEndpointVolume,
    cb: IAudioEndpointVolumeCallback,
}
impl Endpoint {
    fn new(dev: IMMDevice, mic: bool, tx: &Sender<Msg>) -> Option<Endpoint> {
        // SAFETY: COM calls on this thread; the callback is unregistered in Drop.
        unsafe {
            let vol: IAudioEndpointVolume = dev.Activate(CLSCTX_ALL, None).ok()?;
            let cb: IAudioEndpointVolumeCallback = OnVolume { tx: tx.clone(), mic }.into();
            vol.RegisterControlChangeNotify(&cb).ok()?;
            Some(Endpoint { dev, vol, cb })
        }
    }
    fn read(&self) -> (f32, bool) {
        // SAFETY: plain getters.
        unsafe { (self.vol.GetMasterVolumeLevelScalar().unwrap_or(0.), self.vol.GetMute().is_ok_and(|m| m.as_bool())) }
    }
    fn peak(&self) -> f32 {
        // SAFETY: plain getters; the meter is released right away.
        unsafe { self.dev.Activate::<IAudioMeterInformation>(CLSCTX_ALL, None).and_then(|m| m.GetPeakValue()).unwrap_or(0.) }
    }
}
impl Drop for Endpoint {
    fn drop(&mut self) {
        // SAFETY: registered in `new`.
        unsafe {
            let _ = self.vol.UnregisterControlChangeNotify(&self.cb);
        }
    }
}

/// Announces new sessions of one device.
struct Watch {
    id: String,
    m: IAudioSessionManager2,
    cb: IAudioSessionNotification,
    capture: bool,
}
impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: registered when created.
        unsafe {
            let _ = self.m.UnregisterSessionNotification(&self.cb);
        }
    }
}

struct Sess {
    c: IAudioSessionControl2,
    cb: IAudioSessionEvents,
    pid: u32,
    system: bool,
    capture: bool,
}
impl Drop for Sess {
    fn drop(&mut self) {
        // SAFETY: registered when created.
        unsafe {
            let _ = self.c.UnregisterAudioSessionNotification(&self.cb);
        }
    }
}

struct Service {
    ctx: Arc<Ctx>,
    tx: Sender<Msg>,
    e: IMMDeviceEnumerator,
    out: Option<Endpoint>,
    mic: Option<Endpoint>,
    watches: Vec<Watch>,
    sessions: HashMap<String, Sess>,
    /// Mute state of each microphone before we muted them all.
    before_mute: Option<HashMap<String, bool>>,
    a: Audio,
    sent: Audio,
    call: Option<Call>,
    /// No banner for the first reading or a device change.
    announce: bool,
}

pub fn run(ctx: Arc<Ctx>, tx: Sender<Msg>, rx: Receiver<Msg>) {
    let _com = Com::mta();
    // SAFETY: COM is initialised; the class exists on every Windows with sound support.
    let e: IMMDeviceEnumerator = match unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) } {
        Ok(e) => e,
        Err(err) => {
            eprintln!("toplark: no sound system: {err}");
            return;
        }
    };
    let on_devices: IMMNotificationClient = OnDevices(tx.clone()).into();
    // SAFETY: unregistered below before the callback object goes away.
    unsafe {
        let _ = e.RegisterEndpointNotificationCallback(&on_devices);
    }
    let mut s = Service {
        ctx,
        tx,
        e: e.clone(),
        out: None,
        mic: None,
        watches: vec![],
        sessions: HashMap::new(),
        before_mute: None,
        a: Audio::default(),
        sent: Audio::default(),
        call: None,
        announce: false,
    };
    s.devices();
    s.sessions();
    s.publish();
    s.announce = true;
    'main: loop {
        let metering = s.ctx.levels.load(Relaxed);
        let first = if metering { rx.recv_timeout(Duration::from_millis(66)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
        let (mut devices, mut sessions) = (false, false);
        let mut next = match first {
            Ok(m) => Some(m),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // Windows reports one change many times over; answer a burst once.
        if matches!(next, Some(Msg::Devices | Msg::Sessions)) {
            std::thread::sleep(Duration::from_millis(40));
        }
        while let Some(m) = next.take().or_else(|| rx.try_recv().ok()) {
            match m {
                Msg::Quit => break 'main,
                Msg::Devices => devices = true,
                Msg::Sessions => sessions = true,
                m => s.handle(m),
            }
        }
        if devices {
            s.devices();
        }
        if devices || sessions {
            s.sessions();
        }
        let on = s.ctx.levels.load(Relaxed);
        s.a.mic_level = if on { s.mic.as_ref().map_or(0., Endpoint::peak) } else { 0. };
        s.a.out_level = if on { s.out.as_ref().map_or(0., Endpoint::peak) } else { 0. };
        s.publish();
    }
    // SAFETY: pairs the registration above.
    unsafe {
        let _ = e.UnregisterEndpointNotificationCallback(&on_devices);
    }
}

fn device_id(d: &IMMDevice) -> String {
    // SAFETY: the string is ours to free.
    unsafe { d.GetId() }.map(take_pwstr).unwrap_or_default()
}
fn device_name(d: &IMMDevice) -> String {
    let key = PROPERTYKEY { fmtid: DEVPKEY_Device_FriendlyName.fmtid, pid: DEVPKEY_Device_FriendlyName.pid };
    // SAFETY: the PROPVARIANT frees itself.
    unsafe { d.OpenPropertyStore(STGM_READ).and_then(|p| p.GetValue(&key)) }.map(|v| v.to_string()).unwrap_or_default()
}

impl Service {
    fn list(&self, flow: EDataFlow) -> Vec<IMMDevice> {
        // SAFETY: plain COM enumeration.
        unsafe {
            let Ok(c) = self.e.EnumAudioEndpoints(flow, DEVICE_STATE_ACTIVE) else { return vec![] };
            (0..c.GetCount().unwrap_or(0)).filter_map(|i| c.Item(i).ok()).collect()
        }
    }

    fn devices(&mut self) {
        let describe = |flow, mic: bool| {
            // SAFETY: fails cleanly when there is no such device.
            let def = unsafe { self.e.GetDefaultAudioEndpoint(flow, eConsole) }.ok();
            let def_id = def.as_ref().map(device_id).unwrap_or_default();
            let all: Vec<Device> = self
                .list(flow)
                .iter()
                .map(|d| {
                    let id = device_id(d);
                    Device { name: device_name(d), selected: id == def_id, id }
                })
                .collect();
            (def.and_then(|d| Endpoint::new(d, mic, &self.tx)), all)
        };
        let (out, outputs) = describe(eRender, false);
        let (mic, inputs) = describe(eCapture, true);
        let selected = |v: &[Device]| v.iter().find(|d| d.selected).map(|d| (d.id.clone(), d.name.clone()));
        let (old, new) = (selected(&self.a.outputs), selected(&outputs));
        if old != new {
            self.ctx.output_gen.fetch_add(1, Relaxed);
            self.ctx.spectrum.notify();
            if let (true, Some((_, name))) = (self.announce && old.is_some() && self.ctx.cfg().notifications.device_popup, new) {
                self.ctx.toast(ToastKind::Device, name, "Sound output");
            }
        }
        (self.out, self.mic, self.a.outputs, self.a.inputs) = (out, mic, outputs, inputs);
        (self.a.volume, self.a.muted) = self.out.as_ref().map_or((0., false), Endpoint::read);
        (self.a.mic_volume, self.a.mic_muted) = self.mic.as_ref().map_or((0., false), Endpoint::read);
        // A microphone plugged in while everything is muted must not be live.
        if self.before_mute.is_some() {
            self.mute_all_mics();
        }

        let mut watches = vec![];
        for (flow, capture) in [(eRender, false), (eCapture, true)] {
            for d in self.list(flow) {
                let id = device_id(&d);
                // Apps list the default output; calls may use any microphone.
                if !capture && !self.a.outputs.iter().any(|o| o.selected && o.id == id) {
                    continue;
                }
                if let Some(i) = self.watches.iter().position(|w| w.id == id) {
                    watches.push(self.watches.swap_remove(i));
                    continue;
                }
                let cb: IAudioSessionNotification = OnNewSession(self.tx.clone()).into();
                // SAFETY: unregistered in Watch::drop.
                unsafe {
                    if let Ok(m) = d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None) {
                        let _ = m.RegisterSessionNotification(&cb);
                        watches.push(Watch { id, m, cb, capture });
                    }
                }
            }
        }
        self.watches = watches;
    }

    fn sessions(&mut self) {
        let mut fresh = HashMap::new();
        for w in &self.watches {
            // SAFETY: COM enumeration on this thread; event objects are unregistered in Sess::drop.
            unsafe {
                let Ok(list) = w.m.GetSessionEnumerator() else { continue };
                for i in 0..list.GetCount().unwrap_or(0) {
                    let Ok(c) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                    if c.GetState().is_ok_and(|s| s == AudioSessionStateExpired) {
                        continue;
                    }
                    let Ok(id) = c.GetSessionInstanceIdentifier().map(take_pwstr) else { continue };
                    let key = format!("{}{id}", if w.capture { "c" } else { "r" });
                    if let Some(s) = self.sessions.remove(&key) {
                        fresh.insert(key, s);
                        continue;
                    }
                    let cb: IAudioSessionEvents = OnSession(self.tx.clone()).into();
                    let _ = c.RegisterAudioSessionNotification(&cb);
                    let system = c.IsSystemSoundsSession() == S_OK;
                    let pid = if system { 0 } else { c.GetProcessId().unwrap_or(0) };
                    fresh.insert(key, Sess { c, cb, pid, system, capture: w.capture });
                }
            }
        }
        self.sessions = fresh;

        let me = std::process::id();
        let mut apps: Vec<AppVolume> = vec![];
        let (mut sounding, mut caller) = (false, None);
        // A fixed order, so a program with two sessions always shows the same one.
        let mut all: Vec<(&String, &Sess)> = self.sessions.iter().collect();
        all.sort_by_key(|s| s.0);
        for (_, s) in all {
            // SAFETY: plain getters.
            let active = unsafe { s.c.GetState() }.is_ok_and(|s| s == AudioSessionStateActive);
            if s.capture {
                if active && s.pid != me && s.pid != 0 {
                    caller = caller.or(Some(s.pid));
                }
                continue;
            }
            sounding |= active && s.pid != me;
            if s.pid == me || apps.iter().any(|a| a.pid == s.pid) || (s.pid == 0 && !s.system) {
                continue;
            }
            let Some(v) = cast::<ISimpleAudioVolume>(&s.c) else { continue };
            let path = process::path(s.pid);
            if path.is_none() && !s.system {
                continue;
            }
            // SAFETY: plain getters.
            let (volume, muted) = unsafe { (v.GetMasterVolume().unwrap_or(1.), v.GetMute().is_ok_and(|m| m.as_bool())) };
            let (name, icon) = match &path {
                Some(p) => (process::friendly_name(p), icons::of_path(p)),
                None => ("System sounds".into(), None),
            };
            apps.push(AppVolume { pid: s.pid, name, icon, volume, muted });
        }
        apps.sort_by(|a, b| (a.pid == 0, a.name.to_lowercase(), a.pid).cmp(&(b.pid == 0, b.name.to_lowercase(), b.pid)));
        self.a.apps = apps;
        if self.ctx.sounding.swap(sounding, Relaxed) != sounding {
            self.ctx.spectrum.notify();
        }

        let app = caller.and_then(process::path).map(|p| process::friendly_name(&p));
        if app != self.call.as_ref().map(|c| c.app.clone()) {
            // Keep the clock running when only the reporting process of one call changed.
            let since = self.call.as_ref().map_or_else(Instant::now, |c| c.since);
            self.call = app.map(|app| Call { app, since });
            self.ctx.tx.send(Update::Call(self.call.clone()));
        }
    }

    fn publish(&mut self) {
        let near = |a: f32, b: f32| (a - b).abs() < 0.01;
        let quiet = near(self.a.mic_level, self.sent.mic_level) && near(self.a.out_level, self.sent.out_level);
        let levelled = Audio { mic_level: self.sent.mic_level, out_level: self.sent.out_level, ..self.a.clone() };
        if !quiet || levelled != self.sent {
            self.sent = self.a.clone();
            self.ctx.tx.send(Update::Audio(self.a.clone()));
        }
    }

    fn handle(&mut self, m: Msg) {
        // SAFETY (all blocks below): COM setters on this thread with a live event-context GUID.
        match m {
            Msg::VolumeChanged { mic: true, volume, muted, .. } => (self.a.mic_volume, self.a.mic_muted) = (volume, muted),
            Msg::VolumeChanged { volume, muted, ours, .. } => {
                let changed = (self.a.volume - volume).abs() > 0.004 || self.a.muted != muted;
                (self.a.volume, self.a.muted) = (volume, muted);
                if changed && !ours && self.announce && self.ctx.cfg().notifications.volume_popup {
                    self.ctx.toast(ToastKind::Volume(if muted { 0. } else { volume }), if muted { "Muted" } else { "Volume" }, "");
                }
            }
            Msg::SetVolume(v) => {
                if let Some(o) = &self.out {
                    let v = clamp01(v);
                    unsafe {
                        let _ = o.vol.SetMasterVolumeLevelScalar(v, &OURS);
                        if v > 0. && self.a.muted {
                            let _ = o.vol.SetMute(false, &OURS);
                        }
                    }
                }
            }
            Msg::ToggleMute => {
                if let Some(o) = &self.out {
                    let _ = unsafe { o.vol.SetMute(!o.read().1, &OURS) };
                }
            }
            Msg::SetApp(pid, v) => self.each_session(pid, |s| {
                let _ = unsafe { s.SetMasterVolume(clamp01(v), &OURS) };
            }),
            Msg::ToggleApp(pid) => {
                let to = !self.a.apps.iter().any(|a| a.pid == pid && a.muted);
                self.each_session(pid, |s| {
                    let _ = unsafe { s.SetMute(to, &OURS) };
                });
            }
            Msg::Output(id) | Msg::Input(id) => {
                if !policy::set_default_device(&id) {
                    self.ctx.info("Could not switch the device", "Windows refused the change.");
                }
            }
            Msg::MicVolume(v) => {
                if let Some(m) = &self.mic {
                    let _ = unsafe { m.vol.SetMasterVolumeLevelScalar(clamp01(v), &OURS) };
                }
            }
            Msg::ToggleMic => self.toggle_mic(),
            Msg::Refresh | Msg::Devices | Msg::Sessions | Msg::Quit => {}
        }
    }

    fn each_session(&self, pid: u32, f: impl Fn(&ISimpleAudioVolume)) {
        for s in self.sessions.values().filter(|s| !s.capture && s.pid == pid) {
            if let Some(v) = cast::<ISimpleAudioVolume>(&s.c) {
                f(&v);
            }
        }
    }

    fn mics(&self) -> Vec<(String, IAudioEndpointVolume)> {
        // SAFETY: plain activation.
        self.list(eCapture).into_iter().filter_map(|d| Some((device_id(&d), unsafe { d.Activate(CLSCTX_ALL, None) }.ok()?))).collect()
    }
    fn mute_all_mics(&mut self) {
        for (id, v) in self.mics() {
            // SAFETY: plain getter and setter.
            unsafe {
                let was = v.GetMute().is_ok_and(|m| m.as_bool());
                self.before_mute.get_or_insert_default().entry(id).or_insert(was);
                let _ = v.SetMute(true, &OURS);
            }
        }
        self.a.mic_muted = self.mic.is_some();
    }
    /// Mutes every microphone at the device, which every program obeys, and later puts each back as it was.
    fn toggle_mic(&mut self) {
        let Some(mic) = &self.mic else {
            self.ctx.info("No microphone", "Windows reports no recording device.");
            return;
        };
        let mute = !mic.read().1;
        if mute {
            self.before_mute = None;
            self.mute_all_mics();
        } else {
            let before = self.before_mute.take().unwrap_or_default();
            let default = device_id(&mic.dev);
            for (id, v) in self.mics() {
                if id == default || !before.get(&id).copied().unwrap_or(false) {
                    // SAFETY: plain setter.
                    let _ = unsafe { v.SetMute(false, &OURS) };
                }
            }
            self.a.mic_muted = false;
        }
        self.ctx.toast(ToastKind::Mic(mute), if mute { "Microphone off" } else { "Microphone on" }, if mute { "Muted in every app" } else { "" });
    }
}

fn clamp01(v: f32) -> f32 {
    if v.is_finite() { v.clamp(0., 1.) } else { 0. }
}
