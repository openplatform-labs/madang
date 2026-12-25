#!/usr/bin/env python3
"""Checks that a plain .rs twin has the same bodies as a proved .rt file.

usage: python3 -I twin_check.py PROVED.rt PLAIN.rs
It drops comments, attributes, ghost items, `prove!`, tests, and the clauses of each header, then compares tokens.
"""
import re, sys

CLAUSE = r'(?:requires|ensures|panics_only_if|total_if|decreases)(?:\s+[A-Za-z_]\w*)?\s*(?=\{)'

def block_end(text, start):
    depth = 0
    for i in range(start, len(text)):
        depth += {'{': 1, '}': -1}.get(text[i], 0)
        if depth == 0:
            return i + 1
    raise SystemExit('unbalanced braces')

def drop_blocks(text, pattern):
    while (m := re.search(pattern, text)):
        text = text[:m.start()] + ' ' + text[block_end(text, text.index('{', m.end() - 1 if text[m.end() - 1] == '{' else m.end())):]
    return text

def tokens(path):
    text = re.sub(r'//[^\n]*', '', open(path, encoding='utf-8').read())
    text = drop_blocks(text, r'#\[cfg\(test\)\]\s*mod\s+\w+\s*(?=\{)')
    text = re.sub(r'#!?\[[^\]]*\]', '', text)
    text = drop_blocks(text, r'\bprove!\s*(?=\{)')
    text = drop_blocks(text, r'\bghost\s*(?=\{)')
    text = drop_blocks(text, r'\b' + CLAUSE)
    text = re.sub(r';\s*;', ';', text)
    return re.findall(r'\w+|[^\w\s]', text)

a, b = tokens(sys.argv[1]), tokens(sys.argv[2])
if a == b:
    print(f'same: {len(a)} tokens')
    sys.exit(0)
at = next((i for i, (x, y) in enumerate(zip(a, b)) if x != y), min(len(a), len(b)))
print('differ at token', at, '\n .rt:', ' '.join(a[max(0, at - 8):at + 8]), '\n .rs:', ' '.join(b[max(0, at - 8):at + 8]))
sys.exit(1)
