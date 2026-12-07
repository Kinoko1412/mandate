//! ME003 for built artifacts: scan a wasm module for float opcodes with wasmparser.

use wasmparser::{Parser, Payload};

#[derive(Debug, PartialEq, Eq)]
pub struct FloatHit {
    /// Number of float operators found.
    pub count: usize,
    /// 0-based index of the first function body (code section order) containing a float operator.
    pub first_body: usize,
    /// Debug name of the first float operator.
    pub first_op: String,
}

pub fn scan_wasm_bytes(bytes: &[u8]) -> Result<Option<FloatHit>, String> {
    let mut count = 0usize;
    let mut first: Option<(usize, String)> = None;
    let mut body_idx = 0usize;
    for payload in Parser::new(0).parse_all(bytes) {
        if let Payload::CodeSectionEntry(body) = payload.map_err(|e| e.to_string())? {
            let mut reader = body.get_operators_reader().map_err(|e| e.to_string())?;
            while !reader.eof() {
                let op = reader.read().map_err(|e| e.to_string())?;
                let name = format!("{op:?}");
                let head = name.split(|c: char| !c.is_alphanumeric()).next().unwrap_or("");
                if head.contains("F32") || head.contains("F64") {
                    count += 1;
                    if first.is_none() {
                        first = Some((body_idx, head.to_string()));
                    }
                }
            }
            body_idx += 1;
        }
    }
    Ok(first.map(|(first_body, first_op)| FloatHit { count, first_body, first_op }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: [u8; 8] = [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00];

    fn module(ty: u8, op: u8) -> Vec<u8> {
        let mut m = HEAD.to_vec();
        m.extend([0x01, 0x07, 0x01, 0x60, 0x02, ty, ty, 0x01, ty]); // type: (ty, ty) -> ty
        m.extend([0x03, 0x02, 0x01, 0x00]); // one function of type 0
        m.extend([0x0a, 0x09, 0x01, 0x07, 0x00, 0x20, 0x00, 0x20, 0x01, op, 0x0b]); // local.get 0, local.get 1, <op>
        m
    }

    #[test]
    fn detects_f32_add() {
        let hit = scan_wasm_bytes(&module(0x7d, 0x92)).unwrap().expect("float op");
        assert_eq!(hit.count, 1);
        assert_eq!(hit.first_body, 0);
        assert_eq!(hit.first_op, "F32Add");
    }

    #[test]
    fn integer_module_is_clean() {
        assert_eq!(scan_wasm_bytes(&module(0x7f, 0x6a)).unwrap(), None);
    }

    #[test]
    fn garbage_is_an_error() {
        assert!(scan_wasm_bytes(&[1, 2, 3, 4, 5]).is_err());
    }
}
