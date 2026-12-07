"""Independent wasm float scanner (NOT me-lint). Decodes every function body in the code section
and reports float-typed locals and float opcodes (f32/f64 const, arith, compare, convert, load/store, trunc_sat).
Usage: python -X utf8 wasm_float_scan.py file.wasm   -> prints JSON {"float_free": bool, "hits": {...}}; exit 0 float-free, 1 floats, 2 parse error.
"""
import sys, json

def uleb(b, i):
    r = s = 0
    while True:
        x = b[i]; i += 1
        r |= (x & 0x7f) << s; s += 7
        if not x & 0x80: return r, i

def sleb(b, i):
    r = s = 0
    while True:
        x = b[i]; i += 1
        r |= (x & 0x7f) << s; s += 7
        if not x & 0x80:
            if x & 0x40: r -= 1 << s
            return r, i

FLOAT_OPS = set([0x2A, 0x2B, 0x38, 0x39, 0x43, 0x44]) | set(range(0x5B, 0x67)) | set(range(0x8B, 0xA7)) | set(range(0xA8, 0xBC)) & set() 
# conversions 0xA8..0xBF: f-related except 0xA7 (i32.wrap), 0xAC/0xAD (i64.extend_i32), 0xAE.. are trunc from float
FLOAT_OPS |= set(range(0xA8, 0xC0)) - {0xAC, 0xAD}
FLOAT_OPS |= {0xB2 , 0xB3}  # already in range; kept for clarity
def scan(path):
    b = open(path, 'rb').read()
    assert b[:4] == b'\0asm', 'not wasm'
    i = 8; hits = {}
    def hit(k): hits[k] = hits.get(k, 0) + 1
    while i < len(b):
        sid = b[i]; i += 1
        size, i = uleb(b, i); end = i + size
        if sid == 3: pass
        if sid == 1:  # type section: float params/results
            n, j = uleb(b, i)
            for _ in range(n):
                assert b[j] == 0x60; j += 1
                for _ in range(2):
                    m, j = uleb(b, j)
                    for _ in range(m):
                        if b[j] in (0x7D, 0x7C): hit('type_f32_f64')
                        j += 1
        if sid == 10:
            n, j = uleb(b, i)
            for _ in range(n):
                bs, j = uleb(b, j); bend = j + bs
                nl, j = uleb(b, j)
                for _ in range(nl):
                    c, j = uleb(b, j)
                    if b[j] in (0x7D, 0x7C): hit('local_f32_f64')
                    j += 1
                while j < bend:
                    op = b[j]; j += 1
                    if op in (0x02, 0x03, 0x04): _, j = sleb(b, j)
                    elif op in (0x0C, 0x0D, 0x10, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0xD2): _, j = uleb(b, j)
                    elif op == 0x0E:
                        k, j = uleb(b, j)
                        for _ in range(k + 1): _, j = uleb(b, j)
                    elif op == 0x11: _, j = uleb(b, j); _, j = uleb(b, j)
                    elif op == 0x1C:
                        k, j = uleb(b, j); j += k
                    elif 0x28 <= op <= 0x3E:
                        _, j = uleb(b, j); _, j = uleb(b, j)
                    elif op in (0x3F, 0x40, 0xD0): j += 1
                    elif op == 0x41: _, j = sleb(b, j)
                    elif op == 0x42: _, j = sleb(b, j)
                    elif op == 0x43: j += 4
                    elif op == 0x44: j += 8
                    elif op == 0xFC:
                        sub, j = uleb(b, j)
                        if sub <= 7: hit('trunc_sat')
                        elif sub == 8: _, j = uleb(b, j); j += 1
                        elif sub == 9: _, j = uleb(b, j)
                        elif sub == 10: j += 2
                        elif sub == 11: j += 1
                        elif sub in (12, 14): _, j = uleb(b, j); _, j = uleb(b, j)
                        elif sub == 13: _, j = uleb(b, j)
                        elif sub in (15, 16, 17): _, j = uleb(b, j)
                        continue
                    elif op in (0xFD, 0xFE): raise ValueError('simd/atomics not supported')
                    if op in FLOAT_OPS: hit('op_0x%02X' % op)
                j = bend
        i = end
    return hits

if __name__ == '__main__':
    try:
        h = scan(sys.argv[1])
    except Exception as e:
        print(json.dumps({'error': repr(e)})); sys.exit(2)
    print(json.dumps({'float_free': not h, 'hits': h})); sys.exit(0 if not h else 1)
