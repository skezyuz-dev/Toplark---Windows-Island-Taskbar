//! Radios, network, night light, do-not-disturb, power plans and batteries.
use crate::ctx::Ctx;
use crate::logic::blobs;
use crate::util::*;
use crate::{battery, launch, power};
use toplark_model::{Battery, BatteryKind, Controls, ToastKind, Update};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::Duration;
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Foundation::TypedEventHandler;
use windows::Networking::Connectivity::{NetworkInformation, NetworkStatusChangedEventHandler};
use windows::Win32::System::Registry::*;

pub enum Msg {
    /// Charger, battery level or power plan changed.
    Power,
    /// A device came or went.
    Hardware,
    Network,
    Radios,
    /// A watched setting in the registry changed.
    Settings,
    /// From the brightness thread, which knows the displays.
    Brightness(Option<f32>),
    ToggleWifi,
    ToggleBluetooth,
    ToggleNightLight,
    ToggleFocus,
    Plan(String),
    Quit,
}

const CLOUD: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\CloudStore\\Store\\DefaultAccount\\Current";
const NIGHT: &str = "windows.data.bluelightreduction.bluelightreductionstate";
const QUIET: &str = "windows.data.donotdisturb.quiethourssettings";

struct Service {
    ctx: Arc<Ctx>,
    tx: Sender<Msg>,
    radios: Vec<(Radio, i64)>,
    c: Controls,
    sent: Option<Controls>,
    batteries: Option<Vec<Battery>>,
}

pub fn run(ctx: Arc<Ctx>, tx: Sender<Msg>, rx: Receiver<Msg>) {
    let _com = Com::mta();
    let t = tx.clone();
    // The handler lives as long as the process; its queue simply closes with this thread.
    let _ = NetworkInformation::NetworkStatusChanged(&NetworkStatusChangedEventHandler::new(move |_| {
        let _ = t.send(Msg::Network);
        Ok(())
    }));
    watch_settings(tx.clone());
    let mut s = Service { ctx, tx, radios: vec![], c: Controls::default(), sent: None, batteries: None };
    s.c.power_plans = power::plans();
    s.network();
    s.settings();
    s.publish();
    s.batteries();
    s.radios();
    s.publish();
    let mut hardware = false;
    loop {
        // Bluetooth gadgets announce connecting but not every battery step.
        match rx.recv_timeout(Duration::from_secs(if hardware { 2 } else { 180 })) {
            Ok(Msg::Hardware) => {
                hardware = true;
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {
                if std::mem::take(&mut hardware) {
                    s.radios();
                }
                s.batteries();
                s.settings();
            }
            Ok(Msg::Quit) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(m) => s.handle(m),
        }
        s.publish();
    }
}

impl Service {
    fn publish(&mut self) {
        if self.sent.as_ref() != Some(&self.c) {
            self.sent = Some(self.c.clone());
            self.ctx.tx.send(Update::Controls(self.c.clone()));
        }
    }

    fn handle(&mut self, m: Msg) {
        match m {
            Msg::Power => {
                self.batteries();
                self.c.power_plans = power::plans();
            }
            Msg::Network => self.network(),
            Msg::Radios => {
                self.read_radios();
                self.network();
            }
            Msg::Settings => self.settings(),
            Msg::Brightness(b) => self.c.brightness = b,
            Msg::ToggleWifi => self.toggle_radio(RadioKind::WiFi, "Wi-Fi", "ms-settings:network-wifi"),
            Msg::ToggleBluetooth => self.toggle_radio(RadioKind::Bluetooth, "Bluetooth", "ms-settings:bluetooth"),
            Msg::ToggleNightLight => self.toggle_night_light(),
            Msg::ToggleFocus => self.toggle_focus(),
            Msg::Plan(id) => {
                if !power::set(&id) {
                    self.ctx.info("Could not change the power mode", "");
                }
                self.c.power_plans = power::plans();
            }
            Msg::Hardware | Msg::Quit => {}
        }
    }

    fn radios(&mut self) {
        let list = wait(Radio::GetRadiosAsync(), 4.);
        for (r, t) in self.radios.drain(..) {
            let _ = r.RemoveStateChanged(t);
        }
        for r in list.into_iter().flatten() {
            let tx = self.tx.clone();
            let t = r.StateChanged(&TypedEventHandler::new(move |_, _| {
                let _ = tx.send(Msg::Radios);
                Ok(())
            }));
            if let Ok(t) = t {
                self.radios.push((r, t));
            }
        }
        self.read_radios();
    }
    fn radio(&self, kind: RadioKind) -> Option<&Radio> {
        self.radios.iter().map(|r| &r.0).find(|r| r.Kind() == Ok(kind))
    }
    fn read_radios(&mut self) {
        let on = |k| self.radio(k).and_then(|r| r.State().ok()).map(|s| s == RadioState::On);
        (self.c.wifi, self.c.bluetooth) = (on(RadioKind::WiFi), on(RadioKind::Bluetooth));
    }
    fn toggle_radio(&mut self, kind: RadioKind, name: &str, page: &str) {
        let done = self.radio(kind).is_some_and(|r| {
            let to = if r.State() == Ok(RadioState::On) { RadioState::Off } else { RadioState::On };
            wait(Radio::RequestAccessAsync(), 20.) == Some(RadioAccessStatus::Allowed) && wait(r.SetStateAsync(to), 8.) == Some(RadioAccessStatus::Allowed)
        });
        self.read_radios();
        if !done {
            self.ctx.info(format!("Windows did not switch {name}"), "Opening Settings instead.");
            launch::uri(page);
        }
    }

    fn network(&mut self) {
        (self.c.wifi_name, self.c.ethernet) = (String::new(), false);
        let Ok(p) = NetworkInformation::GetInternetConnectionProfile() else { return };
        if p.IsWlanConnectionProfile() == Ok(true) {
            // The profile name is the network's name, and unlike the SSID it needs no location permission.
            self.c.wifi_name = p.ProfileName().map(|n| n.to_string()).unwrap_or_default();
        } else {
            const ETHERNET: u32 = 6;
            self.c.ethernet = p.NetworkAdapter().and_then(|a| a.IanaInterfaceType()) == Ok(ETHERNET);
        }
    }

    fn settings(&mut self) {
        self.c.night_light = night_blob().and_then(|b| blobs::night_light_on(&b));
        self.c.focus_assist = quiet_now();
    }
    fn toggle_night_light(&mut self) {
        let done = night_blob()
            .and_then(|b| blobs::toggle_night_light(&b, unix()))
            .is_some_and(|b| reg::write_binary(HKEY_CURRENT_USER, &night_path(), "Data", &b));
        if !done {
            launch::uri("ms-settings:nightlight");
        }
        self.settings();
    }
    /// Windows has no official switch. We change its saved setting, check that it took effect, and otherwise put it back.
    fn toggle_focus(&mut self) {
        let done = quiet_now().is_some_and(|on| {
            quiet_paths().into_iter().any(|p| {
                let Some(old) = reg::bytes(HKEY_CURRENT_USER, &p, "Data") else { return false };
                let Some(new) = blobs::set_quiet_hours(&old, !on, unix()) else { return false };
                if !reg::write_binary(HKEY_CURRENT_USER, &p, "Data", &new) {
                    return false;
                }
                for _ in 0..10 {
                    std::thread::sleep(Duration::from_millis(100));
                    if quiet_now() == Some(!on) {
                        return true;
                    }
                }
                reg::write_binary(HKEY_CURRENT_USER, &p, "Data", &old);
                false
            })
        });
        if !done {
            launch::uri(if windows_build().0 >= 22000 { "ms-settings:notifications" } else { "ms-settings:quiethours" });
        }
        self.settings();
    }

    fn batteries(&mut self) {
        let v = battery::all();
        if self.batteries.as_ref() == Some(&v) {
            return;
        }
        if let Some(old) = &self.batteries {
            let n = self.ctx.cfg().notifications.clone();
            for b in &v {
                let before = old.iter().find(|o| o.name == b.name);
                let toast = match before {
                    Some(o) if b.kind == BatteryKind::Pc && o.charging != b.charging => {
                        n.battery_popup.then_some((if b.charging { "Plugged in" } else { "On battery" }, String::new()))
                    }
                    Some(o) if !b.charging && [20, 10, 5].iter().any(|l| o.percent > *l && b.percent <= *l) => {
                        n.battery_popup.then(|| ("Battery low", if b.kind == BatteryKind::Pc { String::new() } else { b.name.clone() }))
                    }
                    None if b.kind != BatteryKind::Pc => n.device_popup.then(|| ("Connected", b.name.clone())),
                    _ => None,
                };
                if let Some((title, body)) = toast {
                    self.ctx.toast(ToastKind::Battery(b.percent, b.charging), title, body);
                }
            }
        }
        self.batteries = Some(v.clone());
        self.ctx.tx.send(Update::Batteries(v));
    }
}

fn unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}
fn night_path() -> String {
    format!("{CLOUD}\\default${NIGHT}\\{NIGHT}")
}
fn night_blob() -> Option<Vec<u8>> {
    reg::bytes(HKEY_CURRENT_USER, &night_path(), "Data")
}
fn quiet_paths() -> Vec<String> {
    reg::subkeys(HKEY_CURRENT_USER, CLOUD).into_iter().filter(|k| k.ends_with(QUIET)).map(|k| format!("{CLOUD}\\{k}\\{QUIET}")).collect()
}

/// Do-not-disturb state from the shell's own notification channel: 0 off, 1 priority only, 2 alarms only.
fn quiet_now() -> Option<bool> {
    const QUIET_HOURS_PROFILE: u64 = 0x0D83_063E_A3BF_1C75;
    type Query = unsafe extern "system" fn(*const u64, *const (), *const (), *mut u32, *mut u32, *mut u32) -> i32;
    let f = system_proc("ntdll.dll", c"NtQueryWnfStateData")?;
    let (mut stamp, mut value, mut size) = (0u32, 0u32, 4u32);
    // SAFETY: the signature as published by many reverse-engineering efforts; the buffer is the 4 bytes announced.
    let r = unsafe { std::mem::transmute::<_, Query>(f)(&QUIET_HOURS_PROFILE, std::ptr::null(), std::ptr::null(), &mut stamp, &mut value, &mut size) };
    (r == 0 && size == 4).then_some(value != 0)
}

/// Sleeps until one of the settings we show is changed elsewhere.
fn watch_settings(tx: Sender<Msg>) {
    use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
    spawn("settings-watch", move || {
        let Some(k) = reg::open(HKEY_CURRENT_USER, CLOUD, KEY_NOTIFY) else { return };
        // SAFETY: event and key live as long as the loop; each round re-arms the one-shot notification.
        unsafe {
            let Ok(e) = CreateEventW(None, false, false, None) else { return };
            let e = OwnedHandle(e);
            loop {
                if RegNotifyChangeKeyValue(k.0, true, REG_NOTIFY_CHANGE_LAST_SET, Some(e.0), true).is_err() {
                    return;
                }
                WaitForSingleObject(e.0, INFINITE);
                // Settings writes this area in bursts.
                std::thread::sleep(Duration::from_millis(400));
                if tx.send(Msg::Settings).is_err() {
                    return;
                }
            }
        }
    });
}
