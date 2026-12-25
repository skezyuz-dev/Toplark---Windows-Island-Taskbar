//! The undocumented but long-stable interface every sound switcher uses to set the default device.
#![allow(non_snake_case)]
use windows::core::{interface, IUnknown, IUnknown_Vtbl, GUID, HRESULT, HSTRING, PCWSTR};
use windows::Win32::Media::Audio::{eCommunications, eConsole, eMultimedia, ERole};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};

const CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

// Only the last method is called; the others hold its place in the table.
#[interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    fn GetMixFormat(&self) -> HRESULT;
    fn GetDeviceFormat(&self) -> HRESULT;
    fn ResetDeviceFormat(&self) -> HRESULT;
    fn SetDeviceFormat(&self) -> HRESULT;
    fn GetProcessingPeriod(&self) -> HRESULT;
    fn SetProcessingPeriod(&self) -> HRESULT;
    fn GetShareMode(&self) -> HRESULT;
    fn SetShareMode(&self) -> HRESULT;
    fn GetPropertyValue(&self) -> HRESULT;
    fn SetPropertyValue(&self) -> HRESULT;
    fn SetDefaultEndpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

pub fn set_default_device(id: &str) -> bool {
    let id = HSTRING::from(id);
    // SAFETY: QueryInterface by IID guards against a different table; the id outlives the calls.
    unsafe {
        let Ok(p) = CoCreateInstance::<_, IPolicyConfig>(&CLIENT, None, CLSCTX_ALL) else { return false };
        [eConsole, eMultimedia, eCommunications].into_iter().all(|r| p.SetDefaultEndpoint(PCWSTR(id.as_ptr()), r).is_ok())
    }
}
