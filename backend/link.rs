// Link against the compiler's own fixed WASI template. User data never
// supplies sections or function indices. Reuse the entry's (i32)->i32
// signature for each lowered function, preserving every existing index.
use super::{ExprKind, Program};

// Only link the selected trig entry points. Analyze all reachable bodies,
// including the callbacks of a resource stream.
fn template(program: &Program, promote: bool) -> &'static [u8] {
    let (mut sin, mut cos) = (false, false);
    for function in program.functions.values() {
        function.body.walk(&mut |expr| {
            if let ExprKind::Math(call, _) = &expr.kind {
                sin |= call.function == "sin";
                cos |= call.function == "cos";
            }
        });
    }
    macro_rules! runtime {
        ($name:literal) => {
            include_bytes!(concat!(env!("EXN_WASM_RUNTIME"), "/", $name, ".wasm"))
        };
    }
    match (promote, sin, cos) {
        (false, false, false) => runtime!("checked-none"),
        (false, true, false) => runtime!("checked-sine"),
        (false, false, true) => runtime!("checked-cosine"),
        (false, true, true) => runtime!("checked-sine,cosine"),
        (true, false, false) => runtime!("promoted-none"),
        (true, true, false) => runtime!("promoted-sine"),
        (true, false, true) => runtime!("promoted-cosine"),
        (true, true, true) => runtime!("promoted-sine,cosine"),
    }
}
pub fn uint(bytes: &mut Vec<u8>, mut x: u32) {
    loop {
        let part = (x & 127) as u8;
        x >>= 7;
        if x == 0 {
            bytes.push(part);
            break;
        }
        bytes.push(part | 128)
    }
}
fn sized(bytes: &mut Vec<u8>, chunk: &[u8]) {
    uint(bytes, chunk.len() as u32);
    bytes.extend(chunk)
}
fn read(bytes: &mut &[u8]) -> u32 {
    let mut x = 0;
    for shift in (0..35).step_by(7) {
        let b = bytes[0];
        *bytes = &bytes[1..];
        x |= u32::from(b & 127) << shift;
        if b < 128 {
            return x;
        }
    }
    unreachable!("invalid embedded Wasm")
}
fn take<'a>(bytes: &mut &'a [u8]) -> &'a [u8] {
    let size = read(bytes) as usize;
    let (chunk, rest) = bytes.split_at(size);
    *bytes = rest;
    chunk
}
pub struct Link {
    sections: Vec<(u8, &'static [u8])>,
    pub term: u32,
    pub space: u32,
    pub first: u32,
    entry: u32,
    signature: u32,
}
impl Link {
    pub fn load(program: &Program, promote: bool) -> Self {
        let template = template(program, promote);
        let mut bytes = &template[8..];
        let mut sections = Vec::new();
        while !bytes.is_empty() {
            let id = bytes[0];
            bytes = &bytes[1..];
            sections.push((id, take(&mut bytes)));
        }
        let section = |id| {
            sections
                .iter()
                .find(|s| s.0 == id)
                .expect("missing runtime section")
                .1
        };
        let mut imports = section(2);
        let imported = read(&mut imports);
        for _ in 0..imported {
            assert_eq!(take(&mut imports), b"wasi_snapshot_preview1");
            take(&mut imports);
            assert_eq!(read(&mut imports), 0, "only WASI functions may be imported");
            read(&mut imports);
        }
        let function = |name: &[u8]| {
            let mut table = section(7);
            for _ in 0..read(&mut table) {
                let key = take(&mut table);
                let kind = read(&mut table);
                let idx = read(&mut table);
                if key == name && kind == 0 {
                    return idx;
                }
            }
            panic!("missing embedded runtime function")
        };
        let term = function(b"term");
        let space = function(b"space");
        let entry = function(b"program_entry") - imported;
        let mut types = section(3);
        let count = read(&mut types);
        for _ in 0..entry {
            read(&mut types);
        }
        let signature = read(&mut types);
        Self {
            sections,
            term,
            space,
            first: imported + count,
            entry,
            signature,
        }
    }
    pub fn finish(self, bodies: Vec<Vec<u8>>, start: u32) -> Vec<u8> {
        let mut bytes = b"\0asm\x01\0\0\0".to_vec();
        for (id, mut raw) in self.sections {
            bytes.push(id);
            if !matches!(id, 3 | 10) {
                sized(&mut bytes, raw);
                continue;
            }
            let old = read(&mut raw);
            let mut changed = Vec::new();
            uint(&mut changed, old + bodies.len() as u32);
            if id == 3 {
                changed.extend(raw);
                for _ in &bodies {
                    uint(&mut changed, self.signature)
                }
            } else {
                for index in 0..old {
                    let body = take(&mut raw);
                    if index == self.entry {
                        let mut call = vec![0, 0x41, 0, 0x10];
                        uint(&mut call, start);
                        call.push(0x0b);
                        sized(&mut changed, &call)
                    } else {
                        sized(&mut changed, body)
                    }
                }
                for body in &bodies {
                    sized(&mut changed, body)
                }
            }
            sized(&mut bytes, &changed)
        }
        bytes
    }
}
