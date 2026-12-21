// Wasm instruction encoding, locals and calls to the runtime ABI.
use super::{Body, Op, uint};

impl Body<'_> {
    pub(super) fn ins(&mut self, op: u8, v: u32) {
        self.code.push(op);
        uint(&mut self.code, v)
    }
    pub(super) fn imm(&mut self, mut n: i32) {
        self.code.push(0x41);
        loop {
            let part = (n & 127) as u8;
            n >>= 7;
            if (n == 0 && part & 64 == 0) || (n == -1 && part & 64 != 0) {
                self.code.push(part);
                break;
            }
            self.code.push(part | 128)
        }
    }
    pub(super) fn op(&mut self, op: Op) {
        self.imm(op as i32);
        self.ins(0x10, self.link.term)
    }
    pub(super) fn apply(&mut self, b: i32, op: Op) {
        self.imm(b);
        self.op(op)
    }
    pub(super) fn constant(&mut self, a: i32, b: i32, op: Op) {
        self.imm(a);
        self.apply(b, op)
    }
    pub(super) fn store(&mut self) -> u32 {
        self.locals += 1;
        self.ins(0x21, self.locals);
        self.locals
    }
    pub(super) fn bind(&mut self, id: u32) {
        let local = self.store();
        self.vars.insert(id, local);
    }
    pub(super) fn literal(&mut self, s: &[u8], op: Op) -> Result<(), String> {
        if s.len() > 65536 || std::str::from_utf8(s).is_err() {
            return Err("Browser literals must be UTF-8 and at most 64 KiB".into());
        }
        for (i, chunk) in s.chunks(4).enumerate() {
            let mut word = [0; 4];
            word[..chunk.len()].copy_from_slice(chunk);
            self.ins(0x10, self.link.space);
            self.imm(i32::from_le_bytes(word));
            self.code.extend([0x36, 0]);
            uint(&mut self.code, 4 * i as u32)
        }
        self.constant(s.len() as i32, 0, op);
        Ok(())
    }
}
