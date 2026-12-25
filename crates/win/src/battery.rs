//! Charge of the PC, Bluetooth devices and game pads.
use crate::logic::stats::pad_percent;
use crate::util::{from_wide, wide};
use toplark_model::{Battery, BatteryKind};
use std::collections::HashMap;
use windows::core::{GUID, HSTRING, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::DEVPROPKEY;
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::Win32::UI::Input::XboxController::*;

const fn key(fmtid: u128, pid: u32) -> DEVPROPKEY {
    DEVPROPKEY { fmtid: GUID::from_u128(fmtid), pid }
}
/// What Settings itself reads for "Battery 80%".
const LEVEL: DEVPROPKEY = key(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5, 2);
const CONNECTED: DEVPROPKEY = key(0x83da6326_97a6_4088_9453_a1923f573b29, 15);
const CLASS_OF_DEVICE: DEVPROPKEY = key(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a, 10);
const APPEARANCE: DEVPROPKEY = key(0x2bd67d8b_8beb_48d5_87e0_6cda3428040a, 23);

pub fn all() -> Vec<Battery> {
    let mut v: Vec<Battery> = pc().into_iter().collect();
    v.extend(bluetooth());
    v.extend(pads());
    v
}

pub fn pc() -> Option<Battery> {
    let mut s = SYSTEM_POWER_STATUS::default();
    // SAFETY: valid out pointer.
    unsafe { GetSystemPowerStatus(&mut s) }.ok()?;
    // 128 = no battery, 255 = unknown.
    if s.BatteryFlag == 255 || s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
        return None;
    }
    Some(Battery { name: "This PC".into(), kind: BatteryKind::Pc, percent: s.BatteryLifePercent, charging: s.ACLineStatus == 1 })
}

fn property(dev: u32, k: &DEVPROPKEY) -> Option<Vec<u8>> {
    let mut b = [0u8; 512];
    let (mut n, mut ty) = (b.len() as u32, DEVPROPTYPE(0));
    // SAFETY: buffer and length match.
    let r = unsafe { CM_Get_DevNode_PropertyW(dev, k, &mut ty, Some(b.as_mut_ptr()), &mut n, 0) };
    (r == CR_SUCCESS).then(|| b[..n as usize].to_vec())
}
fn number(dev: u32, k: &DEVPROPKEY) -> Option<u32> {
    let b = property(dev, k)?;
    Some(b.iter().take(4).rev().fold(0, |a, x| a << 8 | *x as u32))
}
fn text(dev: u32, k: &DEVPROPKEY) -> Option<String> {
    let b = property(dev, k)?;
    Some(from_wide(&b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>())).filter(|s| !s.is_empty())
}

/// Present device ids below a bus.
fn devices(bus: &str) -> Vec<String> {
    let f = HSTRING::from(bus);
    let flags = CM_GETIDLIST_FILTER_ENUMERATOR | CM_GETIDLIST_FILTER_PRESENT;
    let mut n = 0;
    // SAFETY: the second call gets a buffer of the size the first asked for.
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut n, &f, flags) != CR_SUCCESS || n < 2 {
            return vec![];
        }
        let mut b = vec![0u16; n as usize];
        if CM_Get_Device_ID_ListW(&f, &mut b, flags) != CR_SUCCESS {
            return vec![];
        }
        b.split(|c| *c == 0).filter(|s| !s.is_empty()).map(String::from_utf16_lossy).collect()
    }
}

/// One headset shows up as a dozen device nodes; the container id ties them together.
#[derive(Default)]
struct Gadget {
    name: Option<String>,
    level: Option<u8>,
    connected: Option<bool>,
    kind: Option<BatteryKind>,
}
fn bluetooth() -> Vec<Battery> {
    let mut found: HashMap<Vec<u8>, Gadget> = HashMap::new();
    for bus in ["BTHENUM", "BTHLE", "BTHLEDEVICE", "BTHHFENUM"] {
        for id in devices(bus) {
            let w = wide(&id);
            let mut dev = 0;
            // SAFETY: NUL-terminated id.
            if unsafe { CM_Locate_DevNodeW(&mut dev, PCWSTR(w.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) } != CR_SUCCESS {
                continue;
            }
            let Some(c) = property(dev, &DEVPKEY_Device_ContainerId) else { continue };
            let g = found.entry(c).or_default();
            if let Some(l) = number(dev, &LEVEL).filter(|l| *l <= 100) {
                g.level = Some(l as u8);
            }
            if let Some(c) = property(dev, &CONNECTED).and_then(|b| b.first().copied()) {
                g.connected = Some(g.connected.unwrap_or(false) || c != 0);
            }
            // The device's own node carries the name people gave it, the others say "Avrcp Transport".
            if id.to_uppercase().contains("\\DEV_") {
                g.name = text(dev, &DEVPKEY_Device_FriendlyName);
                g.kind = number(dev, &CLASS_OF_DEVICE).and_then(of_class).or_else(|| number(dev, &APPEARANCE).and_then(of_appearance));
            }
        }
    }
    let mut v: Vec<Battery> = found
        .into_values()
        .filter(|g| g.connected != Some(false))
        .filter_map(|g| {
            let name = g.name?;
            Some(Battery { percent: g.level?, kind: g.kind.unwrap_or_else(|| of_name(&name)), charging: false, name })
        })
        .collect();
    v.sort_by(|a, b| a.name.cmp(&b.name));
    v
}
/// Bluetooth class of device: major class in bits 8-12, minor in 2-7.
fn of_class(c: u32) -> Option<BatteryKind> {
    Some(match (c >> 8 & 0x1f, c >> 6 & 3) {
        (4, _) => BatteryKind::Headphones,
        (2, _) => BatteryKind::Phone,
        (5, 1) => BatteryKind::Keyboard,
        (5, 2) => BatteryKind::Mouse,
        (5, 0) if matches!(c >> 2 & 0xf, 1 | 2) => BatteryKind::Gamepad,
        _ => return None,
    })
}
/// Bluetooth LE appearance values.
fn of_appearance(a: u32) -> Option<BatteryKind> {
    Some(match a {
        0x3C1 => BatteryKind::Keyboard,
        0x3C2 => BatteryKind::Mouse,
        0x3C3 | 0x3C4 => BatteryKind::Gamepad,
        0x040..=0x07F => BatteryKind::Phone,
        0x940..=0x97F => BatteryKind::Headphones,
        _ => return None,
    })
}
fn of_name(n: &str) -> BatteryKind {
    let n = n.to_lowercase();
    let has = |l: &[&str]| l.iter().any(|w| n.contains(w));
    if has(&["mouse", "mx master", "mx anywhere"]) {
        BatteryKind::Mouse
    } else if has(&["keyboard", "keys", "keychron"]) {
        BatteryKind::Keyboard
    } else if has(&["controller", "gamepad", "dualsense", "xbox"]) {
        BatteryKind::Gamepad
    } else if has(&["buds", "airpods", "headphone", "headset", "wh-", "wf-", "earbuds"]) {
        BatteryKind::Headphones
    } else {
        BatteryKind::Other
    }
}

/// Wireless pads with their own receiver report only four steps.
fn pads() -> Vec<Battery> {
    (0..4)
        .filter_map(|i| {
            let mut b = XINPUT_BATTERY_INFORMATION::default();
            // SAFETY: valid out pointer.
            let r = unsafe { XInputGetBatteryInformation(i, BATTERY_DEVTYPE_GAMEPAD, &mut b) };
            (r == 0 && matches!(b.BatteryType, BATTERY_TYPE_ALKALINE | BATTERY_TYPE_NIMH)).then(|| Battery {
                name: if i == 0 { "Controller".into() } else { format!("Controller {}", i + 1) },
                kind: BatteryKind::Gamepad,
                percent: pad_percent(b.BatteryLevel.0),
                charging: false,
            })
        })
        .collect()
}
