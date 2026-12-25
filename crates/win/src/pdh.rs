//! A thin wrapper around Windows' performance counters.
use crate::util::from_wide;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::System::Performance::*;

pub struct Query(PDH_HQUERY);
#[derive(Clone, Copy)]
pub struct Counter(PDH_HCOUNTER);

impl Query {
    pub fn new() -> Option<Query> {
        let mut q = PDH_HQUERY::default();
        // SAFETY: valid out pointer; closed in Drop.
        (unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &mut q) } == 0).then_some(Query(q))
    }
    /// English counter path; works in every display language.
    pub fn add(&self, path: &str) -> Option<Counter> {
        let mut c = PDH_HCOUNTER::default();
        // SAFETY: the counter belongs to the query and dies with it.
        (unsafe { PdhAddEnglishCounterW(self.0, &HSTRING::from(path), 0, &mut c) } == 0).then_some(Counter(c))
    }
    pub fn collect(&self) -> bool {
        // SAFETY: open query.
        unsafe { PdhCollectQueryData(self.0) == 0 }
    }
    pub fn value(&self, c: Counter) -> Option<f64> {
        let mut v = PDH_FMT_COUNTERVALUE::default();
        // SAFETY: the double member is the one asked for.
        unsafe { (PdhGetFormattedCounterValue(c.0, PDH_FMT_DOUBLE, None, &mut v) == 0 && v.CStatus <= 1).then_some(v.Anonymous.doubleValue) }
    }
    /// Every instance of a wildcard counter. `buf` is reused between ticks.
    pub fn each(&self, c: Counter, buf: &mut Vec<u64>, mut f: impl FnMut(&str, f64)) {
        let (mut size, mut n) = ((buf.len() * 8) as u32, 0u32);
        // PDH_FMT_NOCAP100 lets a utility value pass 100 so we can cap the total ourselves.
        let fmt = PDH_FMT(PDH_FMT_DOUBLE.0 | 0x8000);
        // SAFETY: PDH writes `n` items plus their names inside the buffer whose size it is given.
        unsafe {
            for _ in 0..3 {
                let p = if buf.is_empty() { None } else { Some(buf.as_mut_ptr() as *mut PDH_FMT_COUNTERVALUE_ITEM_W) };
                match PdhGetFormattedCounterArrayW(c.0, fmt, &mut size, &mut n, p) {
                    0 if p.is_some() => break,
                    PDH_MORE_DATA => {
                        buf.resize(size as usize / 8 + 512, 0);
                        size = (buf.len() * 8) as u32;
                    }
                    _ => return,
                }
            }
            if buf.is_empty() || n as usize * std::mem::size_of::<PDH_FMT_COUNTERVALUE_ITEM_W>() > buf.len() * 8 {
                return;
            }
            for i in std::slice::from_raw_parts(buf.as_ptr() as *const PDH_FMT_COUNTERVALUE_ITEM_W, n as usize) {
                if i.FmtValue.CStatus <= 1 && !i.szName.is_null() {
                    f(&from_wide(i.szName.as_wide()), i.FmtValue.Anonymous.doubleValue);
                }
            }
        }
    }
}
impl Drop for Query {
    fn drop(&mut self) {
        // SAFETY: opened in `new`.
        unsafe {
            PdhCloseQuery(self.0);
        }
    }
}
