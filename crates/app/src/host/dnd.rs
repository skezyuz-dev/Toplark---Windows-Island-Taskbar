//! Files dragged onto our windows, and out of them.
use super::sys::wide;
use super::window::{push, Raw};
use std::cell::Cell;
use std::path::PathBuf;
use windows::core::{implement, Ref, PCWSTR};
use windows::Win32::Foundation::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::*;

#[implement(IDropTarget)]
struct Target {
    hwnd: HWND,
    files: Cell<usize>,
}

const HDROP_FORMAT: FORMATETC =
    FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };

fn files(d: &IDataObject) -> Vec<PathBuf> {
    // SAFETY: the medium is released after reading; lengths come from DragQueryFileW itself.
    unsafe {
        let Ok(mut m) = d.GetData(&HDROP_FORMAT) else { return vec![] };
        let h = HDROP(m.u.hGlobal.0);
        let n = DragQueryFileW(h, u32::MAX, None);
        let out = (0..n)
            .map(|i| {
                let mut b = vec![0u16; DragQueryFileW(h, i, None) as usize + 1];
                let len = DragQueryFileW(h, i, Some(&mut b)) as usize;
                PathBuf::from(String::from_utf16_lossy(&b[..len]))
            })
            .collect();
        ReleaseStgMedium(&mut m);
        out
    }
}

impl Target_Impl {
    fn client(&self, p: &POINTL) -> (i32, i32) {
        let r = super::sys::window_rect(self.hwnd);
        (p.x - r.x, p.y - r.y)
    }
    fn over(&self, p: &POINTL, effect: *mut DROPEFFECT) {
        let n = self.files.get();
        if n > 0 {
            let (x, y) = self.client(p);
            push(self.hwnd, Raw::DragOver(x, y, n));
        }
        // SAFETY: OLE passes a valid pointer.
        unsafe { *effect = if n > 0 { *effect & (DROPEFFECT_COPY | DROPEFFECT_LINK) } else { DROPEFFECT_NONE } };
        // Prefer a plain copy cursor when both are allowed.
        unsafe {
            if (*effect).contains(DROPEFFECT_COPY) {
                *effect = DROPEFFECT_COPY;
            }
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.files.set(d.as_ref().map_or(0, |d| files(d).len()));
        self.over(p, e);
        Ok(())
    }
    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.over(p, e);
        Ok(())
    }
    fn DragLeave(&self) -> windows::core::Result<()> {
        push(self.hwnd, Raw::DragLeave);
        Ok(())
    }
    fn Drop(&self, d: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, p: &POINTL, e: *mut DROPEFFECT) -> windows::core::Result<()> {
        self.over(p, e);
        let list = d.as_ref().map(files).unwrap_or_default();
        let (x, y) = self.client(p);
        push(self.hwnd, if list.is_empty() { Raw::DragLeave } else { Raw::Drop(x, y, list) });
        Ok(())
    }
}

pub fn accept_files(hwnd: HWND) {
    let t: IDropTarget = Target { hwnd, files: Cell::new(0) }.into();
    // SAFETY: OLE keeps its own reference; `forget_window` revokes it before the window goes.
    unsafe { _ = RegisterDragDrop(hwnd, &t) };
}
pub fn forget_window(hwnd: HWND) {
    // SAFETY: fails harmlessly for windows that never registered.
    unsafe { _ = RevokeDragDrop(hwnd) };
}

/// Runs a drag of these files until the button is released. Pumps messages meanwhile.
pub fn drag_files(owner: HWND, paths: &[PathBuf]) {
    // SAFETY: the id lists are freed after the shell made its own copy.
    unsafe {
        let ids: Vec<*const ITEMIDLIST> = paths
            .iter()
            .map(|p| ILCreateFromPathW(PCWSTR(wide(&p.to_string_lossy()).as_ptr())) as *const ITEMIDLIST)
            .filter(|p| !p.is_null())
            .collect();
        if ids.is_empty() {
            return;
        }
        let data = SHCreateShellItemArrayFromIDLists(&ids).and_then(|a| a.BindToHandler::<_, IDataObject>(None, &BHID_DataObject));
        ids.iter().for_each(|p| ILFree(Some(*p)));
        if let Ok(data) = data {
            // No drop source of our own: the shell's default one also draws the drag picture.
            _ = SHDoDragDrop(Some(owner), &data, None::<&IDropSource>, DROPEFFECT_COPY | DROPEFFECT_LINK | DROPEFFECT_MOVE);
        }
    }
}
