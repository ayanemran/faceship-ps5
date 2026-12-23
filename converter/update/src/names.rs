//! A server's address by its name. A title has no resolver of the usual kind (it reads
//! /etc/resolv.conf, which is not there for it), so on the PS5 the system's own is asked.

use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use ureq::http::Uri;
use ureq::unversioned::resolver::{ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::NextTimeout;

#[derive(Debug)]
pub struct Names;

impl Resolver for Names {
    fn resolve(&self, uri: &Uri, _: &ureq::config::Config, _: NextTimeout) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let host = uri.host().ok_or(ureq::Error::HostNotFound)?;
        let port = uri.port_u16().unwrap_or(443);
        let found = look_up(host).map_err(|why| ureq::Error::Io(std::io::Error::other(why)))?;
        let mut out = self.empty();
        for ip in found.into_iter().take(4) {
            out.push(SocketAddr::new(IpAddr::V4(ip), port));
        }
        if out.is_empty() { Err(ureq::Error::HostNotFound) } else { Ok(out) }
    }
}

#[cfg(not(target_os = "freebsd"))]
pub fn look_up(host: &str) -> Result<Vec<Ipv4Addr>, String> {
    let all = std::net::ToSocketAddrs::to_socket_addrs(&(host, 443)).map_err(|e| e.to_string())?;
    Ok(all.filter_map(|a| if let IpAddr::V4(ip) = a.ip() { Some(ip) } else { None }).collect())
}

#[cfg(target_os = "freebsd")]
pub fn look_up(host: &str) -> Result<Vec<Ipv4Addr>, String> {
    use std::ffi::{CString, c_char, c_int};
    unsafe extern "C" {
        fn sceNetInit() -> c_int;
        fn sceNetPoolCreate(name: *const c_char, size: c_int, flags: c_int) -> c_int;
        fn sceNetPoolDestroy(pool: c_int) -> c_int;
        fn sceNetResolverCreate(name: *const c_char, pool: c_int, flags: c_int) -> c_int;
        fn sceNetResolverDestroy(resolver: c_int) -> c_int;
        fn sceNetResolverStartNtoa(resolver: c_int, host: *const c_char, out: *mut [u8; 4], timeout_us: c_int, retries: c_int, flags: c_int) -> c_int;
    }
    let name = CString::new(host).map_err(|e| e.to_string())?;
    let ok = |call: &str, n: c_int| if n < 0 { Err(format!("{call}: {n:#010x}")) } else { Ok(n) };
    // SAFETY: plain calls; `name` and `ip` outlive them. A second sceNetInit does nothing.
    unsafe {
        sceNetInit();
        let pool = ok("sceNetPoolCreate", sceNetPoolCreate(c"faceship".as_ptr(), 64 << 10, 0))?;
        let mut ip = [0; 4];
        let done = ok("sceNetResolverCreate", sceNetResolverCreate(c"faceship".as_ptr(), pool, 0)).and_then(|resolver| {
            let done = ok("the name lookup", sceNetResolverStartNtoa(resolver, name.as_ptr(), &mut ip, 3_000_000, 2, 0));
            sceNetResolverDestroy(resolver);
            done
        });
        sceNetPoolDestroy(pool);
        done.map(|_| vec![Ipv4Addr::from(ip)])
    }
}
