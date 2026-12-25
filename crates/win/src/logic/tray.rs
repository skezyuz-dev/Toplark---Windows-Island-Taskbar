//! What programs send to the taskbar through Shell_NotifyIcon, and how we answer clicks.
//!
//! The message is a WM_COPYDATA whose layout is the 32-bit NOTIFYICONDATAW on every Windows.

pub const NIM_ADD: u32 = 0;
pub const NIM_MODIFY: u32 = 1;
pub const NIM_DELETE: u32 = 2;
pub const NIM_SETVERSION: u32 = 4;
const NIF_MESSAGE: u32 = 1;
const NIF_ICON: u32 = 2;
const NIF_TIP: u32 = 4;
const NIF_STATE: u32 = 8;
const NIF_GUID: u32 = 0x20;
const SIGNATURE: u32 = 0x3475_3423;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TrayMessage {
    pub op: u32,
    pub hwnd: u32,
    pub uid: u32,
    pub callback: Option<u32>,
    pub hicon: Option<u32>,
    pub tip: Option<String>,
    pub hidden: Option<bool>,
    pub version: u32,
    pub guid: Option<[u8; 16]>,
}

pub fn parse(data: &[u8]) -> Option<TrayMessage> {
    let u = |i: usize| Some(u32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?));
    if u(0)? != SIGNATURE {
        return None;
    }
    let op = u(4)?;
    let nid = 8;
    let (size, flags) = (u(nid)? as usize, u(nid + 12)?);
    // Offsets inside NOTIFYICONDATA32; fields beyond `size` belong to newer versions than the sender's.
    let has = |end: usize| size >= end;
    let tip_len = if has(24 + 256) { 128 } else { 64 };
    let tip = (flags & NIF_TIP != 0).then(|| {
        let units: Vec<u16> =
            data.get(nid + 24..).unwrap_or(&[]).chunks_exact(2).take(tip_len).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
        String::from_utf16_lossy(&units)
    });
    let (state, mask) = if has(288) { (u(nid + 280).unwrap_or(0), u(nid + 284).unwrap_or(0)) } else { (0, 0) };
    let guid = (flags & NIF_GUID != 0 && has(952)).then(|| data.get(nid + 936..nid + 952)?.try_into().ok()).flatten();
    Some(TrayMessage {
        op,
        hwnd: u(nid + 4)?,
        uid: u(nid + 8)?,
        callback: if flags & NIF_MESSAGE != 0 { u(nid + 16) } else { None },
        hicon: if flags & NIF_ICON != 0 { u(nid + 20) } else { None },
        tip,
        hidden: (flags & NIF_STATE != 0 && mask & 1 != 0).then_some(state & 1 != 0),
        version: if has(804) { u(nid + 800).unwrap_or(0) } else { 0 },
        guid,
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Left,
    Right,
    Middle,
}
/// (wParam, lParam) pairs to post to the icon's window for one click at a screen position.
pub fn click_messages(version: u32, uid: u32, press: Press, x: i32, y: i32) -> Vec<(usize, isize)> {
    const MOVE: u32 = 0x200;
    const CONTEXT: u32 = 0x7B;
    const SELECT: u32 = 0x400;
    let mut ev = match press {
        Press::Left => vec![MOVE, 0x201, 0x202],
        Press::Right => vec![MOVE, 0x204, 0x205],
        Press::Middle => vec![MOVE, 0x207, 0x208],
    };
    if version >= 3 {
        match press {
            Press::Left => ev.push(SELECT),
            Press::Right => ev.push(CONTEXT),
            Press::Middle => {}
        }
    }
    let pack = |lo: u32, hi: u32| (lo & 0xffff | (hi & 0xffff) << 16) as usize;
    ev.into_iter()
        .map(|m| if version >= 4 { (pack(x as u32, y as u32), pack(m, uid) as isize) } else { (uid as usize, m as isize) })
        .collect()
}

/// Icons Windows draws itself; our bar has its own for these.
pub fn is_system_icon(guid: &[u8; 16]) -> bool {
    // {7820AE73..78-23E3-4229-82C1-E41CB67D5B9C}: volume, network, power, action centre...
    guid[1..4] == [0xAE, 0x20, 0x78] && guid[4..] == [0xE3, 0x23, 0x29, 0x42, 0x82, 0xC1, 0xE4, 0x1C, 0xB6, 0x7D, 0x5B, 0x9C]
}

#[cfg(test)]
mod tests {
    use super::*;
    fn msg(flags: u32) -> Vec<u8> {
        let mut v = vec![0u8; 8 + 956];
        let mut put = |i: usize, x: u32| v[i..i + 4].copy_from_slice(&x.to_le_bytes());
        put(0, SIGNATURE);
        put(4, NIM_ADD);
        put(8, 956);
        put(12, 0x1234);
        put(16, 7);
        put(20, flags);
        put(24, 0x8001);
        put(28, 0xABC);
        put(8 + 280, 1);
        put(8 + 284, 1);
        put(8 + 800, 4);
        for (i, c) in "Tip é".encode_utf16().enumerate() {
            v[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        v[8 + 936] = 0x73;
        v
    }
    #[test]
    fn reads_every_field() {
        let m = parse(&msg(0x3f)).unwrap();
        assert_eq!((m.op, m.hwnd, m.uid, m.callback, m.hicon), (NIM_ADD, 0x1234, 7, Some(0x8001), Some(0xABC)));
        assert_eq!((m.tip.as_deref(), m.hidden, m.version), (Some("Tip é"), Some(true), 4));
        assert_eq!(m.guid.unwrap()[0], 0x73);
        let m = parse(&msg(0)).unwrap();
        assert_eq!((m.tip, m.hidden, m.guid, m.hicon), (None, None, None, None));
    }
    #[test]
    fn short_or_foreign_data_is_refused() {
        let v = msg(0x3f);
        for n in 0..v.len() {
            let _ = parse(&v[..n]);
        }
        assert_eq!(parse(&v[..20]), None);
        assert_eq!(parse(&[0; 100]), None);
    }
    #[test]
    fn click_protocols() {
        assert_eq!(click_messages(0, 7, Press::Left, 5, 6), [(7, 0x200), (7, 0x201), (7, 0x202)]);
        let v4 = click_messages(4, 7, Press::Right, 5, 6);
        assert_eq!(v4.last(), Some(&(5 | 6 << 16, 0x7B | 7 << 16)));
        assert_eq!(click_messages(4, 1, Press::Left, -1, 0)[0].0, 0xffff);
    }
    #[test]
    fn system_guids() {
        let g = [0x73, 0xAE, 0x20, 0x78, 0xE3, 0x23, 0x29, 0x42, 0x82, 0xC1, 0xE4, 0x1C, 0xB6, 0x7D, 0x5B, 0x9C];
        assert!(is_system_icon(&g) && !is_system_icon(&[0; 16]));
    }
}
