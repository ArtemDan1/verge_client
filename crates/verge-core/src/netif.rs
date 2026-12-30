//! Физический сетевой интерфейс: сокет, привязанный к нему, идёт мимо туннеля.

use std::io;
use std::net::SocketAddr;
use std::num::NonZeroU32;

use socket2::{Domain, Socket, Type};

/// Интерфейс маршрута по умолчанию. На Windows спрашивать до подъёма туннеля:
/// после него лучший маршрут ведёт в него самого.
#[cfg(unix)]
pub fn default_interface() -> Option<u32> {
    // Туннель добавляет свои маршруты поверх, а `default` остаётся физическим.
    let out = std::process::Command::new("/sbin/route").args(["-n", "get", "default"]).output().ok()?;
    let route = String::from_utf8_lossy(&out.stdout);
    let name = route.lines().find_map(|l| l.trim().strip_prefix("interface:"))?.trim();
    let name = std::ffi::CString::new(name).ok()?;
    // SAFETY: строка завершена нулём и живёт на время вызова.
    NonZeroU32::new(unsafe { libc::if_nametoindex(name.as_ptr()) }).map(NonZeroU32::get)
}

#[cfg(windows)]
pub fn default_interface() -> Option<u32> {
    use windows_sys::Win32::NetworkManagement::IpHelper::GetBestInterface;

    let mut index = 0;
    let destination = u32::from_ne_bytes([1, 1, 1, 1]);
    // SAFETY: выходной параметр на стеке.
    (unsafe { GetBestInterface(destination, &mut index) } == 0 && index != 0).then_some(index)
}

#[cfg(unix)]
fn bind(socket: &Socket, address: SocketAddr, interface: NonZeroU32) -> io::Result<()> {
    if address.is_ipv4() {
        socket.bind_device_by_index_v4(Some(interface))
    } else {
        socket.bind_device_by_index_v6(Some(interface))
    }
}

#[cfg(windows)]
fn bind(socket: &Socket, address: SocketAddr, interface: NonZeroU32) -> io::Result<()> {
    use std::os::windows::io::AsRawSocket;
    use windows_sys::Win32::Networking::WinSock::{
        IP_UNICAST_IF, IPPROTO_IP, IPPROTO_IPV6, IPV6_UNICAST_IF, setsockopt,
    };

    // Индекс для IPv4 передаётся в сетевом порядке байт, для IPv6 — в обычном.
    let (level, name, value) = if address.is_ipv4() {
        (IPPROTO_IP, IP_UNICAST_IF, interface.get().to_be())
    } else {
        (IPPROTO_IPV6, IPV6_UNICAST_IF, interface.get())
    };
    // SAFETY: сокет открыт, значение передаётся со своим размером.
    let result = unsafe {
        setsockopt(socket.as_raw_socket() as usize, level, name, (&raw const value).cast(), size_of::<u32>() as i32)
    };
    if result == 0 { Ok(()) } else { Err(io::Error::last_os_error()) }
}

/// Неблокирующий сокет в сторону `address`, привязанный к `interface`.
pub(crate) fn bound(address: SocketAddr, kind: Type, interface: u32) -> io::Result<Socket> {
    let socket = Socket::new(Domain::for_address(address), kind, None)?;
    if let Some(interface) = NonZeroU32::new(interface) {
        bind(&socket, address, interface)?;
    }
    socket.set_nonblocking(true)?;
    Ok(socket)
}
