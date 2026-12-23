//! The connection to a server. On the PS5 it goes by the system's own calls, sceNet: with those
//! of Rust's std the first request was refused (error 13), though a plain socket and connect are not.

#[cfg(not(target_os = "freebsd"))]
use std::net::SocketAddr;
use std::time::Duration;
use ureq::unversioned::transport::{Buffers, ConnectionDetails, Connector, Either, LazyBuffers, NextTimeout, Transport};
use ureq::{Error, Timeout};

#[derive(Debug)]
pub struct Sockets;

impl<In: Transport> Connector<In> for Sockets {
    type Out = Either<In, Line>;

    fn connect(&self, details: &ConnectionDetails, chained: Option<In>) -> Result<Option<Self::Out>, Error> {
        if chained.is_some() {
            return Ok(chained.map(Either::A));
        }
        let mut last = Error::HostNotFound;
        for addr in &details.addrs {
            match Socket::connect(*addr) {
                Ok(socket) => {
                    let buffers = LazyBuffers::new(details.config.input_buffer_size(), details.config.output_buffer_size());
                    return Ok(Some(Either::B(Line { socket, buffers })));
                }
                Err(e) => last = Error::Io(e),
            }
        }
        Err(last)
    }
}

pub struct Line {
    socket: Socket,
    buffers: LazyBuffers,
}

impl std::fmt::Debug for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Line")
    }
}

/// Nothing moves for so long: it is given up.
const STALL: Duration = Duration::from_secs(20);

fn wait(timeout: &NextTimeout) -> Duration {
    timeout.not_zero().map_or(STALL, |t| (*t).min(STALL)).max(Duration::from_millis(1))
}

fn said(error: std::io::Error, reason: Timeout) -> Error {
    match error.kind() {
        std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => Error::Timeout(reason),
        _ => Error::Io(error),
    }
}

impl Transport for Line {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        let mut left = &self.buffers.output()[..amount];
        while !left.is_empty() {
            match self.socket.send(left, wait(&timeout)).map_err(|e| said(e, timeout.reason))? {
                0 => return Err(Error::Io(std::io::ErrorKind::WriteZero.into())),
                n => left = &left[n..],
            }
        }
        Ok(())
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        let into = self.buffers.input_append_buf();
        let n = self.socket.receive(into, wait(&timeout)).map_err(|e| said(e, timeout.reason))?;
        self.buffers.input_appended(n);
        Ok(n > 0)
    }

    /// Each request has a connection of its own.
    fn is_open(&mut self) -> bool {
        false
    }
}

#[cfg(not(target_os = "freebsd"))]
struct Socket(std::net::TcpStream);

#[cfg(not(target_os = "freebsd"))]
impl Socket {
    fn connect(addr: SocketAddr) -> std::io::Result<Self> {
        std::net::TcpStream::connect(addr).map(Self)
    }
    fn send(&mut self, bytes: &[u8], wait: Duration) -> std::io::Result<usize> {
        self.0.set_write_timeout(Some(wait))?;
        std::io::Write::write(&mut self.0, bytes)
    }
    fn receive(&mut self, into: &mut [u8], wait: Duration) -> std::io::Result<usize> {
        self.0.set_read_timeout(Some(wait))?;
        std::io::Read::read(&mut self.0, into)
    }
}

#[cfg(target_os = "freebsd")]
use console::Socket;

#[cfg(target_os = "freebsd")]
mod console {
    use std::ffi::{c_char, c_int, c_void};
    use std::io::{Error, ErrorKind, Result};
    use std::net::SocketAddr;
    use std::time::{Duration, Instant};

    unsafe extern "C" {
        fn sceNetInit() -> c_int;
        fn sceNetSocket(name: *const c_char, family: c_int, kind: c_int, protocol: c_int) -> c_int;
        fn sceNetConnect(socket: c_int, to: *const Address, size: u32) -> c_int;
        fn sceNetSend(socket: c_int, from: *const c_void, size: usize, flags: c_int) -> c_int;
        fn sceNetRecv(socket: c_int, to: *mut c_void, size: usize, flags: c_int) -> c_int;
        fn sceNetSocketClose(socket: c_int) -> c_int;
    }

    /// An IPv4 address as the system takes it.
    #[repr(C)]
    struct Address {
        size: u8,
        family: u8,
        port: [u8; 2],
        ip: [u8; 4],
        rest: [u8; 8],
    }
    const INTERNET: c_int = 2;
    const STREAM: c_int = 1;
    /// Comes back at once when there is nothing yet. (The time to wait cannot be left to the system:
    /// `sceNetSetsockopt` refuses it, 0x80410116.)
    const AT_ONCE: c_int = 0x80;
    const AGAIN: c_int = 35;
    const PAUSE: Duration = Duration::from_millis(1);

    /// sceNet's errors are 0x804101xx, with FreeBSD's number of the error at the end.
    fn ok(call: &str, n: c_int) -> Result<usize> {
        match n {
            0.. => Ok(n as usize),
            _ if matches!(n & 0xff, AGAIN | 60) => Err(ErrorKind::TimedOut.into()),
            _ => Err(Error::other(format!("{call}: {n:#010x}"))),
        }
    }

    pub struct Socket(c_int);

    impl Socket {
        pub fn connect(addr: SocketAddr) -> Result<Self> {
            let SocketAddr::V4(to) = addr else { return Err(ErrorKind::Unsupported.into()) };
            let at = Address { size: 16, family: INTERNET as u8, port: to.port().to_be_bytes(), ip: to.ip().octets(), rest: [0; 8] };
            // SAFETY: plain calls on values that outlive them. A second sceNetInit does nothing.
            unsafe {
                sceNetInit();
                let socket = Self(ok("sceNetSocket", sceNetSocket(c"faceship".as_ptr(), INTERNET, STREAM, 0))? as c_int);
                ok("sceNetConnect", sceNetConnect(socket.0, &at, 16))?;
                Ok(socket)
            }
        }
        /// Calls until it has done something, or `wait` is over.
        fn until(&self, call: &str, wait: Duration, mut act: impl FnMut(c_int) -> c_int) -> Result<usize> {
            let began = Instant::now();
            loop {
                match act(AT_ONCE) {
                    n if n < 0 && n & 0xff == AGAIN && began.elapsed() < wait => std::thread::sleep(PAUSE),
                    n => return ok(call, n),
                }
            }
        }
        pub fn send(&mut self, bytes: &[u8], wait: Duration) -> Result<usize> {
            // SAFETY: `bytes` is as long as it says.
            self.until("sceNetSend", wait, |flags| unsafe { sceNetSend(self.0, bytes.as_ptr().cast(), bytes.len(), flags) })
        }
        pub fn receive(&mut self, into: &mut [u8], wait: Duration) -> Result<usize> {
            // SAFETY: as above.
            self.until("sceNetRecv", wait, |flags| unsafe { sceNetRecv(self.0, into.as_mut_ptr().cast(), into.len(), flags) })
        }
    }

    impl Drop for Socket {
        fn drop(&mut self) {
            // SAFETY: it is this one's own, and closed once.
            unsafe { sceNetSocketClose(self.0) };
        }
    }
}
