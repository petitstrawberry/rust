use crate::io::{self, BorrowedCursor, IoSlice, IoSliceMut};
use crate::net::{Ipv4Addr, Ipv6Addr, Shutdown, SocketAddr, SocketAddrV4, ToSocketAddrs};
use crate::str::FromStr;
use crate::sync::Mutex;
use crate::sys::pal::abi;
use crate::sys::unsupported;
use crate::time::Duration;
use crate::vec::{IntoIter, Vec};
use crate::{fmt, vec};

const RESOLVERD_SOCKET_PATH: &str = "/tmp/resolverd.sock";
const RESOLVERD_RESPONSE_LIMIT: usize = 4096;

pub struct TcpStream {
    handle: usize,
    peer: Option<SocketAddr>,
}

impl TcpStream {
    /// Return the borrowed Scarlet Native handle backing this stream.
    pub(crate) fn as_raw_handle(&self) -> usize {
        self.handle
    }

    /// Construct a stream that assumes ownership of a Scarlet Native handle.
    ///
    /// # Safety
    ///
    /// `handle` must be an exclusively owned, valid TCP stream handle.
    pub(crate) unsafe fn from_raw_handle(handle: usize) -> Self {
        Self { handle, peer: None }
    }

    /// Consume the stream and transfer ownership of its Scarlet Native handle.
    pub(crate) fn into_raw_handle(self) -> usize {
        core::mem::ManuallyDrop::new(self).handle
    }

    pub fn connect<A: ToSocketAddrs>(addr: A) -> io::Result<TcpStream> {
        super::each_addr(addr, |addr| {
            let raw = socket_addr_to_raw_v4(addr)?;
            let handle = abi::socket_create(
                abi::SOCKET_DOMAIN_INET4,
                abi::SOCKET_TYPE_STREAM,
                abi::SOCKET_PROTOCOL_TCP,
            )
            .map_err(|()| io::ErrorKind::Other)?;
            match syscall_result_to_io(abi::socket_connect_inet(handle, &raw)) {
                Ok(()) => Ok(TcpStream { handle, peer: Some(*addr) }),
                Err(error) => {
                    let _ = abi::handle_close(handle);
                    Err(error)
                }
            }
        })
    }

    pub fn connect_timeout(addr: &SocketAddr, timeout: Duration) -> io::Result<TcpStream> {
        if timeout.is_zero() {
            return Err(io::ErrorKind::InvalidInput.into());
        }

        // FIXME(scarlet): add nonblocking connect or a timed connect syscall.
        // Until then, preserve compatibility with clients that always use
        // connect_timeout by falling back to Scarlet's blocking connect path.
        Self::connect(*addr)
    }

    pub fn set_read_timeout(&self, dur: Option<Duration>) -> io::Result<()> {
        let timeout_ms = duration_to_timeout_ms(dur)?;
        abi::socket_set_read_timeout_ms(self.handle, timeout_ms)
            .map_err(|()| io::ErrorKind::Unsupported.into())
    }

    pub fn set_write_timeout(&self, dur: Option<Duration>) -> io::Result<()> {
        let timeout_ms = duration_to_timeout_ms(dur)?;
        abi::socket_set_write_timeout_ms(self.handle, timeout_ms)
            .map_err(|()| io::ErrorKind::Unsupported.into())
    }

    pub fn read_timeout(&self) -> io::Result<Option<Duration>> {
        abi::socket_read_timeout_ms(self.handle)
            .map(timeout_ms_to_duration)
            .map_err(|()| io::ErrorKind::Unsupported.into())
    }

    pub fn write_timeout(&self) -> io::Result<Option<Duration>> {
        abi::socket_write_timeout_ms(self.handle)
            .map(timeout_ms_to_duration)
            .map_err(|()| io::ErrorKind::Unsupported.into())
    }

    pub fn peek(&self, _: &mut [u8]) -> io::Result<usize> {
        // FIXME(scarlet): expose a socket peek flag or syscall.
        unsupported()
    }

    pub fn read(&self, buf: &mut [u8]) -> io::Result<usize> {
        syscall_result_to_io(abi::stream_read_detailed(self.handle, buf))
    }

    pub fn read_buf(&self, cursor: BorrowedCursor<'_>) -> io::Result<()> {
        crate::io::default_read_buf(|buf| self.read(buf), cursor)
    }

    pub fn read_vectored(&self, bufs: &mut [IoSliceMut<'_>]) -> io::Result<usize> {
        crate::io::default_read_vectored(|buf| self.read(buf), bufs)
    }

    pub fn is_read_vectored(&self) -> bool {
        false
    }

    pub fn write(&self, buf: &[u8]) -> io::Result<usize> {
        syscall_result_to_io(abi::stream_write_detailed(self.handle, buf))
    }

    pub fn write_vectored(&self, bufs: &[IoSlice<'_>]) -> io::Result<usize> {
        crate::io::default_write_vectored(|buf| self.write(buf), bufs)
    }

    pub fn is_write_vectored(&self) -> bool {
        false
    }

    pub fn peer_addr(&self) -> io::Result<SocketAddr> {
        query_socket_address(self.handle, true)
    }

    pub fn socket_addr(&self) -> io::Result<SocketAddr> {
        query_socket_address(self.handle, false)
    }

    pub fn shutdown(&self, how: Shutdown) -> io::Result<()> {
        syscall_result_to_io(abi::socket_shutdown(self.handle, shutdown_to_raw(how)))
    }

    pub fn duplicate(&self) -> io::Result<TcpStream> {
        abi::handle_duplicate(self.handle)
            .map(|handle| TcpStream { handle, peer: self.peer })
            .map_err(|()| io::ErrorKind::Other.into())
    }

    pub fn set_linger(&self, _: Option<Duration>) -> io::Result<()> {
        // FIXME(scarlet): add linger support to Native sockets.
        unsupported()
    }

    pub fn linger(&self) -> io::Result<Option<Duration>> {
        // FIXME(scarlet): add linger support to Native sockets.
        unsupported()
    }

    pub fn set_nodelay(&self, _: bool) -> io::Result<()> {
        // FIXME(scarlet): add TCP_NODELAY support to Native TCP sockets.
        unsupported()
    }

    pub fn nodelay(&self) -> io::Result<bool> {
        // FIXME(scarlet): add TCP_NODELAY support to Native TCP sockets.
        unsupported()
    }

    pub fn set_ttl(&self, _: u32) -> io::Result<()> {
        // FIXME(scarlet): add TTL socket option support.
        unsupported()
    }

    pub fn ttl(&self) -> io::Result<u32> {
        // FIXME(scarlet): add TTL socket option support.
        unsupported()
    }

    pub fn take_error(&self) -> io::Result<Option<io::Error>> {
        abi::socket_take_error(self.handle)
            .map(|error| error.map(io::Error::from_raw_os_error))
            .map_err(|()| io::ErrorKind::Other.into())
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        abi::socket_set_nonblocking(self.handle, nonblocking)
            .map_err(|()| io::ErrorKind::Unsupported.into())
    }
}

impl Drop for TcpStream {
    fn drop(&mut self) {
        let _ = abi::handle_close(self.handle);
    }
}

impl fmt::Debug for TcpStream {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TcpStream").field("handle", &self.handle).finish_non_exhaustive()
    }
}

pub struct TcpListener {
    handle: usize,
    local: SocketAddr,
}

impl TcpListener {
    /// Return the borrowed Scarlet Native handle backing this listener.
    pub(crate) fn as_raw_handle(&self) -> usize {
        self.handle
    }

    /// Construct a listener that assumes ownership of a Scarlet Native handle.
    ///
    /// # Safety
    ///
    /// `handle` must be an exclusively owned, valid TCP listener handle.
    pub(crate) unsafe fn from_raw_handle(handle: usize) -> Self {
        Self { handle, local: SocketAddr::from(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)) }
    }

    /// Consume the listener and transfer ownership of its Scarlet Native handle.
    pub(crate) fn into_raw_handle(self) -> usize {
        core::mem::ManuallyDrop::new(self).handle
    }

    pub fn bind<A: ToSocketAddrs>(addr: A) -> io::Result<TcpListener> {
        super::each_addr(addr, |addr| {
            let raw = socket_addr_to_raw_v4(addr)?;
            let handle = abi::socket_create(
                abi::SOCKET_DOMAIN_INET4,
                abi::SOCKET_TYPE_STREAM,
                abi::SOCKET_PROTOCOL_TCP,
            )
            .map_err(|()| io::ErrorKind::Other)?;
            let result =
                abi::socket_bind_inet(handle, &raw).and_then(|()| abi::socket_listen(handle, 128));
            match result {
                Ok(()) => match query_socket_address(handle, false) {
                    Ok(local) => Ok(TcpListener { handle, local }),
                    Err(error) => {
                        let _ = abi::handle_close(handle);
                        Err(error)
                    }
                },
                Err(error) => {
                    let _ = abi::handle_close(handle);
                    Err(syscall_error_to_io(error))
                }
            }
        })
    }

    pub fn socket_addr(&self) -> io::Result<SocketAddr> {
        query_socket_address(self.handle, false)
    }

    pub fn accept(&self) -> io::Result<(TcpStream, SocketAddr)> {
        let handle = syscall_result_to_io(abi::socket_accept(self.handle))?;
        match query_socket_address(handle, true) {
            Ok(peer) => Ok((TcpStream { handle, peer: Some(peer) }, peer)),
            Err(error) => {
                let _ = abi::handle_close(handle);
                Err(error)
            }
        }
    }

    pub fn duplicate(&self) -> io::Result<TcpListener> {
        abi::handle_duplicate(self.handle)
            .map(|handle| TcpListener { handle, local: self.local })
            .map_err(|()| io::ErrorKind::Other.into())
    }

    pub fn set_ttl(&self, _: u32) -> io::Result<()> {
        // FIXME(scarlet): add TTL socket option support.
        unsupported()
    }

    pub fn ttl(&self) -> io::Result<u32> {
        // FIXME(scarlet): add TTL socket option support.
        unsupported()
    }

    pub fn set_only_v6(&self, _: bool) -> io::Result<()> {
        // IPv6 listeners are unsupported in this backend for now.
        unsupported()
    }

    pub fn only_v6(&self) -> io::Result<bool> {
        // IPv6 listeners are unsupported in this backend for now.
        Ok(false)
    }

    pub fn take_error(&self) -> io::Result<Option<io::Error>> {
        abi::socket_take_error(self.handle)
            .map(|error| error.map(io::Error::from_raw_os_error))
            .map_err(|()| io::ErrorKind::Other.into())
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        abi::socket_set_nonblocking(self.handle, nonblocking)
            .map_err(|()| io::ErrorKind::Unsupported.into())
    }
}

impl Drop for TcpListener {
    fn drop(&mut self) {
        let _ = abi::handle_close(self.handle);
    }
}

impl fmt::Debug for TcpListener {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TcpListener").field("handle", &self.handle).finish_non_exhaustive()
    }
}

pub struct UdpSocket {
    handle: usize,
    local: SocketAddr,
    peer: Mutex<Option<SocketAddr>>,
}

impl UdpSocket {
    /// Return the borrowed Scarlet Native handle backing this socket.
    pub(crate) fn as_raw_handle(&self) -> usize {
        self.handle
    }

    /// Construct a datagram socket that assumes ownership of a Scarlet Native handle.
    ///
    /// # Safety
    ///
    /// `handle` must be an exclusively owned, valid UDP socket handle.
    pub(crate) unsafe fn from_raw_handle(handle: usize) -> Self {
        Self {
            handle,
            local: SocketAddr::from(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)),
            peer: Mutex::new(None),
        }
    }

    /// Consume the socket and transfer ownership of its Scarlet Native handle.
    pub(crate) fn into_raw_handle(self) -> usize {
        core::mem::ManuallyDrop::new(self).handle
    }

    pub fn bind<A: ToSocketAddrs>(addr: A) -> io::Result<UdpSocket> {
        super::each_addr(addr, |addr| {
            let raw = socket_addr_to_raw_v4(addr)?;
            let handle = abi::socket_create(
                abi::SOCKET_DOMAIN_INET4,
                abi::SOCKET_TYPE_DATAGRAM,
                abi::SOCKET_PROTOCOL_UDP,
            )
            .map_err(|()| io::ErrorKind::Other)?;
            match abi::socket_bind_inet(handle, &raw) {
                Ok(()) => match query_socket_address(handle, false) {
                    Ok(local) => Ok(UdpSocket { handle, local, peer: Mutex::new(None) }),
                    Err(error) => {
                        let _ = abi::handle_close(handle);
                        Err(error)
                    }
                },
                Err(error) => {
                    let _ = abi::handle_close(handle);
                    Err(syscall_error_to_io(error))
                }
            }
        })
    }

    pub fn peer_addr(&self) -> io::Result<SocketAddr> {
        query_socket_address(self.handle, true)
    }

    pub fn socket_addr(&self) -> io::Result<SocketAddr> {
        query_socket_address(self.handle, false)
    }

    pub fn recv_from(&self, buf: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        let mut raw_addr = [0; 8];
        let len =
            syscall_result_to_io(abi::socket_recvfrom_detailed(self.handle, buf, &mut raw_addr))?;
        Ok((len, raw_v4_sockaddr_to_socket_addr(&raw_addr)?))
    }

    pub fn peek_from(&self, _: &mut [u8]) -> io::Result<(usize, SocketAddr)> {
        // FIXME(scarlet): expose a socket peek flag or syscall.
        unsupported()
    }

    pub fn send_to(&self, buf: &[u8], addr: &SocketAddr) -> io::Result<usize> {
        let raw_addr = socket_addr_to_raw_v4_sockaddr(addr)?;
        syscall_result_to_io(abi::socket_sendto(self.handle, buf, &raw_addr))
    }

    pub fn duplicate(&self) -> io::Result<UdpSocket> {
        let peer = *self.peer.lock().unwrap();
        abi::handle_duplicate(self.handle)
            .map(|handle| UdpSocket { handle, local: self.local, peer: Mutex::new(peer) })
            .map_err(|()| io::ErrorKind::Other.into())
    }

    pub fn set_read_timeout(&self, dur: Option<Duration>) -> io::Result<()> {
        let timeout_ms = duration_to_timeout_ms(dur)?;
        abi::socket_set_read_timeout_ms(self.handle, timeout_ms)
            .map_err(|()| io::ErrorKind::Unsupported.into())
    }

    pub fn set_write_timeout(&self, dur: Option<Duration>) -> io::Result<()> {
        let timeout_ms = duration_to_timeout_ms(dur)?;
        abi::socket_set_write_timeout_ms(self.handle, timeout_ms)
            .map_err(|()| io::ErrorKind::Unsupported.into())
    }

    pub fn read_timeout(&self) -> io::Result<Option<Duration>> {
        abi::socket_read_timeout_ms(self.handle)
            .map(timeout_ms_to_duration)
            .map_err(|()| io::ErrorKind::Unsupported.into())
    }

    pub fn write_timeout(&self) -> io::Result<Option<Duration>> {
        abi::socket_write_timeout_ms(self.handle)
            .map(timeout_ms_to_duration)
            .map_err(|()| io::ErrorKind::Unsupported.into())
    }

    pub fn set_broadcast(&self, _: bool) -> io::Result<()> {
        // FIXME(scarlet): add broadcast socket option support.
        unsupported()
    }

    pub fn broadcast(&self) -> io::Result<bool> {
        // FIXME(scarlet): add broadcast socket option support.
        unsupported()
    }

    pub fn set_multicast_loop_v4(&self, _: bool) -> io::Result<()> {
        // FIXME(scarlet): add multicast socket option support.
        unsupported()
    }

    pub fn multicast_loop_v4(&self) -> io::Result<bool> {
        // FIXME(scarlet): add multicast socket option support.
        unsupported()
    }

    pub fn set_multicast_ttl_v4(&self, _: u32) -> io::Result<()> {
        // FIXME(scarlet): add multicast socket option support.
        unsupported()
    }

    pub fn multicast_ttl_v4(&self) -> io::Result<u32> {
        // FIXME(scarlet): add multicast socket option support.
        unsupported()
    }

    pub fn set_multicast_loop_v6(&self, _: bool) -> io::Result<()> {
        // IPv6 is unsupported in this backend for now.
        unsupported()
    }

    pub fn multicast_loop_v6(&self) -> io::Result<bool> {
        // IPv6 is unsupported in this backend for now.
        unsupported()
    }

    pub fn join_multicast_v4(&self, _: &Ipv4Addr, _: &Ipv4Addr) -> io::Result<()> {
        // FIXME(scarlet): add multicast group operations.
        unsupported()
    }

    pub fn join_multicast_v6(&self, _: &Ipv6Addr, _: u32) -> io::Result<()> {
        // IPv6 is unsupported in this backend for now.
        unsupported()
    }

    pub fn leave_multicast_v4(&self, _: &Ipv4Addr, _: &Ipv4Addr) -> io::Result<()> {
        // FIXME(scarlet): add multicast group operations.
        unsupported()
    }

    pub fn leave_multicast_v6(&self, _: &Ipv6Addr, _: u32) -> io::Result<()> {
        // IPv6 is unsupported in this backend for now.
        unsupported()
    }

    pub fn set_ttl(&self, _: u32) -> io::Result<()> {
        // FIXME(scarlet): add TTL socket option support.
        unsupported()
    }

    pub fn ttl(&self) -> io::Result<u32> {
        // FIXME(scarlet): add TTL socket option support.
        unsupported()
    }

    pub fn take_error(&self) -> io::Result<Option<io::Error>> {
        abi::socket_take_error(self.handle)
            .map(|error| error.map(io::Error::from_raw_os_error))
            .map_err(|()| io::ErrorKind::Other.into())
    }

    pub fn set_nonblocking(&self, nonblocking: bool) -> io::Result<()> {
        abi::socket_set_nonblocking(self.handle, nonblocking)
            .map_err(|()| io::ErrorKind::Unsupported.into())
    }

    pub fn recv(&self, buf: &mut [u8]) -> io::Result<usize> {
        syscall_result_to_io(abi::stream_read_detailed(self.handle, buf))
    }

    pub fn peek(&self, _: &mut [u8]) -> io::Result<usize> {
        // FIXME(scarlet): expose a socket peek flag or syscall.
        unsupported()
    }

    pub fn send(&self, buf: &[u8]) -> io::Result<usize> {
        syscall_result_to_io(abi::stream_write_detailed(self.handle, buf))
    }

    pub fn connect<A: ToSocketAddrs>(&self, addr: A) -> io::Result<()> {
        super::each_addr(addr, |addr| {
            let raw = socket_addr_to_raw_v4(addr)?;
            syscall_result_to_io(abi::socket_connect_inet(self.handle, &raw))?;
            *self.peer.lock().unwrap() = Some(*addr);
            Ok(())
        })
    }
}

impl Drop for UdpSocket {
    fn drop(&mut self) {
        let _ = abi::handle_close(self.handle);
    }
}

impl fmt::Debug for UdpSocket {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UdpSocket").field("handle", &self.handle).finish_non_exhaustive()
    }
}

pub struct LookupHost {
    addrs: IntoIter<SocketAddr>,
}

impl Iterator for LookupHost {
    type Item = SocketAddr;

    fn next(&mut self) -> Option<SocketAddr> {
        self.addrs.next()
    }
}

pub fn lookup_host(host: &str, port: u16) -> io::Result<LookupHost> {
    if let Ok(addr) = Ipv4Addr::from_str(host) {
        return Ok(LookupHost {
            addrs: vec![SocketAddr::from(SocketAddrV4::new(addr, port))].into_iter(),
        });
    }
    if Ipv6Addr::from_str(host).is_ok() {
        return Err(io::ErrorKind::Unsupported.into());
    }

    Ok(LookupHost { addrs: resolverd_lookup_ipv4(host, port)?.into_iter() })
}

fn resolverd_lookup_ipv4(host: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
    if !is_valid_hostname(host) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "invalid hostname"));
    }

    let handle = abi::socket_create(
        abi::SOCKET_DOMAIN_LOCAL,
        abi::SOCKET_TYPE_STREAM,
        abi::SOCKET_PROTOCOL_DEFAULT,
    )
    .map_err(|()| io::ErrorKind::Other)?;
    let socket = ResolverSocket { handle };

    abi::socket_connect_local(socket.handle, RESOLVERD_SOCKET_PATH.as_bytes())
        .map_err(|()| io::Error::new(io::ErrorKind::ConnectionRefused, "resolverd unavailable"))?;

    let mut request = Vec::with_capacity(host.len() + 3);
    request.extend_from_slice(b"A ");
    request.extend_from_slice(host.as_bytes());
    request.push(b'\n');
    socket.write_all(&request)?;

    parse_resolver_response(&socket.read_response()?, port)
}

struct ResolverSocket {
    handle: usize,
}

impl ResolverSocket {
    fn write_all(&self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            let written = abi::stream_write(self.handle, data)
                .map_err(|()| io::Error::new(io::ErrorKind::Other, "resolver write failed"))?;
            if written == 0 {
                return Err(io::Error::new(
                    io::ErrorKind::WriteZero,
                    "resolver write returned zero",
                ));
            }
            data = &data[written..];
        }
        Ok(())
    }

    fn read_response(&self) -> io::Result<Vec<u8>> {
        let mut response = Vec::new();
        let mut buf = [0; 256];
        loop {
            let read = abi::stream_read(self.handle, &mut buf)
                .map_err(|()| io::Error::new(io::ErrorKind::Other, "resolver read failed"))?;
            if read == 0 {
                break;
            }
            response.extend_from_slice(&buf[..read]);
            if response.contains(&b'\n') {
                break;
            }
            if response.len() > RESOLVERD_RESPONSE_LIMIT {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "resolver response is too large",
                ));
            }
        }
        Ok(response)
    }
}

impl Drop for ResolverSocket {
    fn drop(&mut self) {
        let _ = abi::handle_close(self.handle);
    }
}

fn parse_resolver_response(response: &[u8], port: u16) -> io::Result<Vec<SocketAddr>> {
    let text = crate::str::from_utf8(response)
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "resolver response is not UTF-8"))?
        .trim();

    let Some(rest) = text.strip_prefix("OK ") else {
        return Err(io::Error::new(io::ErrorKind::Other, "resolver error"));
    };

    let mut addrs = Vec::new();
    for item in rest.split_whitespace() {
        let addr = Ipv4Addr::from_str(item).map_err(|_| {
            io::Error::new(io::ErrorKind::InvalidData, "resolver returned invalid IPv4")
        })?;
        addrs.push(SocketAddr::from(SocketAddrV4::new(addr, port)));
    }

    if addrs.is_empty() {
        Err(io::Error::new(io::ErrorKind::NotFound, "resolver returned no addresses"))
    } else {
        Ok(addrs)
    }
}

fn is_valid_hostname(host: &str) -> bool {
    if host.is_empty() || host.len() > 253 {
        return false;
    }

    for label in host.trim_end_matches('.').split('.') {
        if label.is_empty() || label.len() > 63 {
            return false;
        }
        let bytes = label.as_bytes();
        if bytes.first() == Some(&b'-') || bytes.last() == Some(&b'-') {
            return false;
        }
        if !bytes.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'-') {
            return false;
        }
    }

    true
}

fn syscall_result_to_io<T>(result: Result<T, abi::SyscallError>) -> io::Result<T> {
    result.map_err(syscall_error_to_io)
}

fn syscall_error_to_io(error: abi::SyscallError) -> io::Error {
    match error {
        abi::SyscallError::WouldBlock => io::ErrorKind::WouldBlock.into(),
        abi::SyscallError::Interrupted => io::ErrorKind::Interrupted.into(),
        abi::SyscallError::Os(errno) => io::Error::from_raw_os_error(errno),
        abi::SyscallError::Failed => io::ErrorKind::Other.into(),
    }
}

fn query_socket_address(handle: usize, peer: bool) -> io::Result<SocketAddr> {
    let mut address = [0u8; 8];
    if peer {
        syscall_result_to_io(abi::socket_peer_address(handle, &mut address))?;
    } else {
        syscall_result_to_io(abi::socket_local_address(handle, &mut address))?;
    }
    raw_v4_sockaddr_to_socket_addr(&address)
}

fn duration_to_timeout_ms(dur: Option<Duration>) -> io::Result<usize> {
    let Some(dur) = dur else {
        return Ok(0);
    };
    let nanos = dur.as_nanos();
    if nanos == 0 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let timeout_ms = nanos.div_ceil(1_000_000);
    if timeout_ms > i32::MAX as u128 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    Ok(timeout_ms as usize)
}

fn timeout_ms_to_duration(timeout_ms: usize) -> Option<Duration> {
    if timeout_ms == 0 { None } else { Some(Duration::from_millis(timeout_ms as u64)) }
}

fn socket_addr_to_raw_v4(addr: &SocketAddr) -> io::Result<abi::Inet4SocketAddress> {
    match addr {
        SocketAddr::V4(addr) => {
            Ok(abi::Inet4SocketAddress { addr: addr.ip().octets(), port: addr.port() })
        }
        SocketAddr::V6(_) => Err(io::ErrorKind::Unsupported.into()),
    }
}

fn socket_addr_to_raw_v4_sockaddr(addr: &SocketAddr) -> io::Result<[u8; 8]> {
    let raw = socket_addr_to_raw_v4(addr)?;
    let mut sockaddr = [0; 8];
    sockaddr[0] = 2;
    sockaddr[2..6].copy_from_slice(&raw.addr);
    sockaddr[6..8].copy_from_slice(&raw.port.to_be_bytes());
    Ok(sockaddr)
}

fn raw_v4_sockaddr_to_socket_addr(raw: &[u8; 8]) -> io::Result<SocketAddr> {
    if raw[0] != 2 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let port = u16::from_be_bytes([raw[6], raw[7]]);
    Ok(SocketAddr::from(SocketAddrV4::new(Ipv4Addr::new(raw[2], raw[3], raw[4], raw[5]), port)))
}

fn shutdown_to_raw(how: Shutdown) -> usize {
    match how {
        Shutdown::Read => abi::SOCKET_SHUTDOWN_READ,
        Shutdown::Write => abi::SOCKET_SHUTDOWN_WRITE,
        Shutdown::Both => abi::SOCKET_SHUTDOWN_BOTH,
    }
}
