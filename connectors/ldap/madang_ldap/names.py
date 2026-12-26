"""Distinguished names (RFC 4514). A server may write the same one in several ways."""

import re

from . import Failure

ESCAPED = re.compile(r'\\([0-9A-Fa-f]{2})|\\(.)', re.S)


def parse(text):
    """Something that is equal for equal names: a tuple with the entry itself first and the root last."""
    return tuple(
        tuple(sorted(pair(part, text) for part in split(name, '+')))
        for name in split(text, ',')) if text.strip() else ()


def split(text, sign):
    parts, start, place = [], 0, 0
    while place < len(text):
        if text[place] == '\\':
            place += 1
        elif text[place] == sign:
            parts.append(text[start:place])
            start = place + 1
        place += 1
    return parts + [text[start:]]


def pair(text, whole):
    kind, sign, value = text.partition('=')
    if not sign or not kind.strip():
        raise Failure(f'이름(DN)을 읽을 수 없습니다: {whole}')
    return kind.strip().lower(), unescape(value).lower()


def unescape(value):
    value = value.lstrip(' ')
    # A space at the end counts only if it is escaped.
    while value.endswith(' ') and not value.endswith('\\ '):
        value = value[:-1]
    raw, place = b'', 0
    for found in ESCAPED.finditer(value):
        raw += value[place:found.start()].encode()
        raw += bytes.fromhex(found[1]) if found[1] else found[2].encode()
        place = found.end()
    text = (raw + value[place:].encode()).decode(errors='replace')
    return re.sub(' +', ' ', text)


def is_below(name, base):
    """Also if it is the base itself. Both come from `parse`."""
    return len(name) >= len(base) and name[len(name) - len(base):] == base
