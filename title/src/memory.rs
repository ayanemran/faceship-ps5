//! Guest memory in a title. mmap is charged to a title's small "flexible" budget (about 448 MB) even
//! for space nobody may touch, so FaceShip's reservation is refused. The SDK's platform layer
//! reserves address space free of charge and backs parts of it with direct memory.
use crate::tests::R;
use std::ffi::{c_int, c_void};

#[repr(C)]
#[derive(Default)]
struct Shm { direct_start: i64, bytes: usize }
extern "C" {
    fn ps5_vrange_reserve(bytes: usize, hint: *mut c_void, alignment: usize, base: *mut *mut c_void) -> c_int;
    fn ps5_shm_create(bytes: usize, shm: *mut Shm) -> c_int;
    fn ps5_shm_map(shm: *const Shm, offset: usize, bytes: usize, address: *mut c_void, protection: c_int, flags: u32,
        view: *mut *mut c_void) -> c_int;
    fn sceKernelAvailableFlexibleMemorySize(available: *mut usize) -> i32;
    fn sceKernelGetDirectMemorySize() -> i64;
    fn sceKernelAvailableDirectMemorySize(from: i64, to: i64, align: usize, start: *mut i64, available: *mut usize) -> i32;
}
const READ_WRITE: c_int = 3;
const FIXED: u32 = 1;
/// crates/runtime/src/mem.rs: MEM1 and MEM2 at their physical addresses in 1 GB.
const SPACE: usize = 0x4000_0000;
const PIECES: [(usize, usize); 2] = [(0, 0x0180_0000), (0x1000_0000, 0x0400_0000)];

fn ok(call: &str, r: c_int) -> Result<(), String> { if r == 0 { Ok(()) } else { Err(format!("{call}: {r:#010x}")) } }

pub fn budgets() -> String {
    let (mut flexible, mut start, mut direct) = (0, 0, 0);
    unsafe {
        let size = sceKernelGetDirectMemorySize();
        let a = sceKernelAvailableFlexibleMemorySize(&mut flexible);
        let b = sceKernelAvailableDirectMemorySize(0, size, 0x10000, &mut start, &mut direct);
        format!("flexible {} MB free ({a:#x}); direct {} MB in all, largest free piece {} MB ({b:#x})", flexible >> 20, size >> 20, direct >> 20)
    }
}

/// Never freed, as FaceShip keeps its own for the whole run: the screen test then runs beside it.
pub fn guest_memory() -> R {
    unsafe {
        let mut base = std::ptr::null_mut();
        ok("reserve 1 GB", ps5_vrange_reserve(SPACE, std::ptr::null_mut(), 0, &mut base))?;
        let mut shm = Shm::default();
        ok("allocate 88 MB", ps5_shm_create(PIECES.iter().map(|p| p.1).sum(), &mut shm))?;
        let mut offset = 0;
        for (at, len) in PIECES {
            let want = base.cast::<u8>().add(at);
            let mut view = std::ptr::null_mut();
            ok("place a piece", ps5_shm_map(&shm, offset, len, want.cast(), READ_WRITE, FIXED, &mut view))?;
            if view != want.cast() { return Err(format!("placed at {view:p}, not {want:p}")); }
            offset += len;
            let words = std::slice::from_raw_parts_mut(want.cast::<u64>(), len / 8);
            if words.iter().any(|w| *w != 0) { return Err("new memory is not zero".into()); }
            for (i, w) in words.iter_mut().enumerate() { *w = (at + i) as u64; }
        }
        // Read after both are written, so pieces that overlap would show.
        for (at, len) in PIECES {
            let words = std::slice::from_raw_parts(base.cast::<u8>().add(at).cast::<u64>(), len / 8);
            if words.iter().enumerate().any(|(i, w)| std::ptr::read_volatile(w) != (at + i) as u64) { return Err("read back wrong".into()); }
        }
        Ok(format!("1 GB reserved at {base:p}, 88 MB placed in it, zeroed, written and read back"))
    }
}
