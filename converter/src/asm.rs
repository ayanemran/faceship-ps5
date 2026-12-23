//! The few x86-64 instructions the converter writes, as bytes. Registers are numbered as the
//! processor does (0 rax, 1 rcx, 2 rdx, 3 rbx, 6 rsi, 7 rdi); rbx always holds the guest's `Cpu`.

pub const AX: u8 = 0;
pub const CX: u8 = 1;
pub const DX: u8 = 2;
pub const SI: u8 = 6;
pub const DI: u8 = 7;

/// Conditions, as the processor numbers them.
pub const BELOW: u8 = 2;
pub const NOT_BELOW: u8 = 3;
pub const EQUAL: u8 = 4;
pub const NOT_EQUAL: u8 = 5;
pub const ABOVE: u8 = 7;
pub const UNORDERED: u8 = 10;
pub const LESS: u8 = 12;
pub const GREATER: u8 = 15;

/// Two-operand arithmetic, by its opcode with a register first and memory or a register second.
pub const ADD: u8 = 0x03;
pub const OR: u8 = 0x0B;
pub const ADC: u8 = 0x13;
pub const AND: u8 = 0x23;
pub const SUB: u8 = 0x2B;
pub const XOR: u8 = 0x33;
pub const CMP: u8 = 0x3B;

/// A place in the code that is jumped to, perhaps before it is known.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Label(pub usize);

#[derive(Default)]
pub struct Asm {
    pub code: Vec<u8>,
    /// Where each label is.
    places: Vec<Option<usize>>,
    /// Four-byte distances still to be filled in: where, and to which label.
    jumps: Vec<(usize, Label)>,
    /// The field eax was just kept in: still the same, so it need not be loaded again. Anything
    /// written but a load or store of another register forgets it.
    held: Option<usize>,
    /// The same of xmm0, and whether of both its doubles.
    held_float: Option<(usize, bool)>,
}

impl Asm {
    pub fn label(&mut self) -> Label {
        self.places.push(None);
        Label(self.places.len() - 1)
    }
    pub fn place(&mut self, label: Label) {
        self.forget();
        assert!(self.places[label.0].replace(self.code.len()).is_none(), "a label placed twice");
    }
    pub fn place_of(&self, label: Label) -> Option<usize> {
        self.places[label.0]
    }
    /// Fills in every distance.
    pub fn finish(&mut self) {
        for (at, label) in std::mem::take(&mut self.jumps) {
            let to = self.places[label.0].expect("a label jumped to and never placed");
            let distance = i32::try_from(to as i64 - (at as i64 + 4)).expect("code of under 2 GB");
            self.code[at..at + 4].copy_from_slice(&distance.to_le_bytes());
        }
    }

    pub fn forget(&mut self) {
        (self.held, self.held_float) = (None, None);
    }
    /// Writes what `write` does, which leaves alone what is remembered.
    fn keeping(&mut self, write: impl FnOnce(&mut Asm)) {
        let held = (self.held, self.held_float);
        write(self);
        (self.held, self.held_float) = held;
    }
    pub fn bytes(&mut self, bytes: &[u8]) {
        self.forget();
        self.code.extend_from_slice(bytes);
    }
    pub fn imm32(&mut self, v: u32) {
        self.bytes(&v.to_le_bytes());
    }
    fn to(&mut self, label: Label) {
        self.jumps.push((self.code.len(), label));
        self.imm32(0);
    }
    /// The operand `[rbx + at]`, with `reg` as the other.
    fn field(&mut self, reg: u8, at: usize) {
        match i8::try_from(at) {
            Ok(near) => self.bytes(&[0x43 | reg << 3, near as u8]),
            Err(_) => {
                self.bytes(&[0x83 | reg << 3]);
                self.imm32(at as u32);
            }
        }
    }
    /// `op` between `reg` and the field at `at`.
    pub fn on_field(&mut self, op: &[u8], reg: u8, at: usize) {
        self.bytes(op);
        self.field(reg, at);
    }
    /// `op` between `reg` and what is at `label`.
    pub fn on_label(&mut self, op: &[u8], reg: u8, label: Label) {
        self.bytes(op);
        self.bytes(&[0x05 | reg << 3]);
        self.to(label);
    }
    /// `op` between two registers.
    pub fn on_reg(&mut self, op: &[u8], reg: u8, other: u8) {
        self.bytes(op);
        self.bytes(&[0xC0 | reg << 3 | other]);
    }
    /// `op` between `reg` and the guest's memory: rax its start, rcx how far in.
    pub fn on_guest(&mut self, op: &[u8], reg: u8) {
        self.bytes(op);
        self.bytes(&[0x04 | reg << 3, 0x08]);
    }

    // ---- 32-bit integers ------------------------------------------------------------------

    pub fn load(&mut self, reg: u8, at: usize) {
        if self.held == Some(at) {
            if reg != AX {
                self.keeping(|a| a.mov(reg, AX));
            }
            return;
        }
        self.keeping(|a| a.on_field(&[0x8B], reg, at));
        if reg == AX {
            self.held = Some(at);
        }
    }
    pub fn store(&mut self, at: usize, reg: u8) {
        self.keeping(|a| a.on_field(&[0x89], reg, at));
        self.held_float = None;
        if reg == AX {
            self.held = Some(at);
        } else if self.held == Some(at) {
            self.held = None;
        }
    }
    pub fn load64(&mut self, reg: u8, at: usize) {
        self.on_field(&[0x48, 0x8B], reg, at);
    }
    pub fn store64(&mut self, at: usize, reg: u8) {
        self.on_field(&[0x48, 0x89], reg, at);
    }
    /// A byte field, the rest of the register cleared.
    pub fn load8(&mut self, reg: u8, at: usize) {
        self.on_field(&[0x0F, 0xB6], reg, at);
    }
    /// The low byte of rax, rcx or rdx.
    pub fn store8(&mut self, at: usize, reg: u8) {
        self.on_field(&[0x88], reg, at);
    }
    pub fn store_imm(&mut self, at: usize, v: u32) {
        self.on_field(&[0xC7], 0, at);
        self.imm32(v);
    }
    pub fn store_imm8(&mut self, at: usize, v: u8) {
        self.on_field(&[0xC6], 0, at);
        self.bytes(&[v]);
    }
    pub fn mov(&mut self, reg: u8, from: u8) {
        self.on_reg(&[0x8B], reg, from);
    }
    pub fn mov_imm(&mut self, reg: u8, v: u32) {
        self.bytes(&[0xB8 | reg]);
        self.imm32(v);
    }
    /// `op` (one of `ADD`…) of a register and a number.
    pub fn imm(&mut self, op: u8, reg: u8, v: u32) {
        let which = op & 0x38;
        match i8::try_from(v as i32) {
            Ok(small) => self.bytes(&[0x83, 0xC0 | which | reg, small as u8]),
            Err(_) => {
                self.bytes(&[0x81, 0xC0 | which | reg]);
                self.imm32(v);
            }
        }
    }
    pub fn not(&mut self, reg: u8) {
        self.bytes(&[0xF7, 0xD0 | reg]);
    }
    pub fn neg(&mut self, reg: u8) {
        self.bytes(&[0xF7, 0xD8 | reg]);
    }
    /// `test reg, number`.
    pub fn test_imm(&mut self, reg: u8, v: u32) {
        self.bytes(&[0xF7, 0xC0 | reg]);
        self.imm32(v);
    }
    pub fn test(&mut self, reg: u8) {
        self.on_reg(&[0x85], reg, reg);
    }
    /// `test byte [rbx + at], mask`.
    pub fn test_field8(&mut self, at: usize, mask: u8) {
        self.on_field(&[0xF6], 0, at);
        self.bytes(&[mask]);
    }
    pub fn rol(&mut self, reg: u8, by: u32) {
        if by != 0 {
            self.bytes(&[0xC1, 0xC0 | reg, by as u8]);
        }
    }
    pub fn shl(&mut self, reg: u8, by: u8) {
        if by != 0 {
            self.bytes(&[0xC1, 0xE0 | reg, by]);
        }
    }
    pub fn shr(&mut self, reg: u8, by: u8) {
        if by != 0 {
            self.bytes(&[0xC1, 0xE8 | reg, by]);
        }
    }
    pub fn sar(&mut self, reg: u8, by: u8) {
        if by != 0 {
            self.bytes(&[0xC1, 0xF8 | reg, by]);
        }
    }
    pub fn cmov(&mut self, when: u8, reg: u8, from: u8) {
        self.on_reg(&[0x0F, 0x40 | when], reg, from);
    }
    /// A byte field becomes 1 or 0.
    pub fn set(&mut self, when: u8, at: usize) {
        self.on_field(&[0x0F, 0x90 | when], 0, at);
    }

    // ---- floating point: xmm0 to xmm7 -----------------------------------------------------

    /// A double field.
    pub fn loadf(&mut self, reg: u8, at: usize) {
        match self.held_float {
            Some((held, _)) if held == at => {
                if reg != 0 {
                    self.keeping(|a| a.on_reg(&[0x0F, 0x28], reg, 0)); // movaps
                }
            }
            _ => {
                self.keeping(|a| a.on_field(&[0xF2, 0x0F, 0x10], reg, at));
                if reg == 0 {
                    self.held_float = Some((at, false));
                }
            }
        }
    }
    pub fn storef(&mut self, at: usize, reg: u8) {
        self.on_field(&[0xF2, 0x0F, 0x11], reg, at);
        if reg == 0 {
            self.held_float = Some((at, false));
        }
    }
    /// Both of a register's doubles.
    pub fn load_pair(&mut self, reg: u8, at: usize) {
        if self.held_float == Some((at, true)) {
            if reg != 0 {
                self.keeping(|a| a.on_reg(&[0x0F, 0x28], reg, 0));
            }
            return;
        }
        self.keeping(|a| a.on_field(&[0x66, 0x0F, 0x10], reg, at));
        if reg == 0 {
            self.held_float = Some((at, true));
        }
    }
    pub fn store_pair(&mut self, at: usize, reg: u8) {
        self.on_field(&[0x66, 0x0F, 0x11], reg, at);
        if reg == 0 {
            self.held_float = Some((at, true));
        }
    }
    /// `x1 * x2 + x0` in x0, or `- x0` with `minus`: of both doubles with `pair`.
    pub fn fused(&mut self, minus: bool, pair: bool) {
        let op = if minus { 0xBA } else { 0xB8 } | !pair as u8;
        self.bytes(&[0xC4, 0xE2, 0xF1, op, 0xC2]);
    }

    // ---- going elsewhere ------------------------------------------------------------------

    pub fn jump(&mut self, to: Label) {
        self.bytes(&[0xE9]);
        self.to(to);
    }
    pub fn jump_if(&mut self, when: u8, to: Label) {
        self.bytes(&[0x0F, 0x80 | when]);
        self.to(to);
    }
    pub fn call(&mut self, to: Label) {
        self.bytes(&[0xE8]);
        self.to(to);
    }
    /// Calls, or jumps to, the function whose address is kept at `slot`.
    pub fn call_at(&mut self, slot: Label) {
        self.on_label(&[0xFF], 2, slot);
    }
    pub fn jump_at(&mut self, slot: Label) {
        self.on_label(&[0xFF], 4, slot);
    }
}
