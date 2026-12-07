"""Extract `// FILE: src/x.rs` fenced blocks from a raw agent reply into <outdir>/src/ (+ fixed Cargo.toml)."""
import os, re, shutil, sys
raw, out = sys.argv[1], sys.argv[2]
t = open(raw, encoding='utf8').read()
n = 0
for m in re.finditer(r'```\w*\n(// FILE: (src/[\w./]+))\n(.*?)```', t, re.S):
    p = os.path.join(out, m.group(2)); os.makedirs(os.path.dirname(p), exist_ok=True)
    open(p, 'w', encoding='utf8', newline='\n').write(m.group(3)); n += 1
shutil.copy(os.path.join(os.path.dirname(__file__), '..', 'judge', 'Cargo.toml'), out)
print(out, n, 'files')
