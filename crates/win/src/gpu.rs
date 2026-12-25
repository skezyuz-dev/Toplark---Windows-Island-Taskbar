//! Graphics adapters: names, memory size and temperature, the same way for every vendor.
use crate::util::from_wide;
use windows::Wdk::Graphics::Direct3D::*;
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::*;

pub struct Adapter {
    pub luid: u64,
    pub name: String,
    pub dedicated: u64,
    pub shared: u64,
}
impl Adapter {
    /// Built-in graphics have next to no memory of their own and live off RAM.
    pub fn integrated(&self) -> bool {
        self.dedicated < 512 << 20
    }
}

pub fn adapters() -> Vec<Adapter> {
    let mut v: Vec<Adapter> = vec![];
    // SAFETY: plain DXGI enumeration; everything is released here so no adapter is kept awake.
    unsafe {
        let Ok(f) = CreateDXGIFactory1::<IDXGIFactory1>() else { return v };
        for i in 0..16 {
            let Ok(d) = f.EnumAdapters1(i).and_then(|a| a.GetDesc1()) else { break };
            if d.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 {
                continue;
            }
            let luid = (d.AdapterLuid.HighPart as u32 as u64) << 32 | d.AdapterLuid.LowPart as u64;
            if v.iter().all(|a| a.luid != luid) {
                v.push(Adapter {
                    luid,
                    name: from_wide(&d.Description).trim().to_string(),
                    dedicated: d.DedicatedVideoMemory as u64,
                    shared: d.SharedSystemMemory as u64,
                });
            }
        }
    }
    v
}

/// °C from the display driver (WDDM 2.4 and later); no vendor library needed.
pub fn temperature(luid: u64) -> Option<f32> {
    let mut open = D3DKMT_OPENADAPTERFROMLUID { AdapterLuid: LUID { LowPart: luid as u32, HighPart: (luid >> 32) as i32 }, hAdapter: 0 };
    // SAFETY: the struct passed as private data is the one this query type documents; the handle is closed.
    unsafe {
        if D3DKMTOpenAdapterFromLuid(&mut open).is_err() {
            return None;
        }
        let mut perf = D3DKMT_ADAPTER_PERFDATA { ..std::mem::zeroed() };
        let mut q = D3DKMT_QUERYADAPTERINFO {
            hAdapter: open.hAdapter,
            Type: KMTQAITYPE_ADAPTERPERFDATA,
            pPrivateDriverData: &mut perf as *mut _ as _,
            PrivateDriverDataSize: std::mem::size_of::<D3DKMT_ADAPTER_PERFDATA>() as u32,
        };
        let r = D3DKMTQueryAdapterInfo(&mut q);
        let _ = D3DKMTCloseAdapter(&D3DKMT_CLOSEADAPTER { hAdapter: open.hAdapter });
        let c = perf.Temperature as f32 / 10.;
        (r.is_ok() && (1. ..=130.).contains(&c)).then_some(c)
    }
}
