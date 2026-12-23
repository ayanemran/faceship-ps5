//! The converter's code does what the recompiled Rust code and the interpreter do: from the same
//! registers and memory, the same registers and memory after it.

use converter::{Loaded, translate};
use sb4_interp_check::*;
use sb4_ppc::Ins;
use sb4_recomp::{Analysis, Config};
use sb4_runtime::mem::{Hardware, install_hardware};
use sb4_runtime::{Cpu, GuestFn, Mem, Ps};
use std::collections::HashMap;
use std::sync::Mutex;

/// The memory the functions may touch: where, and how much.
const WINDOWS: [(u32, u32); 3] = [(0x8000_0000, 0x800), (0x8010_0000, 0x1000), (0x8020_0000, 0x1000)];
/// Where the third is: runs of eight of them, and compares each with its branch.
const THIRD: u32 = 0x8090_0000;
/// Where the second program is: the first's instructions, with registers that are often the same.
const SECOND: u32 = 0x8002_0000;
const ROUNDS: u64 = 60;
/// How many values the registers are, in [`state`].
const PLACES: usize = 32 * 3 + 8 + 4 + 4 + 8 + 1 + 4;

struct Rng(u64);
impl Rng {
    fn new(seed: u64) -> Rng {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }
    fn next(&mut self) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 16) as u32
    }
    fn int(&mut self) -> u32 {
        const SOME: [u32; 12] = [0, 1, 2, 31, 32, 33, 0x7FFF, 0x8000, 0xFFFF, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF];
        match self.next() % 4 {
            0 => SOME[self.next() as usize % SOME.len()],
            1 => self.next() % 64,
            _ => self.next() << 16 ^ self.next(),
        }
    }
    fn float(&mut self) -> f64 {
        const SOME: [f64; 16] =
            [0.0, -0.0, 1.0, -1.5, 0.5, 2.5, f64::INFINITY, f64::NEG_INFINITY, f64::NAN, 1e-310, 1e300, 3.4e38, -2.5e-39, 2147483647.0, -2147483648.0, 2147483648.0];
        match self.next() % 4 {
            0 => SOME[self.next() as usize % SOME.len()],
            1 => (self.next() as i32 as f64) / 65536.0,
            2 => f32::from_bits(self.next() << 16 ^ self.next()) as f64,
            _ => f64::from_bits((self.next() as u64) << 32 | self.next() as u64),
        }
    }
    fn gqr(&mut self) -> u32 {
        const TYPES: [u32; 5] = [0, 4, 5, 6, 7];
        // The usual kind half the time, as only that is the converter's own.
        let mut pick = || if self.next() % 2 == 0 { 0 } else { TYPES[self.next() as usize % TYPES.len()] };
        let (store, load) = (pick(), pick());
        store | (self.next() % 64) << 8 | load << 16 | (self.next() % 64) << 24
    }
}

/// Registers to start from. Of a memory instruction, now and then the hardware's addresses.
fn set(c: &mut Cpu, code: u32, kind: u8, rng: &mut Rng) {
    let op = Ins::new(code, 0).op;
    // (Strings run on for too long for that, and a block is not cleared there.)
    use sb4_ppc::Op::*;
    let hardware = kind == MEMORY && !matches!(op, Lswi | Lswx | Stswi | Stswx | Dcbz | DcbzL) && rng.next() % 5 == 0;
    let two = matches!(code >> 26, 4 | 31) && Ins::new(code, 0).a() != 0;
    for r in 0..32 {
        c.r[r] = match kind {
            // (Two of the first added are one of the hardware's.)
            MEMORY if hardware => (if two { 0x0600_0000 } else { 0x0C00_0000 }) + (rng.next() & 0x3FC),
            MEMORY => 0x8010_0000 + (rng.next() & 0x3FF),
            BRANCH => rng.next() % 200,
            _ => rng.int(),
        };
        c.f[r] = Ps(rng.float(), rng.float());
    }
    if kind == BRANCH {
        c.r[1] = 0x8010_0800;
    }
    for cr in &mut c.cr {
        *cr = (rng.next() % 16) as u8;
    }
    (c.so, c.ov, c.ca) = ((rng.next() % 2) as u8, (rng.next() % 2) as u8, (rng.next() % 2) as u8);
    c.xer_count = (rng.next() % 128) as u8;
    c.lr = rng.int();
    c.ctr = if kind == BRANCH { rng.next() % 4 } else { rng.int() };
    c.fpscr = rng.int();
    c.msr = if rng.next() % 2 == 0 { 0x2000 } else { 0xA000 };
    for gqr in &mut c.gqr {
        *gqr = rng.gqr();
    }
    c.reserve = (rng.next() % 3 != 0).then(|| c.r[(rng.next() % 32) as usize]);
    for n in 272..276 {
        c.spr[n] = rng.int();
    }
}

/// The hardware: what is read is told by the address, and each access is noted.
struct Noted;
static NOTES: Mutex<Vec<u64>> = Mutex::new(Vec::new());
impl Hardware for Noted {
    fn read(&self, addr: u32, size: u32) -> u32 {
        NOTES.lock().unwrap().push((addr as u64) << 8 | size as u64);
        addr.wrapping_mul(0x9E37_79B1) >> (32 - 8 * size)
    }
    fn write(&self, addr: u32, size: u32, value: u32) {
        NOTES.lock().unwrap().extend([(addr as u64) << 8 | size as u64 | 1 << 63, value as u64]);
    }
}

/// Everything a function can change, NaNs alike whatever they carry.
fn state(c: &Cpu, mem: Mem) -> (Vec<u64>, Vec<u8>) {
    let float = |x: f64| if x.is_nan() { u64::MAX } else { x.to_bits() };
    let mut out: Vec<u64> = Vec::with_capacity(200);
    for r in 0..32 {
        out.extend([c.r[r] as u64, float(c.f[r].0), float(c.f[r].1)]);
    }
    out.extend(c.cr.iter().map(|&cr| cr as u64));
    out.extend([c.lr, c.ctr, c.fpscr, c.msr].map(u64::from));
    out.extend([c.so, c.ov, c.ca, c.xer_count].map(u64::from));
    out.extend(c.gqr.iter().map(|&g| g as u64));
    out.push(c.reserve.map_or(u64::MAX, u64::from));
    out.extend(c.spr[272..276].iter().map(|&s| s as u64));
    out.append(&mut NOTES.lock().unwrap());
    (out, WINDOWS.map(|(start, len)| mem.bytes(start, len).unwrap()).concat())
}

fn dol(base: u32, text: &[u8]) -> sb4_dol::Dol {
    let mut d = vec![0u8; 0x100];
    for (at, v) in [(0x00, 0x100), (0x48, base), (0x90, text.len() as u32), (0xE0, base)] {
        d[at..at + 4].copy_from_slice(&v.to_be_bytes());
    }
    d.extend(text);
    sb4_dol::Dol::parse(d).unwrap()
}

fn converted(base: u32, text: &[u8], entries: &[u32]) -> HashMap<u32, GuestFn> {
    let image = translate(&Analysis::run_with(&dol(base, text), entries), &Config::default());
    eprintln!("{} instructions, {} bytes; to the interpreter: {:?}", image.stats.instructions, image.code.len(), image.stats.asked);
    Loaded::new(image, |_| None).unwrap().functions().into_iter().collect()
}

/// Whether the memories differ only in what a stored NaN carries: each byte that does is of a number
/// that is a NaN in both. (Which of two NaNs an addition passes on is told by the order the compiler
/// put them in.)
fn only_nans(m: &[u8], n: &[u8]) -> bool {
    let nan = |m: &[u8], at: usize, len: usize| match m.get(at..at + len) {
        Some(b) if len == 4 => f32::from_be_bytes(b.try_into().unwrap()).is_nan(),
        Some(b) => f64::from_be_bytes(b.try_into().unwrap()).is_nan(),
        None => false,
    };
    (0..m.len()).filter(|&i| m[i] != n[i]).all(|i| [4, 8].iter().any(|&len| (i.saturating_sub(len - 1)..=i).any(|at| nan(m, at, len) && nan(n, at, len))))
}

type Run<'a> = Box<dyn Fn(&mut Cpu) + 'a>;

#[test]
fn converted_code_does_what_the_recompiled_code_does() {
    let mem = Mem::new();
    install_hardware(&Noted);
    mem.write_bytes(BASE, TEXT);
    mem.write_bytes(0x8000_1800, &[0x38, 0x63, 0, 5, 0x4E, 0x80, 0, 0x20]); // a mod's: addi r3, r3, 5; blr
    sb4_runtime::install_functions(&FUNCTIONS);
    let program = sb4_interp::Program { functions: &FUNCTIONS, code: &CODE, noreturn: &[], idle: &[], text: vec![(BASE, TEXT.to_vec())] };
    sb4_interp::install(mem, program);

    // The second program.
    let mut rng = Rng::new(77);
    let mut second: Vec<(u32, u8, &str)> = Vec::new();
    for s in SNIPPETS.iter().filter(|s| s.kind == PLAIN || s.kind == MEMORY) {
        for _ in 0..10 {
            let mut code = s.words[0];
            let op = Ins::new(code, 0).op;
            let mut field = |at: u32| code = code & !(31 << at) | (3 + rng.next() % 3) << at;
            field(21);
            if !matches!(op, sb4_ppc::Op::Mfspr | sb4_ppc::Op::Mtspr) {
                field(16);
                if matches!(s.words[0] >> 26, 4 | 31 | 59 | 63) {
                    field(11);
                }
                if matches!(s.words[0] >> 26, 4 | 59 | 63) {
                    field(6);
                }
            }
            if Ins::new(code, 0).op == op {
                second.push((code, s.kind, s.name));
            }
        }
    }
    // The third program. Each function's instructions use few registers, so that one uses what
    // another just made; a memory instruction's address is made for it first.
    let mut third: Vec<(Vec<u32>, &str)> = Vec::new();
    let plain: Vec<u32> = second.iter().filter(|s| s.1 == PLAIN).map(|s| s.0).collect();
    let memory: Vec<u32> = second.iter().filter(|s| s.1 == MEMORY && !matches!(s.0 >> 26, 4 | 31)).map(|s| s.0).collect();
    for _ in 0..12_000 {
        let mut words = Vec::new();
        while words.len() < 8 {
            if rng.next() % 3 == 0 {
                let code = memory[rng.next() as usize % memory.len()];
                // lis ra, 0x8010; the instruction, of ra: whose load of ra itself is as good as any
                words.extend([15 << 26 | (code >> 16 & 31) << 21 | 0x8010, code]);
            } else {
                words.push(plain[rng.next() as usize % plain.len()]);
            }
        }
        words.push(0x4E80_0020);
        third.push((words, "eight"));
    }
    for i in 0..4000 {
        // cmpwi, cmplwi, cmpw or cmplw of a field; a branch on it, or on another now and then.
        let (field, a, b) = (rng.next() % 2, 3 + rng.next() % 3, 3 + rng.next() % 3);
        let small = rng.next() % 5;
        let compare = match i % 4 {
            0 => 11 << 26 | field << 23 | a << 16 | small.wrapping_sub(2) & 0xFFFF,
            1 => 10 << 26 | field << 23 | a << 16 | small,
            2 => 31 << 26 | field << 23 | a << 16 | b << 11,
            _ => 31 << 26 | field << 23 | a << 16 | b << 11 | 32 << 1,
        };
        let branch = 16 << 26 | (rng.next() % 32) << 21 | (rng.next() % 8) << 16 | 8;
        third.push((vec![compare, branch, 0x3863_0001, 0x4E80_0020], "compare and branch"));
    }
    let text: Vec<u8> = third.iter().flat_map(|(words, _)| words.iter().flat_map(|w| w.to_be_bytes())).collect();
    mem.write_bytes(THIRD, &text);
    let mut at = THIRD;
    let entries: Vec<u32> = third.iter().map(|(words, _)| { at += 4 * words.len() as u32; at - 4 * words.len() as u32 }).collect();
    let sequences = converted(THIRD, &text, &entries);
    let third_entries = entries;

    let text: Vec<u8> = second.iter().flat_map(|&(code, _, _)| [code.to_be_bytes(), 0x4E80_0020u32.to_be_bytes()].concat()).collect();
    assert!(SECOND + (text.len() as u32) < 0x8010_0000);
    mem.write_bytes(SECOND, &text);

    let entries: Vec<u32> = SNIPPETS.iter().map(|s| s.entry).collect();
    let first = converted(BASE, TEXT, &entries);
    let entries: Vec<u32> = (0..second.len() as u32).map(|i| SECOND + 8 * i).collect();
    let again = converted(SECOND, &text, &entries);

    // What to run: its name, how its registers are set, and the two ways.
    let mut all: Vec<(String, u32, u8, Run, Run)> = Vec::new();
    for s in SNIPPETS.iter().filter(|s| s.kind != CHANGED) {
        let (native, ours) = (FUNCTIONS.iter().find(|f| f.0 == s.entry).unwrap().1, first[&s.entry]);
        all.push((format!("{} {:08x?}", s.name, s.words), s.words[0], s.kind, Box::new(native), Box::new(ours)));
    }
    for (i, &(code, kind, name)) in second.iter().enumerate() {
        let entry = entries[i];
        all.push((format!("{name} {code:08x}"), code, kind, Box::new(move |c| sb4_interp::run(c, entry)), Box::new(again[&entry])));
    }

    for ((words, name), &entry) in third.iter().zip(&third_entries) {
        all.push((format!("{name} {words:08x?}"), 0, PLAIN, Box::new(move |c| sb4_interp::run(c, entry)), Box::new(sequences[&entry])));
    }

    let (mut wrong, mut hardware, mut nans) = (Vec::new(), 0, 0);
    let mut c = Cpu::new(mem);
    let noise: Vec<u8> = (0..0x10000).map(|_| rng.next() as u8).collect();
    for (i, (name, code, kind, right, ours)) in all.iter().enumerate() {
        if std::env::var_os("NAMES").is_some() {
            eprintln!("{name}");
        }
        for round in 0..ROUNDS {
            let seed = (i as u64) << 8 | round;
            let ran = [right, ours].map(|run| {
                let mut rng = Rng::new(seed);
                set(&mut c, *code, *kind, &mut rng);
                for (start, len) in WINDOWS {
                    let from = rng.next() as usize & 0x7FFF;
                    mem.write_bytes(start, &noise[from..from + len as usize]);
                }
                run(&mut c);
                state(&c, mem)
            });
            hardware += (ran[0].0.len() > PLACES) as u32;
            if ran[0] != ran[1] && ran[0].0 == ran[1].0 && name.starts_with("eight") && only_nans(&ran[0].1, &ran[1].1) {
                nans += 1;
            } else if ran[0] != ran[1] {
                let [(a, m), (b, n)] = &ran;
                let mut differ: Vec<_> = (0..a.len().max(b.len())).filter(|&i| a.get(i) != b.get(i)).take(4).map(|i| format!("#{i}: {:x?}, ours {:x?}", a.get(i), b.get(i))).collect();
                differ.extend((0..m.len()).filter(|&i| m[i] != n[i]).take(4).map(|i| format!("memory {i:#x}: {:#x}, ours {:#x}", m[i], n[i])));
                wrong.push(format!("{name} (round {round}): {}", differ.join("; ")));
                break;
            }
        }
    }
    let shown = wrong.len().min(40);
    assert!(wrong.is_empty(), "{} of {} differ:\n{}", wrong.len(), all.len(), wrong[..shown].join("\n"));
    eprintln!("{} functions agree, {ROUNDS} runs each", all.len());
    eprintln!("{nans} runs stored another NaN");
    eprintln!("{hardware} runs reached the hardware");
}
