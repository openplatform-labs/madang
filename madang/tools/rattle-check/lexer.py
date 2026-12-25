"""Splits Rattle or Rust source into (kind, text) tokens, which join to the same source.

The source may be wrong: what is never closed goes on to the end.
"""
import re

_TOKEN = re.compile(r'''
    (?P<space>\s+)
  | (?P<comment>//[^\n]*)
  | (?P<block>/\*)
  | (?P<raw>b?c?r(?P<hashes>\#*)")
  | (?P<string>[bc]?"(?:\\.|[^"\\])*")
  | (?P<char>b?'(?:\\(?:x[0-9a-fA-F]{2}|u\{[0-9a-fA-F_]+\}|.)|[^'\\])')
  | (?P<lifetime>'[A-Za-z_]\w*)
  | (?P<name>(?:r\#)?[A-Za-z_]\w*)
  | (?P<number>\d\w*(?:\.\d\w*)?)
  | (?P<mark>.)''', re.X | re.S)
_BLOCK_EDGE = re.compile(r'/\*|\*/')


def tokens(source):
    at, out = 0, []
    while at < len(source):
        found = _TOKEN.match(source, at)
        kind, end = found.lastgroup, found.end()
        if found.group('block'):
            kind, end = 'comment', _block_end(source, end)
        elif found.group('raw'):
            close = '"' + found.group('hashes')
            closed_at = source.find(close, end)
            kind, end = 'string', len(source) if closed_at < 0 else closed_at + len(close)
        out.append((kind, source[at:end]))
        at = end
    return out


def _block_end(source, at):
    depth = 1
    while depth:
        edge = _BLOCK_EDGE.search(source, at)
        if not edge:
            return len(source)
        depth += 1 if edge.group() == '/*' else -1
        at = edge.end()
    return at


def group_end(items, at):
    """The index after the bracketed group that opens at `at`."""
    depth = 0
    while at < len(items):
        kind, text = items[at]
        at += 1
        if kind == 'mark' and text in '([{':
            depth += 1
        elif kind == 'mark' and text in ')]}':
            depth -= 1
            if depth == 0:
                return at
    return at


def items(source):
    """The top-level items as (line, text). It is for a file that doesn't parse, so it may cut in the wrong place."""
    all_, out = tokens(source), []
    depth, line, start, text = 0, 1, None, ''
    for index, (kind, word) in enumerate(all_):
        is_blank = kind in ('space', 'comment')
        if start is None and not is_blank:
            start = line
        if start is not None:
            text += word
        line += word.count('\n')
        if kind != 'mark':
            continue
        if word in '([{':
            depth += 1
        elif word in ')]}':
            depth -= 1
        if depth <= 0 and word in ';}':
            following = next((it for k, it in all_[index + 1:] if k not in ('space', 'comment')), '')
            if following not in (';', ')', ',', '.', '?'):
                out.append((start, text))
                depth, start, text = 0, None, ''
    if start is not None:
        out.append((start, text))
    return out
