//! The game's functions as x86-64 code. Each instruction becomes a few of the processor's, with the
//! guest's registers kept where Rust's code keeps them, in the [`Cpu`]: what `sb4_recomp::codegen`
//! says of an instruction in Rust is said here in code. What is rare is left to the interpreter,
//! one instruction at a time ([`Asker::ask`]), as is every access to the hardware's registers.

use crate::asm::*;
use sb4_ppc::{Ins, Op, spr};
use sb4_recomp::{Analysis, Config, Function};
use sb4_runtime::{Cpu, Ps};
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::mem::offset_of;

const R: usize = offset_of!(Cpu, r);
const F: usize = offset_of!(Cpu, f);
const LR: usize = offset_of!(Cpu, lr);
const CTR: usize = offset_of!(Cpu, ctr);
const CR: usize = offset_of!(Cpu, cr);
const SO: usize = offset_of!(Cpu, so);
const CA: usize = offset_of!(Cpu, ca);
const GQR: usize = offset_of!(Cpu, gqr);
const MSR: usize = offset_of!(Cpu, msr);
const MEM: usize = offset_of!(Cpu, mem);

fn r(i: usize) -> usize {
    R + 4 * i
}
fn f(i: usize) -> usize {
    F + size_of::<Ps>() * i
}
/// The second of a register's two numbers.
fn f1(i: usize) -> usize {
    f(i) + 8
}

/// What the code needs of the program around it: each an address in the image's first bytes,
/// filled in where it is loaded.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Need {
    /// `fn(cpu, code, address)`: runs one instruction.
    Single,
    /// `fn(cpu, address)`: calls the function at a guest address.
    CallIndirect,
    /// `fn(cpu)`: a loop was asked to stop.
    Poll,
    /// `fn(cpu)`: a loop that waits for an interrupt.
    Idle,
    /// `fn(cpu, address) -> bool`: runs a function a mod changed from memory.
    Redirect,
    /// The number that is not 0 when loops are to stop.
    PollRequest,
    /// The bits of the functions mods changed.
    Patched,
    /// The hook of this name.
    Hook(String),
}

/// The game's code, made for no address in particular.
pub struct Image {
    pub code: Vec<u8>,
    /// What each eight bytes from the start are to be.
    pub needs: Vec<Need>,
    /// Every function by its guest address, and where in `code` it starts.
    pub functions: Vec<(u32, u32)>,
    /// The game's own code of each hooked function.
    pub originals: Vec<(u32, u32)>,
    pub stats: Stats,
}

#[derive(Default, Debug)]
pub struct Stats {
    pub instructions: u64,
    /// Instructions left to the interpreter, by name.
    pub asked: BTreeMap<&'static str, u64>,
}

/// An instruction of the hardware's registers, or otherwise out of the ordinary, put aside until
/// the function's end: the interpreter runs it, and the code goes on after it.
struct Aside {
    from: Label,
    back: Label,
    what: Slow,
}
enum Slow {
    Ask { code: u32, addr: u32 },
    Poll,
    Redirect { entry: u32 },
}

struct Translator<'a> {
    a: Asm,
    analysis: &'a Analysis,
    config: &'a Config,
    slots: BTreeMap<Need, Label>,
    sign: Label,
    functions: HashMap<u32, Label>,
    blocks: HashMap<u32, Label>,
    asides: Vec<Aside>,
    /// The compare the instruction before was.
    compare: Option<Ins>,
    stats: Stats,
}

pub fn translate(analysis: &Analysis, config: &Config) -> Image {
    let mut needs = vec![Need::Single, Need::CallIndirect, Need::Poll, Need::Idle, Need::Redirect, Need::PollRequest, Need::Patched];
    let hooks: BTreeSet<&String> = config.hooks.values().collect();
    needs.extend(hooks.into_iter().map(|name| Need::Hook(name.clone())));

    let mut a = Asm::default();
    // (About 33 bytes come of an instruction: room at once, not by growing.)
    a.code.reserve(40 * analysis.functions.iter().map(|f| f.instruction_count() as usize).sum::<usize>());
    let mut slots = BTreeMap::new();
    for need in &needs {
        let label = a.label();
        a.place(label);
        a.bytes(&[0; 8]);
        slots.insert(need.clone(), label);
    }
    a.bytes(&vec![0; a.code.len().next_multiple_of(16) - a.code.len()]);
    // Both signs, for turning them round.
    let sign = a.label();
    a.place(sign);
    a.bytes(&(1u128 << 127 | 1 << 63).to_le_bytes());

    let functions = analysis.functions.iter().map(|f| (f.entry, a.label())).collect();
    let mut t = Translator { a, analysis, config, slots, sign, functions, blocks: HashMap::new(), asides: Vec::new(), compare: None, stats: Stats::default() };
    let mut originals = Vec::new();
    for (number, function) in analysis.functions.iter().enumerate() {
        t.a.bytes(&vec![0xCC; t.a.code.len().next_multiple_of(16) - t.a.code.len()]);
        let entry = t.functions[&function.entry];
        t.a.place(entry);
        if let Some(hook) = config.hooks.get(&function.entry) {
            // Who calls it reaches the hook; the game's own code stays for that one to call.
            let slot = t.slots[&Need::Hook(hook.clone())];
            t.a.jump_at(slot);
            originals.push((function.entry, t.a.code.len() as u32));
            t.function(function, None);
        } else {
            t.function(function, Some(number));
        }
    }
    t.a.finish();
    let functions = analysis.functions.iter().map(|f| (f.entry, t.a.place_of(t.functions[&f.entry]).unwrap() as u32)).collect();
    Image { code: t.a.code, needs, functions, originals, stats: t.stats }
}

/// How a memory access goes: what is moved, and which way.
#[derive(Clone, Copy)]
enum Access {
    Load8,
    Load16,
    Load16Signed,
    Load32,
    LoadSingle,
    LoadDouble,
    Store8,
    Store16,
    Store32,
    StoreSingle,
    StoreDouble,
    /// The low word of a floating-point register.
    StoreWord,
}

impl Translator<'_> {
    fn slot(&self, need: Need) -> Label {
        self.slots[&need]
    }
    /// Calls one of the program's functions with the guest's registers.
    fn help(&mut self, need: Need) {
        let slot = self.slot(need);
        self.a.bytes(&[0x48, 0x89, 0xDF]); // mov rdi, rbx
        self.a.call_at(slot);
    }
    fn leave(&mut self) {
        self.a.bytes(&[0x5B, 0xC3]); // pop rbx; ret
    }
    /// Has the interpreter run the instruction.
    fn ask(&mut self, ins: &Ins) {
        *self.stats.asked.entry(ins.op.mnemonic()).or_default() += 1;
        self.a.mov_imm(SI, ins.code);
        self.a.mov_imm(DX, ins.addr);
        self.help(Need::Single);
    }
    /// Puts something aside: where to jump to for it, and where it comes back to.
    fn aside(&mut self, what: Slow) -> (Label, Label) {
        let (from, back) = (self.a.label(), self.a.label());
        self.asides.push(Aside { from, back, what });
        (from, back)
    }

    fn function(&mut self, function: &Function, number: Option<usize>) {
        self.blocks = function.blocks.iter().map(|b| (b.start, self.a.label())).collect();
        self.a.bytes(&[0x53, 0x48, 0x89, 0xFB]); // push rbx; mov rbx, rdi
        if let Some(number) = number {
            let bits = self.slot(Need::Patched);
            self.a.on_label(&[0x48, 0x8B], AX, bits);
            self.a.bytes(&[0xF6, 0x80]); // test byte [rax + …], …
            self.a.imm32(number as u32 / 8);
            self.a.bytes(&[1 << (number % 8)]);
            let (from, back) = self.aside(Slow::Redirect { entry: function.entry });
            self.a.jump_if(NOT_EQUAL, from);
            self.a.place(back);
        }
        if function.blocks[0].start != function.entry {
            let entry = self.blocks[&function.entry];
            self.a.jump(entry);
        }
        for (i, block) in function.blocks.iter().enumerate() {
            let here = self.blocks[&block.start];
            self.a.place(here);
            let mut ended = false;
            for addr in (block.start..block.end).step_by(4) {
                let ins = self.analysis.code.ins(addr).expect("a block's instruction is code");
                ended = self.instruction(&ins);
                self.compare = matches!(ins.op, Op::Cmp | Op::Cmpl | Op::Cmpi | Op::Cmpli).then_some(ins);
                self.stats.instructions += 1;
            }
            if !ended {
                match self.blocks.get(&block.end) {
                    Some(&next) => {
                        if function.blocks.get(i + 1).is_none_or(|b| b.start != block.end) {
                            self.a.jump(next);
                        }
                    }
                    None => self.goto(block.end, block.end),
                }
            }
        }
        for aside in std::mem::take(&mut self.asides) {
            self.a.place(aside.from);
            match aside.what {
                Slow::Ask { code, addr } => {
                    self.a.mov_imm(SI, code);
                    self.a.mov_imm(DX, addr);
                    self.help(Need::Single);
                }
                Slow::Poll => self.help(Need::Poll),
                Slow::Redirect { entry } => {
                    self.a.mov_imm(SI, entry);
                    self.help(Need::Redirect);
                    self.a.bytes(&[0x84, 0xC0]); // test al, al
                    self.a.jump_if(EQUAL, aside.back);
                    self.leave();
                    continue;
                }
            }
            self.a.jump(aside.back);
        }
    }

    // ---- going elsewhere ------------------------------------------------------------------

    /// Goes to `target` for good.
    fn goto(&mut self, target: u32, from: u32) {
        if let Some(&block) = self.blocks.get(&target) {
            // As in the Rust code: a loop's way back lets the runtime stop it.
            if self.config.idle.contains(&from) {
                self.help(Need::Idle);
            } else if target <= from {
                let request = self.slot(Need::PollRequest);
                self.a.on_label(&[0x48, 0x8B], AX, request);
                self.a.bytes(&[0x83, 0x38, 0x00]); // cmp dword [rax], 0
                let (from, back) = self.aside(Slow::Poll);
                self.a.jump_if(NOT_EQUAL, from);
                self.a.place(back);
            }
            self.a.jump(block);
        } else if let Some(&function) = self.functions.get(&target) {
            self.a.bytes(&[0x48, 0x89, 0xDF, 0x5B]); // mov rdi, rbx; pop rbx
            self.a.jump(function);
        } else {
            self.a.mov_imm(SI, target);
            self.help(Need::CallIndirect);
            self.leave();
        }
    }
    /// Calls `target`, to go on at `ret`.
    fn call(&mut self, target: u32, ret: u32) {
        self.a.store_imm(LR, ret);
        if target == ret {
            return;
        }
        if let Some(&function) = self.functions.get(&target) {
            self.a.bytes(&[0x48, 0x89, 0xDF]);
            self.a.call(function);
        } else {
            self.a.mov_imm(SI, target);
            self.help(Need::CallIndirect);
        }
    }
    /// Goes to where CTR says for good.
    fn indirect_jump(&mut self, addr: u32) {
        if let Some(table) = self.analysis.jump_tables.get(&addr) {
            let targets: Vec<u32> = table.targets.iter().copied().collect::<BTreeSet<u32>>().into_iter().collect();
            self.a.load(DX, CTR);
            self.choose(&targets, addr);
        }
        self.a.load(SI, CTR);
        self.help(Need::CallIndirect);
        self.leave();
    }
    /// Goes to the one of `targets` (in order) that edx holds; past this code if none.
    fn choose(&mut self, targets: &[u32], addr: u32) {
        if targets.len() > 4 {
            let (low, high) = targets.split_at(targets.len() / 2);
            let (above, none) = (self.a.label(), self.a.label());
            self.a.imm(CMP, DX, high[0]);
            self.a.jump_if(NOT_BELOW, above);
            self.choose(low, addr);
            self.a.jump(none);
            self.a.place(above);
            self.choose(high, addr);
            self.a.place(none);
            return;
        }
        for &target in targets {
            let not = self.a.label();
            self.a.imm(CMP, DX, target);
            self.a.jump_if(NOT_EQUAL, not);
            self.goto(target, addr);
            self.a.place(not);
        }
    }

    /// `bc`, `bclr`, `bcctr`. True if the code never goes on after it.
    fn conditional(&mut self, ins: &Ins) -> bool {
        let (bo, bi) = (ins.bo(), ins.bi());
        let (addr, ret) = (ins.addr, ins.addr.wrapping_add(4));
        let not = self.a.label();
        if bo & 4 == 0 {
            self.a.on_field(&[0x83], 5, CTR); // sub dword [ctr], 1
            self.a.bytes(&[1]);
            self.a.jump_if(if bo & 2 != 0 { NOT_EQUAL } else { EQUAL }, not);
        }
        if bo & 16 == 0 {
            match self.compare.filter(|c| c.crfd() == (bi >> 2) as usize && bi & 3 != 3 && bo & 4 != 0) {
                // Compared again: the processor need not wait for the field it has just written.
                Some(compare) => {
                    let signed = self.compare_registers(&compare);
                    let is = match bi & 3 {
                        0 => if signed { LESS } else { BELOW },
                        1 => if signed { GREATER } else { ABOVE },
                        _ => EQUAL,
                    };
                    // (The lowest bit turns a condition round.)
                    self.a.jump_if(if bo & 8 != 0 { is ^ 1 } else { is }, not);
                }
                None => {
                    self.a.test_field8(CR + (bi >> 2) as usize, 8 >> (bi & 3));
                    self.a.jump_if(if bo & 8 != 0 { EQUAL } else { NOT_EQUAL }, not);
                }
            }
        }
        let leaves = match (ins.op, ins.lk()) {
            (Op::Bc, false) => {
                self.goto(ins.branch_target().unwrap(), addr);
                true
            }
            (Op::Bc, true) => {
                self.call(ins.branch_target().unwrap(), ret);
                false
            }
            (Op::Bclr, false) => {
                self.leave();
                true
            }
            (op, true) => {
                self.a.load(SI, if op == Op::Bclr { LR } else { CTR });
                self.a.store_imm(LR, ret);
                self.help(Need::CallIndirect);
                false
            }
            _ => {
                self.indirect_jump(addr);
                true
            }
        };
        self.a.place(not);
        leaves && bo & 20 == 20
    }

    // ---- parts of instructions ------------------------------------------------------------

    /// The comparison itself; true if of signed numbers. (Its only write is to eax.)
    fn compare_registers(&mut self, ins: &Ins) -> bool {
        self.a.load(AX, r(ins.a()));
        match ins.op {
            Op::Cmp | Op::Cmpl => self.a.on_field(&[CMP], AX, r(ins.b())),
            Op::Cmpi => self.a.imm(CMP, AX, ins.simm() as u32),
            _ => self.a.imm(CMP, AX, ins.uimm()),
        }
        matches!(ins.op, Op::Cmp | Op::Cmpi)
    }
    /// The CR field `field` from the comparison just made.
    fn compared(&mut self, field: usize, less: u8, greater: u8) {
        // (Moves change no flags.)
        self.a.mov_imm(CX, 2);
        self.a.mov_imm(DX, 8);
        self.a.mov_imm(SI, 4);
        self.a.cmov(less, CX, DX);
        self.a.cmov(greater, CX, SI);
        self.a.on_field(&[0x0A], CX, SO); // or cl, [so]
        self.a.store8(CR + field, CX);
    }
    /// Keeps eax as register `to`, and CR0 from it if the instruction asks.
    fn result(&mut self, to: usize, record: bool) {
        self.a.store(r(to), AX);
        if record {
            self.a.test(AX);
            self.compared(0, LESS, GREATER);
        }
    }
    /// The address in ecx: register `a` (0 for none) and a number.
    fn near(&mut self, a: usize, by: u32) {
        if a == 0 {
            self.a.mov_imm(CX, by);
        } else {
            self.a.load(CX, r(a));
            if by != 0 {
                self.a.imm(ADD, CX, by);
            }
        }
    }
    /// The address in ecx: registers `a` (0 for none) and `b`.
    fn far(&mut self, a: usize, b: usize) {
        self.a.load(CX, r(b));
        if a != 0 {
            self.a.on_field(&[ADD], CX, r(a));
        }
    }
    /// From the address in ecx, what `on_guest` needs. An address of the hardware goes to `aside`,
    /// where the interpreter does the whole instruction over.
    fn guest(&mut self, aside: Label) {
        self.a.mov(DX, CX);
        self.a.imm(AND, DX, 0x3800_0000);
        self.a.imm(CMP, DX, 0x0800_0000);
        self.a.jump_if(EQUAL, aside);
        self.a.load64(AX, MEM);
        self.a.imm(AND, CX, 0x3FFF_FFFF);
    }
    /// A load or store at the address in ecx, of register `reg`; with `update`, that register
    /// takes the address after it.
    fn access(&mut self, ins: &Ins, how: Access, reg: usize, update: Option<usize>) {
        use Access::*;
        if update.is_some() {
            self.a.mov(SI, CX);
        }
        let (from, back) = self.aside(Slow::Ask { code: ins.code, addr: ins.addr });
        self.guest(from);
        const MOVBE: [u8; 3] = [0x0F, 0x38, 0xF0];
        const MOVBE_TO: [u8; 3] = [0x0F, 0x38, 0xF1];
        match how {
            Load8 => {
                self.a.on_guest(&[0x0F, 0xB6], AX);
                self.a.store(r(reg), AX);
            }
            Load16 | Load16Signed => {
                self.a.on_guest(&[0x66, 0x0F, 0x38, 0xF0], AX);
                self.a.on_reg(&[0x0F, if matches!(how, Load16) { 0xB7 } else { 0xBF }], AX, AX);
                self.a.store(r(reg), AX);
            }
            Load32 => {
                self.a.on_guest(&MOVBE, AX);
                self.a.store(r(reg), AX);
            }
            LoadSingle => {
                self.a.on_guest(&MOVBE, AX);
                self.a.on_reg(&[0x66, 0x0F, 0x6E], 0, AX); // movd xmm0, eax
                self.a.on_reg(&[0xF3, 0x0F, 0x5A], 0, 0); // cvtss2sd
                self.both(reg);
            }
            LoadDouble => {
                self.a.on_guest(&[0x48, 0x0F, 0x38, 0xF0], AX);
                self.a.store64(f(reg), AX);
            }
            Store8 => {
                self.a.load(DX, r(reg));
                self.a.on_guest(&[0x88], DX);
            }
            Store16 => {
                self.a.load(DX, r(reg));
                self.a.on_guest(&[0x66, 0x0F, 0x38, 0xF1], DX);
            }
            Store32 | StoreWord => {
                self.a.load(DX, if matches!(how, Store32) { r(reg) } else { f(reg) });
                self.a.on_guest(&MOVBE_TO, DX);
            }
            StoreSingle => {
                self.a.on_field(&[0xF2, 0x0F, 0x5A], 0, f(reg)); // cvtsd2ss xmm0, …
                self.a.on_reg(&[0x66, 0x0F, 0x7E], 0, DX); // movd edx, xmm0
                self.a.on_guest(&MOVBE_TO, DX);
            }
            StoreDouble => {
                self.a.load64(DX, f(reg));
                self.a.on_guest(&[0x48, 0x0F, 0x38, 0xF1], DX);
            }
        }
        if let Some(a) = update {
            self.a.store(r(a), SI);
        }
        self.a.place(back);
    }
    /// `psq_l` and `psq_st` at the address in ecx. Of plain numbers, the usual kind; the others are
    /// the interpreter's.
    fn quantized(&mut self, ins: &Ins, load: bool, reg: usize, update: Option<usize>) {
        if update.is_some() {
            self.a.mov(SI, CX);
        }
        self.a.on_field(&[0xF7], 0, GQR + 4 * ins.psq_gqr()); // test dword […], …
        self.a.imm32(if load { 0x7_0000 } else { 7 });
        let (from, back) = self.aside(Slow::Ask { code: ins.code, addr: ins.addr });
        self.a.jump_if(NOT_EQUAL, from);
        self.guest(from);
        match (load, ins.psq_w()) {
            (true, true) => {
                self.a.on_guest(&[0x0F, 0x38, 0xF0], AX);
                self.a.on_reg(&[0x66, 0x0F, 0x6E], 0, AX);
                self.a.on_reg(&[0xF3, 0x0F, 0x5A], 0, 0);
                self.a.storef(f(reg), 0);
                self.a.bytes(&[0x48, 0xB8]); // mov rax, …
                self.a.bytes(&1.0f64.to_bits().to_le_bytes());
                self.a.store64(f1(reg), AX);
            }
            (true, false) => {
                self.a.on_guest(&[0x48, 0x0F, 0x38, 0xF0], AX);
                self.a.bytes(&[0x48, 0xC1, 0xC0, 32]); // rol rax, 32
                self.a.on_reg(&[0x66, 0x48, 0x0F, 0x6E], 0, AX); // movq xmm0, rax
                self.a.on_reg(&[0x0F, 0x5A], 0, 0); // cvtps2pd
                self.a.store_pair(f(reg), 0);
            }
            (false, true) => {
                self.a.on_field(&[0xF2, 0x0F, 0x5A], 0, f(reg));
                self.a.on_reg(&[0x66, 0x0F, 0x7E], 0, DX);
                self.a.on_guest(&[0x0F, 0x38, 0xF1], DX);
            }
            (false, false) => {
                self.a.load_pair(0, f(reg));
                self.a.on_reg(&[0x66, 0x0F, 0x5A], 0, 0); // cvtpd2ps
                self.a.on_reg(&[0x66, 0x48, 0x0F, 0x7E], 0, DX); // movq rdx, xmm0
                self.a.bytes(&[0x48, 0xC1, 0xC2, 32]); // rol rdx, 32
                self.a.on_guest(&[0x48, 0x0F, 0x38, 0xF1], DX);
            }
        }
        if let Some(a) = update {
            self.a.store(r(a), SI);
        }
        self.a.place(back);
    }
    /// The double in xmm0 as both numbers of register `d`.
    fn both(&mut self, d: usize) {
        self.a.on_reg(&[0x66, 0x0F, 0x14], 0, 0); // unpcklpd
        self.a.store_pair(f(d), 0);
    }
    /// Rounds the double in xmm0 to single precision, for register `d`.
    fn single(&mut self, d: usize) {
        self.a.on_reg(&[0xF2, 0x0F, 0x5A], 0, 0); // cvtsd2ss
        self.a.on_reg(&[0xF3, 0x0F, 0x5A], 0, 0); // cvtss2sd
        self.both(d);
    }
    /// Rounds both doubles in xmm0 to single precision, for register `d`.
    fn singles(&mut self, d: usize) {
        self.a.on_reg(&[0x66, 0x0F, 0x5A], 0, 0); // cvtpd2ps
        self.a.on_reg(&[0x0F, 0x5A], 0, 0); // cvtps2pd
        self.a.store_pair(f(d), 0);
    }
    /// Turns the sign of both doubles in xmm0 round.
    fn negate(&mut self) {
        let sign = self.sign;
        self.a.on_label(&[0x66, 0x0F, 0x57], 0, sign); // xorpd
    }
    /// The CR bit `i` as the lowest of `reg` (those above it anything).
    fn cr_bit(&mut self, reg: u8, i: usize) {
        self.a.load8(reg, CR + (i >> 2));
        self.a.shr(reg, 3 - (i & 3) as u8);
    }
    fn compared_floats(&mut self, field: usize, a: usize, b: usize) {
        self.a.loadf(0, a);
        self.a.mov_imm(CX, 2);
        self.a.mov_imm(DX, 8);
        self.a.mov_imm(SI, 4);
        self.a.mov_imm(AX, 1);
        self.a.on_field(&[0x66, 0x0F, 0x2E], 0, b); // ucomisd
        self.a.cmov(ABOVE, CX, SI);
        self.a.cmov(BELOW, CX, DX);
        self.a.cmov(UNORDERED, CX, AX);
        self.a.store8(CR + field, CX);
    }

    /// One instruction. True if the code never goes on after it.
    fn instruction(&mut self, ins: &Ins) -> bool {
        use Op::*;
        let (d, a, b, c) = (ins.d(), ins.a(), ins.b(), ins.c());
        let s = d;
        let (simm, uimm) = (ins.simm() as u32, ins.uimm());
        let rc = ins.rc();
        // An operation of two registers, or of one and a number, on eax.
        macro_rules! two {
            ($op:expr, $x:expr, $y:expr) => {{
                self.a.load(AX, r($x));
                self.a.on_field(&[$op], AX, r($y));
            }};
        }
        match ins.op {
            Illegal | Rfi => {
                self.ask(ins);
                self.leave();
                return true;
            }
            // Those that note an overflow are rare.
            Add | Addc | Adde | Addme | Addze | Subf | Subfc | Subfe | Subfme | Subfze | Neg | Mullw | Divw | Divwu if ins.oe() => self.ask(ins),

            // ---- integers -----------------------------------------------------------------
            Add => {
                two!(ADD, a, b);
                self.result(d, rc);
            }
            Addc | Addic | AddicRc => {
                self.a.load(AX, r(a));
                match ins.op {
                    Addc => self.a.on_field(&[ADD], AX, r(b)),
                    _ => self.a.imm(ADD, AX, simm),
                }
                self.a.set(BELOW, CA);
                self.result(d, if ins.op == Addic { false } else { ins.op == AddicRc || rc });
            }
            Adde | Addme | Addze | Subfe | Subfme | Subfze => {
                self.a.load(AX, r(a));
                if matches!(ins.op, Subfe | Subfme | Subfze) {
                    self.a.not(AX);
                }
                self.a.load8(CX, CA);
                self.a.bytes(&[0x80, 0xC1, 0xFF]); // add cl, 255: the carry from CA
                match ins.op {
                    Adde | Subfe => self.a.on_field(&[ADC], AX, r(b)),
                    Addme | Subfme => self.a.imm(ADC, AX, u32::MAX),
                    _ => self.a.imm(ADC, AX, 0),
                }
                self.a.set(BELOW, CA);
                self.result(d, rc);
            }
            Subf => {
                two!(SUB, b, a);
                self.result(d, rc);
            }
            Subfc | Subfic => {
                match ins.op {
                    Subfc => self.a.load(AX, r(b)),
                    _ => self.a.mov_imm(AX, simm),
                }
                self.a.on_field(&[SUB], AX, r(a));
                self.a.set(NOT_BELOW, CA);
                self.result(d, ins.op == Subfc && rc);
            }
            Neg => {
                self.a.load(AX, r(a));
                self.a.neg(AX);
                self.result(d, rc);
            }
            Addi | Addis => {
                let v = if ins.op == Addi { simm } else { uimm << 16 };
                if a == 0 {
                    self.a.store_imm(r(d), v);
                } else {
                    self.a.load(AX, r(a));
                    self.a.imm(ADD, AX, v);
                    self.a.store(r(d), AX);
                }
            }
            Mulli => {
                self.a.on_field(&[0x69], AX, r(a)); // imul eax, …, …
                self.a.imm32(simm);
                self.a.store(r(d), AX);
            }
            Mullw => {
                self.a.load(AX, r(a));
                self.a.on_field(&[0x0F, 0xAF], AX, r(b));
                self.result(d, rc);
            }
            Mulhw | Mulhwu => {
                self.a.load(AX, r(a));
                self.a.on_field(&[0xF7], if ins.op == Mulhw { 5 } else { 4 }, r(b));
                self.a.mov(AX, DX);
                self.result(d, rc);
            }
            Divw | Divwu => {
                self.a.load(CX, r(b));
                let (from, back) = self.aside(Slow::Ask { code: ins.code, addr: ins.addr });
                self.a.test(CX);
                self.a.jump_if(EQUAL, from);
                if ins.op == Divw {
                    self.a.imm(CMP, CX, u32::MAX);
                    self.a.jump_if(EQUAL, from);
                }
                self.a.load(AX, r(a));
                if ins.op == Divw {
                    self.a.bytes(&[0x99, 0xF7, 0xF9]); // cdq; idiv ecx
                } else {
                    self.a.bytes(&[0x31, 0xD2, 0xF7, 0xF1]); // xor edx, edx; div ecx
                }
                self.result(d, rc);
                self.a.place(back);
            }
            Cmp | Cmpl | Cmpi | Cmpli => {
                let signed = self.compare_registers(ins);
                self.compared(ins.crfd(), if signed { LESS } else { BELOW }, if signed { GREATER } else { ABOVE });
            }
            Or if s == b => {
                if a != s || rc {
                    self.a.load(AX, r(s));
                    self.result(a, rc);
                }
            }
            And | Or | Xor | Nand | Nor | Eqv => {
                two!(if matches!(ins.op, And | Nand) { AND } else if matches!(ins.op, Or | Nor) { OR } else { XOR }, s, b);
                if matches!(ins.op, Nand | Nor | Eqv) {
                    self.a.not(AX);
                }
                self.result(a, rc);
            }
            Andc | Orc => {
                self.a.load(AX, r(b));
                self.a.not(AX);
                self.a.on_field(&[if ins.op == Andc { AND } else { OR }], AX, r(s));
                self.result(a, rc);
            }
            Ori if uimm == 0 && a == s => {}
            AndiRc | AndisRc | Ori | Oris | Xori | Xoris => {
                self.a.load(AX, r(s));
                let v = if matches!(ins.op, AndisRc | Oris | Xoris) { uimm << 16 } else { uimm };
                let op = if matches!(ins.op, AndiRc | AndisRc) { AND } else if matches!(ins.op, Ori | Oris) { OR } else { XOR };
                if op == AND || v != 0 {
                    self.a.imm(op, AX, v);
                }
                self.result(a, op == AND);
            }
            Cntlzw => {
                self.a.on_field(&[0xF3, 0x0F, 0xBD], AX, r(s)); // lzcnt
                self.result(a, rc);
            }
            Extsb | Extsh => {
                self.a.on_field(&[0x0F, if ins.op == Extsb { 0xBE } else { 0xBF }], AX, r(s)); // movsx
                self.result(a, rc);
            }
            Rlwinm | Rlwnm => {
                self.a.load(AX, r(s));
                if ins.op == Rlwinm {
                    self.a.rol(AX, ins.sh());
                } else {
                    self.a.load(CX, r(b));
                    self.a.bytes(&[0xD3, 0xC0]); // rol eax, cl
                }
                if ins.rotate_mask() != u32::MAX {
                    self.a.imm(AND, AX, ins.rotate_mask());
                }
                self.result(a, rc);
            }
            Rlwimi => {
                self.a.load(AX, r(s));
                self.a.rol(AX, ins.sh());
                self.a.imm(AND, AX, ins.rotate_mask());
                self.a.load(CX, r(a));
                self.a.imm(AND, CX, !ins.rotate_mask());
                self.a.on_reg(&[OR], AX, CX);
                self.result(a, rc);
            }
            Slw | Srw => {
                // Of 64 bits, so that a shift by 32 to 63 leaves nothing in the 32 kept.
                self.a.load(AX, r(s));
                self.a.load(CX, r(b));
                self.a.bytes(&[0x48, 0xD3, if ins.op == Slw { 0xE0 } else { 0xE8 }]);
                self.result(a, rc);
            }
            Srawi => {
                let by = ins.sh() as u8;
                self.a.load(AX, r(s));
                if by == 0 {
                    self.a.store_imm8(CA, 0);
                } else {
                    // CA: it is negative, and some of the bits that go are set.
                    self.a.mov(CX, AX);
                    self.a.sar(CX, 31);
                    self.a.on_reg(&[AND], CX, AX);
                    self.a.test_imm(CX, (1 << by) - 1);
                    self.a.set(NOT_EQUAL, CA);
                    self.a.sar(AX, by);
                }
                self.result(a, rc);
            }

            // ---- branches -----------------------------------------------------------------
            B => {
                let target = ins.branch_target().unwrap();
                if !ins.lk() {
                    self.goto(target, ins.addr);
                    return true;
                }
                self.call(target, ins.addr.wrapping_add(4));
                if self.config.noreturn.contains(&target) {
                    self.leave();
                    return true;
                }
            }
            Bc | Bclr | Bcctr => return self.conditional(ins),

            // ---- the condition register, and others ---------------------------------------
            Crxor | Creqv if a == b => {
                let mask = 8u8 >> (d & 3);
                self.a.on_field(&[0x80], if ins.op == Creqv { 1 } else { 4 }, CR + (d >> 2)); // or, and
                self.a.bytes(&[if ins.op == Creqv { mask } else { !mask }]);
            }
            Crand | Crandc | Creqv | Crnand | Crnor | Cror | Crorc | Crxor => {
                self.cr_bit(AX, a);
                self.cr_bit(CX, b);
                if matches!(ins.op, Crandc | Crorc | Creqv) {
                    self.a.not(CX);
                }
                let op = if matches!(ins.op, Crand | Crandc | Crnand) { AND } else if matches!(ins.op, Cror | Crorc | Crnor) { OR } else { XOR };
                self.a.on_reg(&[op], AX, CX);
                if matches!(ins.op, Crnand | Crnor) {
                    self.a.not(AX);
                }
                self.a.imm(AND, AX, 1);
                self.a.shl(AX, 3 - (d & 3) as u8);
                self.a.load8(CX, CR + (d >> 2));
                self.a.imm(AND, CX, !(8 >> (d & 3)));
                self.a.on_reg(&[OR], AX, CX);
                self.a.store8(CR + (d >> 2), AX);
            }
            Mcrf => {
                self.a.load8(AX, CR + ins.crfs());
                self.a.store8(CR + ins.crfd(), AX);
            }
            Mfspr if matches!(ins.spr(), spr::LR | spr::CTR | 912..=919) => {
                self.a.load(AX, spr_field(ins.spr()));
                self.a.store(r(d), AX);
            }
            Mtspr if matches!(ins.spr(), spr::LR | spr::CTR | 912..=919) => {
                self.a.load(AX, r(s));
                self.a.store(spr_field(ins.spr()), AX);
            }
            Mfmsr => {
                self.a.load(AX, MSR);
                self.a.store(r(d), AX);
            }
            Sc | Mtsr | Mtsrin | Tlbie | Tlbsync | Isync | Sync | Eieio | Dcbf | Dcbi | Dcbst | Dcbt | Dcbtst => {}

            // ---- memory -------------------------------------------------------------------
            Lbz | Lhz | Lha | Lwz | Lfs | Lfd | Stb | Sth | Stw | Stfs | Stfd => {
                self.near(a, simm);
                self.access(ins, access(ins.op), d, None);
            }
            Lbzu | Lhzu | Lhau | Lwzu | Lfsu | Lfdu | Stbu | Sthu | Stwu | Stfsu | Stfdu => {
                self.near(a, simm);
                self.access(ins, access(ins.op), d, Some(a));
            }
            Lbzx | Lhzx | Lhax | Lwzx | Lfsx | Lfdx | Stbx | Sthx | Stwx | Stfsx | Stfdx | Stfiwx => {
                self.far(a, b);
                self.access(ins, access(ins.op), d, None);
            }
            Lbzux | Lhzux | Lhaux | Lwzux | Lfsux | Lfdux | Stbux | Sthux | Stwux | Stfsux | Stfdux => {
                self.far(a, b);
                self.access(ins, access(ins.op), d, Some(a));
            }
            PsqL | PsqLu | PsqSt | PsqStu => {
                self.near(a, ins.psq_disp() as u32);
                self.quantized(ins, matches!(ins.op, PsqL | PsqLu), d, matches!(ins.op, PsqLu | PsqStu).then_some(a));
            }
            PsqLx | PsqLux | PsqStx | PsqStux => {
                self.far(a, b);
                self.quantized(ins, matches!(ins.op, PsqLx | PsqLux), d, matches!(ins.op, PsqLux | PsqStux).then_some(a));
            }

            // ---- floating point -----------------------------------------------------------
            Fadd | Fsub | Fmul | Fdiv | Fmadd | Fmsub | Fnmadd | Fnmsub | Fadds | Fsubs | Fmuls | Fdivs | Fmadds | Fmsubs | Fnmadds | Fnmsubs
            | Fsel | Fres | Frsqrte | Fabs | Fnabs | Fneg | Fmr | Frsp | Fctiw | Fctiwz
                if rc =>
            {
                self.ask(ins)
            }
            Fadd | Fadds | Fsub | Fsubs | Fmul | Fmuls | Fdiv | Fdivs => {
                self.a.loadf(0, f(a));
                let (op, with) = match ins.op {
                    Fadd | Fadds => (0x58, b),
                    Fsub | Fsubs => (0x5C, b),
                    Fmul | Fmuls => (0x59, c),
                    _ => (0x5E, b),
                };
                self.a.on_field(&[0xF2, 0x0F, op], 0, f(with));
                match ins.op {
                    Fadd | Fsub | Fmul | Fdiv => self.a.storef(f(d), 0),
                    _ => self.single(d),
                }
            }
            Fmadd | Fmsub | Fnmadd | Fnmsub | Fmadds | Fmsubs | Fnmadds | Fnmsubs => {
                self.a.loadf(0, f(b));
                self.a.loadf(1, f(a));
                self.a.loadf(2, f(c));
                self.a.fused(matches!(ins.op, Fmsub | Fnmsub | Fmsubs | Fnmsubs), false);
                if matches!(ins.op, Fnmadd | Fnmsub | Fnmadds | Fnmsubs) {
                    self.negate();
                }
                match ins.op {
                    Fmadd | Fmsub | Fnmadd | Fnmsub => self.a.storef(f(d), 0),
                    _ => self.single(d),
                }
            }
            Fsel => {
                self.a.load64(CX, f(c));
                self.a.load64(DX, f(b));
                self.a.loadf(0, f(a));
                self.a.on_reg(&[0x66, 0x0F, 0x57], 1, 1); // xorpd
                self.a.on_reg(&[0x66, 0x0F, 0x2E], 0, 1); // ucomisd
                self.a.on_reg(&[0x48, 0x0F, 0x40 | NOT_BELOW], DX, CX);
                self.a.store64(f(d), DX);
            }
            Fmr => {
                self.a.load64(AX, f(b));
                self.a.store64(f(d), AX);
            }
            Fneg | Fabs | Fnabs => {
                self.a.load64(AX, f(b));
                // btc, btr or bts rax, 63
                self.a.bytes(&[0x48, 0x0F, 0xBA, if ins.op == Fneg { 0xF8 } else if ins.op == Fabs { 0xF0 } else { 0xE8 }, 63]);
                self.a.store64(f(d), AX);
            }
            Frsp => {
                self.a.loadf(0, f(b));
                self.single(d);
            }
            Fctiwz => {
                self.a.on_field(&[0xF2, 0x0F, 0x2C], AX, f(b)); // cvttsd2si
                // What it gives for a number too large, or none.
                self.a.imm(CMP, AX, 0x8000_0000);
                let (from, back) = self.aside(Slow::Ask { code: ins.code, addr: ins.addr });
                self.a.jump_if(EQUAL, from);
                self.a.store(f(d), AX);
                self.a.store_imm(f(d) + 4, 0xFFF8_0000);
                self.a.place(back);
            }
            Fcmpo | Fcmpu | PsCmpo0 | PsCmpu0 => self.compared_floats(ins.crfd(), f(a), f(b)),
            PsCmpo1 | PsCmpu1 => self.compared_floats(ins.crfd(), f1(a), f1(b)),

            // ---- pairs --------------------------------------------------------------------
            PsAdd | PsSub | PsMul | PsDiv => {
                self.a.load_pair(0, f(a));
                self.a.load_pair(1, f(if ins.op == PsMul { c } else { b }));
                let op = match ins.op {
                    PsAdd => 0x58,
                    PsSub => 0x5C,
                    PsMul => 0x59,
                    _ => 0x5E,
                };
                self.a.on_reg(&[0x66, 0x0F, op], 0, 1);
                self.singles(d);
            }
            PsMuls0 | PsMuls1 => {
                self.a.on_field(&[0xF2, 0x0F, 0x12], 0, if ins.op == PsMuls0 { f(c) } else { f1(c) }); // movddup
                self.a.load_pair(1, f(a));
                self.a.on_reg(&[0x66, 0x0F, 0x59], 0, 1);
                self.singles(d);
            }
            PsMadd | PsMsub | PsNmadd | PsNmsub | PsMadds0 | PsMadds1 => {
                self.a.load_pair(0, f(b));
                self.a.load_pair(1, f(a));
                match ins.op {
                    PsMadds0 => self.a.on_field(&[0xF2, 0x0F, 0x12], 2, f(c)),
                    PsMadds1 => self.a.on_field(&[0xF2, 0x0F, 0x12], 2, f1(c)),
                    _ => self.a.load_pair(2, f(c)),
                }
                self.a.fused(matches!(ins.op, PsMsub | PsNmsub), true);
                if matches!(ins.op, PsNmadd | PsNmsub) {
                    self.negate();
                }
                self.singles(d);
            }
            PsSum0 | PsSum1 => {
                self.a.load64(AX, if ins.op == PsSum0 { f1(c) } else { f(c) });
                self.a.loadf(0, f(a));
                self.a.on_field(&[0xF2, 0x0F, 0x58], 0, f1(b));
                self.a.on_reg(&[0xF2, 0x0F, 0x5A], 0, 0);
                self.a.on_reg(&[0xF3, 0x0F, 0x5A], 0, 0);
                let (sum, kept) = if ins.op == PsSum0 { (f(d), f1(d)) } else { (f1(d), f(d)) };
                self.a.storef(sum, 0);
                self.a.store64(kept, AX);
            }
            PsMr => {
                self.a.load_pair(0, f(b));
                self.a.store_pair(f(d), 0);
            }
            PsNeg => {
                self.a.load_pair(0, f(b));
                self.negate();
                self.a.store_pair(f(d), 0);
            }
            PsMerge00 | PsMerge01 | PsMerge10 | PsMerge11 => {
                self.a.load64(AX, if matches!(ins.op, PsMerge00 | PsMerge01) { f(a) } else { f1(a) });
                self.a.load64(CX, if matches!(ins.op, PsMerge00 | PsMerge10) { f(b) } else { f1(b) });
                self.a.store64(f(d), AX);
                self.a.store64(f1(d), CX);
            }
            _ => self.ask(ins),
        }
        false
    }
}

fn spr_field(n: u32) -> usize {
    match n {
        spr::LR => LR,
        spr::CTR => CTR,
        n => GQR + 4 * (n as usize - 912),
    }
}

fn access(op: Op) -> Access {
    use Access::*;
    use Op::*;
    match op {
        Lbz | Lbzu | Lbzx | Lbzux => Load8,
        Lhz | Lhzu | Lhzx | Lhzux => Load16,
        Lha | Lhau | Lhax | Lhaux => Load16Signed,
        Lwz | Lwzu | Lwzx | Lwzux => Load32,
        Lfs | Lfsu | Lfsx | Lfsux => LoadSingle,
        Lfd | Lfdu | Lfdx | Lfdux => LoadDouble,
        Stb | Stbu | Stbx | Stbux => Store8,
        Sth | Sthu | Sthx | Sthux => Store16,
        Stw | Stwu | Stwx | Stwux => Store32,
        Stfs | Stfsu | Stfsx | Stfsux => StoreSingle,
        Stfd | Stfdu | Stfdx | Stfdux => StoreDouble,
        Stfiwx => StoreWord,
        _ => unreachable!("{op:?} is no plain load or store"),
    }
}
