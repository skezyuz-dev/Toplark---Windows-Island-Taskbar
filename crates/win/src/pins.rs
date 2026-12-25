//! The apps pinned to Windows' own taskbar, in their order.
use crate::logic::{blobs, rules};
use crate::util::*;
use std::path::Path;
use windows::core::{Interface, HSTRING};
use windows::Win32::Storage::EnhancedStorage::{PKEY_AppUserModel_ID, PKEY_Link_TargetParsingPath};
use windows::Win32::System::Com::{CoCreateInstance, IPersistFile, CLSCTX_INPROC_SERVER, STGM_READ};
use windows::Win32::System::Registry::HKEY_CURRENT_USER;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};

pub struct Shortcut {
    pub aumid: Option<String>,
    pub target: Option<String>,
}
/// Reads a .lnk without resolving it, which could search disks or the network.
pub fn read_shortcut(p: &Path) -> Option<Shortcut> {
    // SAFETY: in-process COM object used on this thread only.
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(p.as_os_str()), STGM_READ).ok()?;
        let mut b = [0u16; 1024];
        let _ = l.GetPath(&mut b, std::ptr::null_mut(), 0);
        let store = l.cast::<IPropertyStore>().ok();
        let get = |k| store.as_ref().and_then(|s| s.GetValue(k).ok()).map(|v| v.to_string()).filter(|s| !s.is_empty());
        let path = Some(from_wide(&b)).filter(|s| !s.is_empty());
        Some(Shortcut { aumid: get(&PKEY_AppUserModel_ID), target: path.or_else(|| get(&PKEY_Link_TargetParsingPath)) })
    }
}

pub fn from_windows() -> Vec<String> {
    let Some(dir) = std::env::var_os("APPDATA").map(|a| Path::new(&a).join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar")) else {
        return vec![];
    };
    let files: Vec<String> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| n.to_lowercase().ends_with(".lnk"))
        .collect();
    let band = reg::bytes(HKEY_CURRENT_USER, "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Taskband", "Favorites").unwrap_or_default();
    let mut v: Vec<(usize, String)> = blobs::packaged_pins(&band);
    for f in blobs::order_pins(&band, &files) {
        let id = read_shortcut(&dir.join(&f)).and_then(|s| s.aumid.or(s.target));
        let id = id.or_else(|| f.eq_ignore_ascii_case("File Explorer.lnk").then(|| "Microsoft.Windows.Explorer".to_string()));
        if let Some(id) = id {
            v.push((blobs::position(&band, &f), rules::canonical_id(&id)));
        }
    }
    v.sort_by_key(|x| x.0);
    let mut out: Vec<String> = vec![];
    for (_, id) in v {
        if !out.iter().any(|o| rules::same(o, &id)) {
            out.push(id);
        }
    }
    out
}
