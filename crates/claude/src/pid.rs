//! Which process is at the other end of a loopback connection.
use std::net::SocketAddr;

#[cfg(windows)]
pub fn of_peer(peer: SocketAddr, server_port: u16) -> Option<u32> {
    use windows::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, MIB_TCPROW_OWNER_PID, TCP_TABLE_OWNER_PID_CONNECTIONS};
    use windows::Win32::Networking::WinSock::AF_INET;
    const ROW: usize = std::mem::size_of::<MIB_TCPROW_OWNER_PID>();
    // Ports are kept in network byte order in the low half.
    let port = |raw: u32| u16::from_be(raw as u16);
    // The table can grow between the call that asks for its size and the one that reads it.
    let mut size = 32 * 1024u32;
    for _ in 0..4 {
        let mut buf = vec![0u8; size as usize];
        // SAFETY: `buf` holds `size` bytes and the call writes no more than that.
        let e = unsafe { GetExtendedTcpTable(Some(buf.as_mut_ptr().cast()), &mut size, false, AF_INET.0 as u32, TCP_TABLE_OWNER_PID_CONNECTIONS, 0) };
        if e != 0 {
            size = size.saturating_add(4096);
            continue;
        }
        let count = u32::from_ne_bytes(buf.get(..4)?.try_into().ok()?) as usize;
        return buf[4..].chunks_exact(ROW).take(count).find_map(|row| {
            // SAFETY: `row` is exactly one row long and any bit pattern is a valid row of integers.
            let r: MIB_TCPROW_OWNER_PID = unsafe { std::ptr::read_unaligned(row.as_ptr().cast()) };
            (port(r.dwLocalPort) == peer.port() && port(r.dwRemotePort) == server_port && r.dwOwningPid != 0).then_some(r.dwOwningPid)
        });
    }
    None
}

#[cfg(not(windows))]
pub fn of_peer(_: SocketAddr, _: u16) -> Option<u32> {
    None
}
