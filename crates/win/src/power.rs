//! Power plans, or on newer laptops the power mode that replaced them.
use crate::util::*;
use windows::core::GUID;
use windows::Win32::Foundation::{LocalFree, HLOCAL};
use windows::Win32::System::Power::*;

/// Modes of PCs that only have the "Balanced" plan. The functions behind them are undocumented but
/// have been exported by powrprof.dll since Windows 10 1709.
const MODES: [(u128, &str); 3] = [
    (0x961cc777_2547_4f9d_8174_7d86181b8a7a, "Best power efficiency"),
    (0, "Balanced"),
    (0xded574b5_45a0_4f42_8737_46345c09c238, "Best performance"),
];

fn text(g: &GUID) -> String {
    format!("{g:?}").to_lowercase()
}
fn active() -> Option<GUID> {
    let mut p: *mut GUID = std::ptr::null_mut();
    // SAFETY: the GUID is copied, then freed as documented.
    unsafe {
        PowerGetActiveScheme(None, &mut p).ok().ok()?;
        let g = *p.as_ref()?;
        LocalFree(Some(HLOCAL(p as _)));
        Some(g)
    }
}
fn schemes() -> Vec<GUID> {
    let mut v = vec![];
    for i in 0..64 {
        let mut g = GUID::zeroed();
        let mut n = 16u32;
        // SAFETY: the buffer is one GUID and says so.
        if unsafe { PowerEnumerate(None, None, None, ACCESS_SCHEME, i, Some(&mut g as *mut _ as *mut u8), &mut n) }.is_err() {
            break;
        }
        v.push(g);
    }
    v
}
fn name(g: &GUID) -> String {
    let mut b = [0u16; 256];
    let mut n = std::mem::size_of_val(&b) as u32;
    // SAFETY: size in bytes matches the buffer.
    let r = unsafe { PowerReadFriendlyName(None, Some(g), None, None, Some(b.as_mut_ptr() as _), &mut n) };
    if r.is_ok() { from_wide(&b) } else { String::new() }
}

/// Id, name, active.
pub fn plans() -> Vec<(String, String, bool)> {
    let all = schemes();
    if all.len() <= 1 {
        if let Some(m) = mode() {
            return MODES.iter().map(|(g, n)| (format!("mode:{g:x}"), n.to_string(), *g == m)).collect();
        }
    }
    let cur = active();
    all.iter().map(|g| (text(g), name(g), Some(*g) == cur)).filter(|p| !p.1.is_empty()).collect()
}
fn mode() -> Option<u128> {
    let f = system_proc("powrprof.dll", c"PowerGetActualOverlayScheme")?;
    let mut g = GUID::zeroed();
    // SAFETY: signature is DWORD (GUID*).
    let r = unsafe { std::mem::transmute::<_, unsafe extern "system" fn(*mut GUID) -> u32>(f)(&mut g) };
    (r == 0).then(|| g.to_u128())
}
pub fn set(id: &str) -> bool {
    if let Some(m) = id.strip_prefix("mode:").and_then(|m| u128::from_str_radix(m, 16).ok()) {
        let Some(f) = system_proc("powrprof.dll", c"PowerSetActiveOverlayScheme") else { return false };
        // SAFETY: signature is DWORD (GUID by value).
        return unsafe { std::mem::transmute::<_, unsafe extern "system" fn(GUID) -> u32>(f)(GUID::from_u128(m)) } == 0;
    }
    // Only plans Windows listed can be chosen.
    schemes().iter().find(|g| text(g) == id).is_some_and(|g| {
        // SAFETY: a live GUID.
        unsafe { PowerSetActiveScheme(None, Some(g)) }.is_ok()
    })
}
