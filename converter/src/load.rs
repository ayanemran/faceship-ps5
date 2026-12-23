//! Puts an [`Image`] in memory that runs, and fills in what it needs of the program.

use crate::{Image, Need};
use sb4_runtime::{Cpu, GuestFn};

/// Code that runs. It stays for the rest of the program.
pub struct Loaded {
    base: *const u8,
    functions: Vec<(u32, u32)>,
    originals: Vec<(u32, u32)>,
}

extern "C" fn single(c: &mut Cpu, code: u32, addr: u32) {
    sb4_interp::single(c, code, addr);
}
extern "C" fn call_indirect(c: &mut Cpu, addr: u32) {
    c.call_indirect(addr);
}
extern "C" fn poll(c: &mut Cpu) {
    c.poll();
}
extern "C" fn idle(c: &mut Cpu) {
    c.idle();
}
extern "C" fn redirect(c: &mut Cpu, entry: u32) -> bool {
    sb4_runtime::interp_redirect(c, entry)
}

impl Loaded {
    /// `hook` gives the program's hook of a name.
    pub fn new(image: &Image, hook: impl Fn(&str) -> Option<GuestFn>) -> Result<Loaded, String> {
        let mut code = image.code.clone();
        for (i, need) in image.needs.iter().enumerate() {
            let at = match need {
                Need::Single => single as *const () as usize,
                Need::CallIndirect => call_indirect as *const () as usize,
                Need::Poll => poll as *const () as usize,
                Need::Idle => idle as *const () as usize,
                Need::Redirect => redirect as *const () as usize,
                Need::PollRequest => &raw const sb4_runtime::cpu::POLL_REQUEST as usize,
                Need::Patched => sb4_runtime::table::patched_bits() as usize,
                Need::Hook(name) => hook(name).ok_or_else(|| format!("the program has no hook {name}"))? as usize,
            };
            code[8 * i..8 * i + 8].copy_from_slice(&(at as u64).to_le_bytes());
        }
        Ok(Loaded { base: runnable(&code)?, functions: image.functions.clone(), originals: image.originals.clone() })
    }

    /// Every function by its guest address, as the runtime's table takes them.
    pub fn functions(&self) -> Vec<(u32, GuestFn)> {
        self.at(&self.functions)
    }
    /// The game's own code of each hooked function.
    pub fn originals(&self) -> Vec<(u32, GuestFn)> {
        self.at(&self.originals)
    }
    fn at(&self, places: &[(u32, u32)]) -> Vec<(u32, GuestFn)> {
        places
            .iter()
            .map(|&(addr, at)| {
                // SAFETY: a function of the image starts there, which takes the `Cpu` in rdi and keeps
                // the registers a function must: as Rust passes one pointer on these systems.
                let f = unsafe { std::mem::transmute::<*const u8, GuestFn>(self.base.add(at as usize)) };
                (addr, f)
            })
            .collect()
    }
}

/// A title's code memory: direct memory, written first and then made to run. (Asking for both at
/// once is granted and faults as it runs: see CONSOLE-RESULTS.md.)
#[cfg(ps5)]
fn runnable(code: &[u8]) -> Result<*const u8, String> {
    use std::ffi::c_void;
    unsafe extern "C" {
        fn sceKernelAllocateMainDirectMemory(bytes: usize, align: usize, kind: i32, start: *mut i64) -> i32;
        fn sceKernelMapDirectMemory(at: *mut *mut c_void, bytes: usize, may: i32, flags: i32, start: i64, align: usize) -> i32;
        fn sceKernelMprotect(at: *const c_void, bytes: usize, may: i32) -> i32;
    }
    const READ: i32 = 1;
    const WRITE: i32 = 2;
    const RUN: i32 = 4;
    let bytes = code.len().next_multiple_of(65536);
    let ok = |what: &str, got: i32| if got == 0 { Ok(()) } else { Err(format!("{what}: {got:#010x}")) };
    let (mut start, mut at) = (0, std::ptr::null_mut());
    // SAFETY: memory of its own, written whole before it is made to run.
    unsafe {
        ok("no memory for the game's code", sceKernelAllocateMainDirectMemory(bytes, 65536, 12, &mut start))?;
        ok("no place for the game's code", sceKernelMapDirectMemory(&mut at, bytes, READ | WRITE, 0, start, 65536))?;
        std::ptr::copy_nonoverlapping(code.as_ptr(), at.cast(), code.len());
        ok("the game's code may not run", sceKernelMprotect(at, bytes, READ | RUN))?;
    }
    Ok(at.cast())
}

#[cfg(not(ps5))]
fn runnable(code: &[u8]) -> Result<*const u8, String> {
    let said = |what: &str| format!("{what}: {}", std::io::Error::last_os_error());
    // SAFETY: memory of its own, written whole before it is made to run.
    unsafe {
        let at = libc::mmap(std::ptr::null_mut(), code.len(), libc::PROT_READ | libc::PROT_WRITE, libc::MAP_PRIVATE | libc::MAP_ANON, -1, 0);
        if at == libc::MAP_FAILED {
            return Err(said("no memory for the game's code"));
        }
        std::ptr::copy_nonoverlapping(code.as_ptr(), at.cast(), code.len());
        if libc::mprotect(at, code.len(), libc::PROT_READ | libc::PROT_EXEC) != 0 {
            return Err(said("the game's code may not run"));
        }
        Ok(at.cast())
    }
}
