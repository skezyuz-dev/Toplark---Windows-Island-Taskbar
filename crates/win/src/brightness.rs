//! Screen brightness: built-in panels through WMI, monitors through DDC/CI.
use crate::controls;
use crate::ctx::Ctx;
use crate::util::*;
use toplark_model::ToastKind;
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use windows::core::{w, BOOL, BSTR, PCWSTR};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
use windows::Win32::System::Com::*;
use windows::Win32::System::Rpc::{RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::System::Wmi::*;

pub enum Msg {
    /// 0..=1
    Set(f32),
    Displays,
    /// The panel reports a new value (keyboard keys, Settings, ambient light), 0..=100.
    Panel(u8),
    Quit,
}

/// Keeps a dimmed screen readable.
const FLOOR: f32 = 0.01;

struct Monitors(Vec<(PHYSICAL_MONITOR, u32, u32, u32)>);
impl Monitors {
    /// Asks every monitor for its range, which takes about 50 ms each.
    fn find() -> Monitors {
        unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
            // SAFETY: `l` is the vector below.
            unsafe { (*(l.0 as *mut Vec<HMONITOR>)).push(m) };
            true.into()
        }
        let mut all: Vec<HMONITOR> = vec![];
        let mut v = vec![];
        // SAFETY: arrays are sized by the count call; handles are destroyed in Drop or right here.
        unsafe {
            let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize));
            for m in all {
                let mut n = 0;
                if GetNumberOfPhysicalMonitorsFromHMONITOR(m, &mut n).is_err() || n == 0 || n > 16 {
                    continue;
                }
                let mut p = vec![PHYSICAL_MONITOR::default(); n as usize];
                if GetPhysicalMonitorsFromHMONITOR(m, &mut p).is_err() {
                    continue;
                }
                for p in p {
                    let (mut lo, mut cur, mut hi) = (0, 0, 0);
                    if GetMonitorBrightness(p.hPhysicalMonitor, &mut lo, &mut cur, &mut hi) != 0 && hi > lo {
                        v.push((p, lo, cur, hi));
                    } else {
                        let _ = DestroyPhysicalMonitors(&[p]);
                    }
                }
            }
        }
        Monitors(v)
    }
    fn get(&self) -> Option<f32> {
        self.0.first().map(|(_, lo, cur, hi)| cur.saturating_sub(*lo) as f32 / (hi - lo) as f32)
    }
    fn set(&mut self, v: f32) {
        for (p, lo, cur, hi) in &mut self.0 {
            let to = *lo + ((*hi - *lo) as f32 * v).round() as u32;
            if to != *cur {
                // SAFETY: handle owned by self.
                unsafe { SetMonitorBrightness(p.hPhysicalMonitor, to) };
                *cur = to;
            }
        }
    }
}
impl Drop for Monitors {
    fn drop(&mut self) {
        for (p, ..) in &self.0 {
            // SAFETY: opened in `find`.
            unsafe {
                let _ = DestroyPhysicalMonitors(&[*p]);
            }
        }
    }
}

fn wmi() -> Option<IWbemServices> {
    // SAFETY: standard WMI connection, used on this thread only.
    unsafe {
        let l: IWbemLocator = CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let s = l.ConnectServer(&BSTR::from("ROOT\\WMI"), &BSTR::new(), &BSTR::new(), &BSTR::new(), 0, &BSTR::new(), None).ok()?;
        CoSetProxyBlanket(&s, RPC_C_AUTHN_WINNT, RPC_C_AUTHZ_NONE, PCWSTR::null(), RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE, None, EOAC_NONE).ok()?;
        Some(s)
    }
}
fn query(s: &IWbemServices, q: &str) -> Vec<IWbemClassObject> {
    // SAFETY: forward-only enumeration with a time limit per object.
    unsafe {
        let Ok(e) = s.ExecQuery(&BSTR::from("WQL"), &BSTR::from(q), WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None) else { return vec![] };
        let mut out = vec![];
        loop {
            let (mut o, mut n) = ([None], 0);
            if e.Next(3000, &mut o, &mut n).is_err() || n == 0 {
                return out;
            }
            out.extend(o.into_iter().flatten());
        }
    }
}
fn field(o: &IWbemClassObject, name: PCWSTR) -> Option<VARIANT> {
    let mut v = VARIANT::default();
    // SAFETY: the VARIANT frees itself.
    unsafe { o.Get(name, 0, &mut v, None, None) }.ok()?;
    Some(v)
}
fn number(o: &IWbemClassObject, name: PCWSTR) -> Option<u8> {
    let v = field(o, name)?;
    u16::try_from(&v).ok().map(|n| n.min(100) as u8).or_else(|| i32::try_from(&v).ok().map(|n| n.clamp(0, 100) as u8))
}
fn panel_value(s: &IWbemServices) -> Option<u8> {
    query(s, "SELECT CurrentBrightness FROM WmiMonitorBrightness WHERE Active = TRUE").first().and_then(|o| number(o, w!("CurrentBrightness")))
}
fn set_panel(s: &IWbemServices, v: u8) -> Option<()> {
    let class = BSTR::from("WmiMonitorBrightnessMethods");
    // SAFETY: objects stay on this thread; out pointers are valid.
    unsafe {
        let (mut def, mut sig) = (None, None);
        s.GetObject(&class, WBEM_FLAG_RETURN_WBEM_COMPLETE, None, Some(&mut def), None).ok()?;
        def?.GetMethod(w!("WmiSetBrightness"), 0, &mut sig, std::ptr::null_mut()).ok()?;
        let args = sig?.SpawnInstance(0).ok()?;
        args.Put(w!("Timeout"), 0, &VARIANT::from(0i32), 0).ok()?;
        args.Put(w!("Brightness"), 0, &VARIANT::from(v), 0).ok()?;
        for o in query(s, "SELECT * FROM WmiMonitorBrightnessMethods WHERE Active = TRUE") {
            let path = BSTR::try_from(&field(&o, w!("__PATH"))?).ok()?;
            let _ = s.ExecMethod(&path, &BSTR::from("WmiSetBrightness"), WBEM_FLAG_RETURN_WBEM_COMPLETE, None, &args, None, None);
        }
    }
    Some(())
}

/// Reports changes of the built-in panel. Needs its own thread because the wait has no other way out.
fn watch_panel(tx: Sender<Msg>) {
    spawn("panel-watch", move || {
        let _com = Com::mta();
        let Some(s) = wmi() else { return };
        // SAFETY: a blocking wait on this thread's own enumerator.
        unsafe {
            let q = BSTR::from("SELECT * FROM WmiMonitorBrightnessEvent");
            let Ok(e) = s.ExecNotificationQuery(&BSTR::from("WQL"), &q, WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY, None) else { return };
            loop {
                let (mut o, mut n) = ([None], 0);
                if e.Next(WBEM_INFINITE, &mut o, &mut n).is_err() || n == 0 {
                    return;
                }
                if let Some(v) = o[0].as_ref().and_then(|o| number(o, w!("Brightness"))) {
                    if tx.send(Msg::Panel(v)).is_err() {
                        return;
                    }
                }
            }
        }
    });
}

pub fn run(ctx: Arc<Ctx>, tx: Sender<Msg>, rx: Receiver<Msg>) {
    let _com = Com::mta();
    let services = wmi();
    let mut panel = services.as_ref().and_then(panel_value);
    if panel.is_some() {
        watch_panel(tx);
    }
    let mut mons = Monitors::find();
    let mut told = None;
    let mut set_at = f64::MIN;
    loop {
        let level = panel.map(|p| p as f32 / 100.).or_else(|| mons.get());
        if level != told {
            told = level;
            let _ = ctx.to.controls.send(controls::Msg::Brightness(level));
        }
        let Ok(mut m) = rx.recv() else { return };
        // A slider sends far more steps than a monitor can take: only the newest counts.
        while let (Msg::Set(_) | Msg::Panel(_), Ok(n)) = (&m, rx.try_recv()) {
            m = n;
        }
        match m {
            Msg::Quit => return,
            Msg::Set(v) => {
                let v = if v.is_finite() { v.clamp(FLOOR, 1.) } else { continue };
                set_at = now();
                if let (Some(s), Some(p)) = (&services, &mut panel) {
                    *p = (v * 100.).round() as u8;
                    set_panel(s, *p);
                }
                mons.set(v);
            }
            Msg::Panel(v) => {
                // Our own changes come back as events too.
                if now() - set_at < 1.5 {
                    continue;
                }
                if panel != Some(v) && ctx.cfg().notifications.volume_popup {
                    ctx.toast(ToastKind::Brightness(v as f32 / 100.), "Brightness", "");
                }
                panel = Some(v);
            }
            Msg::Displays => {
                mons = Monitors::find();
                panel = services.as_ref().and_then(panel_value);
            }
        }
    }
}
