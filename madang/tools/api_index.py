#!/usr/bin/env python3
"""Index of `fn NAME` declarations in Rattle's library (follows symlinks). Usage: api_index.py LIBRARY_DIR NAME..."""
import os, re, sys

FN = re.compile(r'\bfn\s+(?:r#)?([A-Za-z_][A-Za-z0-9_]*)')

def files(lib):
    for crate in ('core', 'alloc', 'std'):
        for d, _, fs in os.walk(os.path.join(lib, crate, 'src'), followlinks=True):
            for f in fs:
                if f.endswith('.rt'):
                    yield os.path.join(d, f)

def index(lib):
    out = {}
    for p in files(lib):
        for i, line in enumerate(open(p, encoding='utf-8', errors='replace'), 1):
            for m in FN.finditer(line):
                out.setdefault(m.group(1), []).append((os.path.relpath(p, lib), i, line.strip()[:150]))
    return out

if __name__ == '__main__':
    ix = index(sys.argv[1])
    for n in sys.argv[2:]:
        hits = ix.get(n, [])
        print(f'## {n}: {len(hits)}')
        for h in hits[:int(os.environ.get("MAXHITS", 6))]:
            print('   %s:%d  %s' % h)
