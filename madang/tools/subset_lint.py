#!/usr/bin/env python3
"""Flags .rs source that leaves the common subset of rustc and Rattle's Rust dialect.

usage: python3 -I subset_lint.py RATTLE_LIBRARY_DIR SRC_DIR...
It is lexical. A name that the library declares anywhere counts as present, so it finds missing names, not wrong receivers.
"""
import os, re, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from api_index import index, files

BANNED = [
    (r'\bstatic\s+mut\b', 'static mut is missing in Rattle'),
    (r'\bunion\s+[A-Z]', 'union is missing in Rattle'),
    (r'\basm!|\bcore::arch\b|\bstd::arch\b', 'no asm! or core::arch'),
    (r'\binclude_bytes!', 'include_bytes! is missing; use include_str!'),
    (r'\binclude!\s*\(', 'include! is not in the library prelude'),
    (r'\binclude_str!\s*[(\[{]\s*(concat!|env!|\$)', 'include_str! needs a literal path'),
    (r'\bextern\s+crate\b|\bextern\s+"', 'no foreign code'),
    (r'\bunsafe\b', 'no unsafe'),
    (r'\bstd::process::(Command|Stdio|Child)\b|\bCommand::new\b', 'no process spawning'),
    (r'\bstd::env::set_var\b|\benv::(set_var|remove_var)\b', 'nothing sets an environment variable'),
    (r'\b(HashMap|HashSet)\b', 'fixed seed in Rattle; use BTreeMap/BTreeSet'),
    (r'\bcatch_unwind\b|\bresume_unwind\b|\bthread::panicking\b', 'a panic aborts, nothing unwinds'),
    (r'\bthread::spawn\b', 'aborts if refused; use thread::Builder'),
    (r'\.(unwrap|expect|unwrap_err|expect_err)\s*\(', 'may panic'),
    (r'\b(panic|todo|unimplemented|unreachable)!', 'panics'),
    (r'\b(println|print|eprintln|eprint|dbg)!', 'panics if the stream is closed; use `let _ = writeln!(..)`'),
    (r'\bimpl(<[^>]*>)?\s+\w+(<[^>]*>)?\s+for\s+(str|\[|&str|dyn\b)', 'impl for str, a slice or a dyn'),
    (r'\brange(_mut)?::<', 'write the range with owned keys'),
    (r'\btype_name\b|\bTypeId\b', 'differs in Rattle'),
    (r'\basync\b|\.await\b', 'async is out of the subset'),
    (r'#\[(tokio|serde|derive\([^)]*(Serialize|Error)[^)]*\))', 'no procedural macros'),
    (r'\br#(ghost|requires|ensures)\b', 'refused as a raw identifier'),
    (r'\bstd::any\b|\bdowncast', 'no Any downcasts'),
    (r'\bthread_local!', 'needs const_eval and has caveats'),
    (r'\bformat_args!', 'temporaries end early in Rattle'),
]
KEYWORDS = {'await'}

def strip(text):
    """Blanks comments and string contents, keeps line numbers."""
    pat = re.compile(r'//[^\n]*|/\*.*?\*/|b?r(#*)".*?"\1|b?"(?:\\.|[^"\\])*"|b?\'(?:\\.[^\']*|[^\\\'])\'', re.S)
    def blank(m):
        t = m.group(0)
        if t[0] == '/':
            return re.sub(r'[^\n]', ' ', t)
        q = '"' if '"' in t else "'"
        return q + re.sub(r'[^\n]', ' ', t[2:]) + q
    return pat.sub(blank, text)

def main():
    lib, roots = sys.argv[1], sys.argv[2:]
    fns = set(index(lib))
    words = set()
    for p in files(lib):
        words.update(re.findall(r'[A-Za-z_][A-Za-z0-9_]*', open(p, encoding='utf-8', errors='replace').read()))
    sources = []
    for root in roots:
        for d, _, fs in os.walk(root):
            sources += [os.path.join(d, f) for f in fs if f.endswith('.rs')]
    texts = {p: strip(open(p, encoding='utf-8').read()) for p in sorted(sources)}
    own = set()
    for t in texts.values():
        own.update(re.findall(r'\bfn\s+([A-Za-z_]\w*)', t))
        own.update(re.findall(r'\b([a-z_]\w*)\s*:', t))       # fields that hold closures
    found = 0
    for p, t in texts.items():
        cut = t.find('#[cfg(test)]')
        body = t if cut < 0 else t[:cut]
        for i, line in enumerate(body.split('\n'), 1):
            for pat, why in BANNED:
                if re.search(pat, line):
                    found += 1
                    print(f'{p}:{i}: banned: {why}: {line.strip()[:90]}')
            for m in re.finditer(r'\.([a-z_]\w*)\s*(?:::<[^;]*?>)?\(', line):
                n = m.group(1)
                if n not in fns and n not in own and n not in KEYWORDS:
                    found += 1
                    print(f'{p}:{i}: no method `{n}` in the library' + (' (the word occurs, check a macro)' if n in words else ''))
            for m in re.finditer(r'\b(?:std|core|alloc)::((?:\w+::)*)(\w+)', line):
                for w in (m.group(1) + m.group(2)).split('::'):
                    if w and w not in words:
                        found += 1
                        print(f'{p}:{i}: `{w}` in a std path is not in the library')
            for m in re.finditer(r'\b([A-Z]\w*)::([a-z_]\w*)\s*\(', line):
                n = m.group(2)
                if n not in fns and n not in own:
                    found += 1
                    print(f'{p}:{i}: no function `{m.group(1)}::{n}` in the library')
    print(f'{len(texts)} files, {found} findings')
    return 1 if found else 0

if __name__ == '__main__':
    sys.exit(main())
