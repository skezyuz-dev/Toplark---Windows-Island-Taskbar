//! Frames per second of the game in front, counted from Windows' own trace events. Nothing is
//! injected into the game. Tracing needs an administrator or a member of "Performance Log Users".
use crate::ctx::Ctx;
use crate::logic::fps::FrameLog;
use crate::process;
use crate::util::*;
use toplark_model::{Game, Update};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::core::{w, BOOL, GUID, PWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::Security::*;
use windows::Win32::System::Diagnostics::Etw::*;
use windows::Win32::System::Performance::{QueryPerformanceCounter, QueryPerformanceFrequency};

const DXGI: GUID = GUID::from_u128(0xca11c036_0102_4a2d_a6ad_f03cfed5d3c9);
const D3D9: GUID = GUID::from_u128(0x783aca0a_790e_4d7f_8451_aa850511c6b9);
const DXGKRNL: GUID = GUID::from_u128(0x802ec45a_1e99_4b83_9920_87c98277ba9d);
/// Present and PresentMultiplaneOverlay, start events.
const DXGI_PRESENT: [u16; 2] = [42, 55];
const D3D9_PRESENT: [u16; 1] = [1];
/// Logged for every graphics API, so it also covers OpenGL and Vulkan.
const KERNEL_PRESENT: [u16; 1] = [184];
const KERNEL_PRESENT_KEYWORD: u64 = 0x800_0000;
const NAME: windows::core::PCWSTR = w!("ToplarkFrames");

/// Windows refused a trace session although the account looked right.
static DENIED: AtomicBool = AtomicBool::new(false);

/// True when frame rates cannot be read until [`request_fps_permission`] was used (and the user signed in again).
pub fn fps_needs_permission() -> bool {
    DENIED.load(Relaxed) || !may_trace()
}
fn may_trace() -> bool {
    // SAFETY: SIDs live in sized local buffers.
    [WinBuiltinAdministratorsSid, WinBuiltinPerfLoggingUsersSid].into_iter().any(|kind| unsafe {
        let mut sid = [0u8; SECURITY_MAX_SID_SIZE as usize];
        let mut n = sid.len() as u32;
        let p = PSID(sid.as_mut_ptr() as _);
        let mut member = BOOL(0);
        CreateWellKnownSid(kind, None, Some(p), &mut n).is_ok() && CheckTokenMembership(None, p, &mut member).is_ok() && member.as_bool()
    })
}

fn my_sid() -> Option<String> {
    use windows::Win32::Security::Authorization::ConvertSidToStringSidW;
    use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    // SAFETY: token closed by the guard; the SID string is copied, then freed with LocalFree.
    unsafe {
        let mut t = HANDLE::default();
        OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut t).ok()?;
        let t = OwnedHandle(t);
        let mut buf = [0u64; 64];
        let mut n = 0;
        GetTokenInformation(t.0, TokenUser, Some(buf.as_mut_ptr() as _), std::mem::size_of_val(&buf) as u32, &mut n).ok()?;
        let user = &*(buf.as_ptr() as *const TOKEN_USER);
        let mut s = PWSTR::null();
        ConvertSidToStringSidW(user.User.Sid, &mut s).ok()?;
        let out = s.to_string().ok();
        LocalFree(Some(HLOCAL(s.0 as _)));
        out
    }
}

/// Adds this user to Performance Log Users with one administrator prompt. Returns at once; the outcome comes as a toast.
pub fn request_fps_permission() {
    spawn("fps-permission", || {
        let _com = Com::sta();
        let Some(sid) = my_sid() else { return };
        // The group is named by its id because its name is translated.
        let script = format!(
            "try {{ Add-LocalGroupMember -SID 'S-1-5-32-559' -Member '{sid}' -ErrorAction Stop }} \
             catch {{ if ($_.FullyQualifiedErrorId -notlike 'MemberExists*') {{ exit 1 }} }}"
        );
        let ps = format!("{}\\System32\\WindowsPowerShell\\v1.0\\powershell.exe", std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()));
        let args = format!("-NoProfile -NonInteractive -WindowStyle Hidden -Command \"{script}\"");
        let (title, body) = match crate::launch::run_elevated_and_wait(&ps, &args) {
            Some(0) => ("Almost done", "Sign out and in again to see frame rates."),
            Some(_) => ("That did not work", "Windows refused to change the group."),
            None => return,
        };
        if let Some(c) = crate::ctx() {
            c.info(title, body);
        }
    });
}

/// What the trace callback fills in.
struct Collector {
    pid: u32,
    freq: f64,
    /// Presents through DXGI or D3D9, and through the kernel for everything else.
    logs: Mutex<(FrameLog, FrameLog)>,
}
unsafe extern "system" fn on_event(r: *mut EVENT_RECORD) {
    // SAFETY: ETW hands us a valid record; UserContext is the Collector kept alive by `Trace`.
    unsafe {
        let Some(r) = r.as_ref() else { return };
        let Some(c) = (r.UserContext as *const Collector).as_ref() else { return };
        let h = &r.EventHeader;
        if h.ProcessId != c.pid {
            return;
        }
        let t = h.TimeStamp as f64 / c.freq;
        let id = h.EventDescriptor.Id;
        let kernel = h.ProviderId == DXGKRNL;
        let wanted: &[u16] = if kernel { &KERNEL_PRESENT } else if h.ProviderId == DXGI { &DXGI_PRESENT } else { &D3D9_PRESENT };
        if !wanted.contains(&id) {
            return;
        }
        let Ok(mut l) = c.logs.lock() else { return };
        if kernel {
            l.1.push(0, t);
            return;
        }
        let data = if r.UserData.is_null() { &[] } else { std::slice::from_raw_parts(r.UserData as *const u8, r.UserDataLength as usize) };
        let wide = h.Flags as u32 & EVENT_HEADER_FLAG_32_BIT_HEADER == 0;
        let (chain, rest) = data.split_at(data.len().min(if wide { 8 } else { 4 }));
        let flags = rest.first().copied().unwrap_or(0);
        // DXGI_PRESENT_TEST only asks whether the window is visible.
        if h.ProviderId == DXGI && flags & 1 != 0 {
            return;
        }
        l.0.push(chain.iter().rev().fold(0, |a, b| a << 8 | *b as u64), t);
    }
}

#[repr(C)]
struct Props {
    p: EVENT_TRACE_PROPERTIES,
    name: [u16; 64],
}
fn props() -> Props {
    let mut p = Props { p: EVENT_TRACE_PROPERTIES::default(), name: [0; 64] };
    p.p.Wnode.BufferSize = std::mem::size_of::<Props>() as u32;
    p.p.Wnode.Flags = WNODE_FLAG_TRACED_GUID;
    p.p.Wnode.ClientContext = 1; // time stamps from QueryPerformanceCounter
    p.p.LogFileMode = EVENT_TRACE_REAL_TIME_MODE;
    p.p.BufferSize = 64;
    p.p.MinimumBuffers = 4;
    p.p.FlushTimer = 1;
    p.p.LoggerNameOffset = std::mem::offset_of!(Props, name) as u32;
    p
}

struct Trace {
    session: CONTROLTRACE_HANDLE,
    consumer: PROCESSTRACE_HANDLE,
    thread: Option<std::thread::JoinHandle<()>>,
    c: Arc<Collector>,
}
impl Trace {
    fn start(pid: u32) -> Result<Trace, WIN32_ERROR> {
        let mut freq = 0;
        // SAFETY: all structs are initialised as documented and outlive the calls that read them.
        unsafe {
            let _ = QueryPerformanceFrequency(&mut freq);
            let mut session = CONTROLTRACE_HANDLE::default();
            let mut r = StartTraceW(&mut session, NAME, &mut props().p);
            if r == ERROR_ALREADY_EXISTS {
                // Left over from a run that was killed.
                let _ = ControlTraceW(CONTROLTRACE_HANDLE::default(), NAME, &mut props().p, EVENT_TRACE_CONTROL_STOP);
                r = StartTraceW(&mut session, NAME, &mut props().p);
            }
            if r.is_err() {
                return Err(r);
            }
            let r = enable(session, &DXGI, 0, &DXGI_PRESENT, Some(pid));
            let _ = enable(session, &D3D9, 0, &D3D9_PRESENT, Some(pid));
            let _ = enable(session, &DXGKRNL, KERNEL_PRESENT_KEYWORD, &KERNEL_PRESENT, None);
            let c = Arc::new(Collector { pid, freq: (freq as f64).max(1.), logs: Default::default() });
            let mut name = wide("ToplarkFrames");
            let mut log = EVENT_TRACE_LOGFILEW { LoggerName: PWSTR(name.as_mut_ptr()), Context: Arc::as_ptr(&c) as _, ..Default::default() };
            log.Anonymous1.ProcessTraceMode = PROCESS_TRACE_MODE_REAL_TIME | PROCESS_TRACE_MODE_EVENT_RECORD | PROCESS_TRACE_MODE_RAW_TIMESTAMP;
            log.Anonymous2.EventRecordCallback = Some(on_event);
            let consumer = OpenTraceW(&mut log);
            // From here on Drop cleans up.
            let mut t = Trace { session, consumer, thread: None, c };
            if consumer.Value == u64::MAX {
                return Err(GetLastError());
            }
            if r.is_err() {
                return Err(r);
            }
            // Returns once the session is stopped.
            let read = move || {
                let _ = ProcessTrace(&[consumer], None, None);
            };
            t.thread = std::thread::Builder::new().name("toplark-frames".into()).spawn(read).ok();
            Ok(t)
        }
    }
    fn now(&self) -> f64 {
        let mut t = 0;
        // SAFETY: valid out pointer.
        unsafe {
            let _ = QueryPerformanceCounter(&mut t);
        }
        t as f64 / self.c.freq
    }
    /// Without this, Windows hands events over only once a second.
    fn flush(&self) {
        // SAFETY: a running session we own.
        unsafe {
            let _ = ControlTraceW(self.session, None, &mut props().p, EVENT_TRACE_CONTROL_FLUSH);
        }
    }
}
impl Drop for Trace {
    fn drop(&mut self) {
        // SAFETY: stopping the session makes ProcessTrace return, after which the callback context may go.
        unsafe {
            let _ = ControlTraceW(self.session, None, &mut props().p, EVENT_TRACE_CONTROL_STOP);
            let _ = CloseTrace(self.consumer);
        }
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// Turns a provider on for a few event ids and, for user-mode providers, one process. That keeps the cost near zero.
fn enable(session: CONTROLTRACE_HANDLE, provider: &GUID, keyword: u64, ids: &[u16], pid: Option<u32>) -> WIN32_ERROR {
    // EVENT_FILTER_EVENT_ID: FilterIn, reserved, count, ids.
    let mut by_id: Vec<u16> = vec![1, ids.len() as u16];
    by_id.extend(ids);
    let pid = pid.unwrap_or(0);
    let mut f = [
        EVENT_FILTER_DESCRIPTOR { Ptr: by_id.as_ptr() as u64, Size: (by_id.len() * 2) as u32, Type: EVENT_FILTER_TYPE_EVENT_ID },
        EVENT_FILTER_DESCRIPTOR { Ptr: &pid as *const u32 as u64, Size: 4, Type: EVENT_FILTER_TYPE_PID },
    ];
    let p = ENABLE_TRACE_PARAMETERS {
        Version: ENABLE_TRACE_PARAMETERS_VERSION_2,
        EnableFilterDesc: f.as_mut_ptr(),
        FilterDescCount: if pid == 0 { 1 } else { 2 },
        ..Default::default()
    };
    // SAFETY: the filter blocks outlive the call.
    unsafe { EnableTraceEx2(session, provider, EVENT_CONTROL_CODE_ENABLE_PROVIDER.0, TRACE_LEVEL_INFORMATION as u8, keyword, 0, 0, Some(&p)) }
}

pub fn run(ctx: Arc<Ctx>) {
    let mut sent: Option<Game> = None;
    while !ctx.stopping() {
        let pid = ctx.game_pid.load(Relaxed);
        if pid == 0 {
            if sent.take().is_some() {
                ctx.tx.send(Update::Game(None));
            }
            ctx.fps.wait(None);
            continue;
        }
        let name = process::path(pid).map(|p| process::friendly_name(&p)).unwrap_or_else(|| "Game".into());
        let trace = if ctx.cfg().games.show_fps {
            match Trace::start(pid) {
                Ok(t) => {
                    DENIED.store(false, Relaxed);
                    Some(t)
                }
                Err(e) => {
                    DENIED.store(e == ERROR_ACCESS_DENIED, Relaxed);
                    None
                }
            }
        } else {
            None
        };
        while ctx.game_pid.load(Relaxed) == pid && !ctx.stopping() {
            let r = trace.as_ref().and_then(|t| {
                t.flush();
                let now = t.now();
                let mut l = t.c.logs.lock().ok()?;
                let user = l.0.read(now);
                user.or_else(|| l.1.read(now))
            });
            let g = match r {
                Some(r) => Game { name: name.clone(), fps: Some(r.fps), low_1pct: r.low_1pct, frametimes: r.frametimes },
                None => Game { name: name.clone(), ..Default::default() },
            };
            if sent.as_ref() != Some(&g) {
                sent = Some(g.clone());
                ctx.tx.send(Update::Game(Some(g)));
            }
            ctx.fps.wait(trace.is_some().then_some(Duration::from_millis(500)));
        }
    }
}
