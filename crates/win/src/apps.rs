//! Installed apps and recent files, kept fresh by change notifications rather than polling.
use crate::ctx::Ctx;
use crate::logic::rules;
use crate::util::*;
use crate::{icons, pins};
use toplark_model::{App, Update};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender};
use std::sync::Arc;
use std::time::Duration;
use windows::core::{Interface, HSTRING};
use windows::Win32::Foundation::{HANDLE, WAIT_OBJECT_0};
use windows::Win32::Storage::EnhancedStorage::PKEY_Link_TargetParsingPath;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Threading::{WaitForMultipleObjects, INFINITE};
use windows::Win32::UI::Shell::*;

pub enum Msg {
    AppsChanged,
    RecentChanged,
    Quit,
}

pub fn run(ctx: Arc<Ctx>, tx: Sender<Msg>, rx: Receiver<Msg>) {
    let _com = Com::sta();
    watch(tx);
    let mut sent_apps: Vec<App> = vec![];
    let mut sent_recent = vec![];
    let (mut apps, mut recent) = (true, true);
    loop {
        if recent {
            let r = recent_files();
            if r != sent_recent {
                sent_recent = r.clone();
                ctx.tx.send(Update::RecentFiles(r));
            }
        }
        if apps {
            icons::forget_misses();
            send_apps(&ctx, &mut sent_apps);
        }
        (apps, recent) = (false, false);
        let Ok(mut m) = rx.recv() else { return };
        // Installers touch many files; wait until things calm down.
        loop {
            match m {
                Msg::AppsChanged => apps = true,
                Msg::RecentChanged => recent = true,
                Msg::Quit => return,
            }
            match rx.recv_timeout(Duration::from_millis(if apps { 2500 } else { 400 })) {
                Ok(n) => m = n,
                Err(_) => break,
            }
        }
    }
}

/// Names first so Start works at once, icons as they load.
fn send_apps(ctx: &Ctx, sent: &mut Vec<App>) {
    let mut list = list_apps();
    let key = |v: &[App]| v.iter().map(|a| (a.id.clone(), a.name.clone())).collect::<Vec<_>>();
    if list.is_empty() || (key(&list) == key(sent) && sent.iter().any(|a| a.icon.is_some())) {
        return;
    }
    ctx.tx.send(Update::Apps(list.clone()));
    for i in 0..list.len() {
        let a = &mut list[i];
        a.icon = icons::of_app(&a.id).or_else(|| icons::of_path(a.path.as_ref()?.to_str()?));
        if i % 60 == 59 {
            ctx.tx.send(Update::Apps(list.clone()));
        }
        if ctx.stopping() {
            return;
        }
    }
    ctx.tx.send(Update::Apps(list.clone()));
    *sent = list;
}

pub fn list_apps() -> Vec<App> {
    let mut v = shell_apps();
    if v.is_empty() {
        // Without the shell's own list, the Start menu's shortcuts still give nearly everything.
        for root in ["APPDATA", "PROGRAMDATA"].iter().filter_map(std::env::var_os) {
            shortcuts(&Path::new(&root).join(START_MENU), 4, &mut v);
        }
    }
    v.sort_by_cached_key(|a: &App| a.name.to_lowercase());
    v.dedup_by(|a, b| a.id == b.id);
    v
}

const START_MENU: &str = "Microsoft\\Windows\\Start Menu\\Programs";
fn shortcuts(dir: &Path, depth: u8, v: &mut Vec<App>) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            if depth > 0 {
                shortcuts(&p, depth - 1, v);
            }
            continue;
        }
        let (Some(name), Some(id)) = (p.file_stem().and_then(|n| n.to_str()), p.to_str()) else { continue };
        if !p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")) {
            continue;
        }
        let target = pins::read_shortcut(&p).and_then(|s| s.target);
        if rules::is_app_entry(name, target.as_deref()) {
            v.push(App { id: id.into(), name: name.into(), icon: None, path: target.map(PathBuf::from) });
        }
    }
}

fn shell_apps() -> Vec<App> {
    let mut v = vec![];
    // SAFETY: shell enumeration on this STA thread; every returned string is freed by take_pwstr.
    unsafe {
        let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from("shell:AppsFolder"), None) else { return v };
        let Ok(e) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems) else { return v };
        loop {
            let mut item = [None];
            if e.Next(&mut item, None).is_err() {
                break;
            }
            let [Some(i)] = item else { break };
            let name = i.GetDisplayName(SIGDN_NORMALDISPLAY).map(take_pwstr).unwrap_or_default();
            let id = i.GetDisplayName(SIGDN_PARENTRELATIVEPARSING).map(take_pwstr).unwrap_or_default();
            let target = i.cast::<IShellItem2>().and_then(|i| i.GetString(&PKEY_Link_TargetParsingPath)).map(take_pwstr).ok();
            if id.is_empty() || !rules::is_app_entry(&name, target.as_deref()) {
                continue;
            }
            v.push(App { id, name, icon: None, path: target.filter(|t| t.contains(":\\")).map(PathBuf::from) });
        }
    }
    v
}

fn recent_dir() -> Option<PathBuf> {
    Some(Path::new(&std::env::var_os("APPDATA")?).join("Microsoft\\Windows\\Recent"))
}
fn recent_files() -> Vec<PathBuf> {
    let Some(dir) = recent_dir() else { return vec![] };
    let mut links: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk")))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();
    links.sort_by(|a, b| b.0.cmp(&a.0));
    let mut out: Vec<PathBuf> = vec![];
    for (_, l) in links.into_iter().take(80) {
        let Some(t) = pins::read_shortcut(&l).and_then(|s| s.target).map(PathBuf::from) else { continue };
        // Asking an absent network share whether a file exists can block for a minute.
        let local = !t.to_string_lossy().starts_with("\\\\");
        if local && !out.contains(&t) && t.is_file() {
            out.push(t);
        }
        if out.len() == 20 {
            break;
        }
    }
    out
}

/// A thread that sleeps until the Start menu, the store app list or the recent folder change.
fn watch(tx: Sender<Msg>) {
    use windows::Win32::System::Registry::*;
    use windows::Win32::System::Threading::CreateEventW;
    spawn("app-watch", move || {
        let start = START_MENU;
        let dirs = [
            std::env::var_os("ProgramData").map(|p| Path::new(&p).join(start)),
            std::env::var_os("APPDATA").map(|p| Path::new(&p).join(start)),
            recent_dir(),
        ];
        let mut handles: Vec<HANDLE> = vec![];
        let mut recent = usize::MAX;
        // SAFETY: the handles live as long as this thread, which is the life of the process.
        unsafe {
            for (i, d) in dirs.iter().enumerate() {
                let Some(d) = d else { continue };
                let f = FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE;
                if let Ok(h) = FindFirstChangeNotificationW(&HSTRING::from(d.as_os_str()), i < 2, f) {
                    if i == 2 {
                        recent = handles.len();
                    }
                    handles.push(h);
                }
            }
            let folders = handles.len();
            let packages = reg::open(
                HKEY_CURRENT_USER,
                "Software\\Classes\\Local Settings\\Software\\Microsoft\\Windows\\CurrentVersion\\AppModel\\Repository\\Packages",
                KEY_NOTIFY,
            );
            let arm = |h| packages.as_ref().is_some_and(|k| RegNotifyChangeKeyValue(k.0, false, REG_NOTIFY_CHANGE_NAME, Some(h), true).is_ok());
            if let Ok(e) = CreateEventW(None, false, false, None) {
                if arm(e) {
                    handles.push(e);
                }
            }
            if handles.is_empty() {
                return;
            }
            loop {
                let i = WaitForMultipleObjects(&handles, false, INFINITE).0.wrapping_sub(WAIT_OBJECT_0.0) as usize;
                if i >= handles.len() || tx.send(if i == recent { Msg::RecentChanged } else { Msg::AppsChanged }).is_err() {
                    return;
                }
                let again = if i < folders { FindNextChangeNotification(handles[i]).is_ok() } else { arm(handles[i]) };
                if !again {
                    return;
                }
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    });
}
