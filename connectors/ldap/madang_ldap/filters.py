"""Search filters as people write them (RFC 4515), turned into what goes to the server (RFC 4511, 4.5.1.7)."""

import re

from . import Failure, ber

AND, OR, NOT, EQUAL, PARTS, MORE, LESS, PRESENT, LIKE, RULE = (
    0xA0, 0xA1, 0xA2, 0xA3, 0xA4, 0xA5, 0xA6, 0x87, 0xA8, 0xA9)
NAME = re.compile(r'[A-Za-z0-9.;-]+')
EXTENDED = re.compile(r'([A-Za-z0-9.;-]*)(:dn)?(?::([A-Za-z0-9.-]+))?')


def escape(value):
    """A value within a filter, so that nothing in it is taken for a sign of the filter."""
    raw = value.encode() if isinstance(value, str) else value
    return ''.join(chr(byte) if chr(byte).isalnum() and byte < 128 else f'\\{byte:02x}' for byte in raw)


def pack(text):
    text = text.strip()
    body, end = read(text, 0)
    if end != len(text):
        raise wrong(text)
    return body


def read(text, place):
    if text[place:place + 1] != '(':
        raise wrong(text)
    sign = text[place + 1:place + 2]
    if sign in ('&', '|', '!'):
        parts, place = [], place + 2
        while text[place:place + 1] == '(':
            part, place = read(text, place)
            parts.append(part)
        if text[place:place + 1] != ')' or not parts or (sign == '!' and len(parts) != 1):
            raise wrong(text)
        return ber.sequence(*parts, tag={'&': AND, '|': OR, '!': NOT}[sign]), place + 1
    end = text.find(')', place)
    if end < 0 or '(' in text[place + 1:end]:
        raise wrong(text)
    return one(text[place + 1:end], text), end + 1


def one(text, whole):
    name, sign, value = text.partition('=')
    if not sign:
        raise wrong(whole)
    if name.endswith(':'):
        return extended(name[:-1], plain(value, whole), whole)
    kind = {'>': MORE, '<': LESS, '~': LIKE}.get(name[-1:])
    if kind:
        name = name[:-1]
    if not NAME.fullmatch(name):
        raise wrong(whole)
    if kind is None and value == '*':
        return ber.octets(name, PRESENT)
    if kind is None and '*' in value:
        first, *middle, last = [plain(part, whole) for part in value.split('*')]
        parts = [ber.octets(first, 0x80)] if first else []
        parts += [ber.octets(part, 0x81) for part in middle if part]
        parts += [ber.octets(last, 0x82)] if last else []
        return ber.sequence(ber.octets(name), ber.sequence(*parts), tag=PARTS)
    return ber.sequence(ber.octets(name), ber.octets(plain(value, whole)), tag=kind or EQUAL)


def extended(name, value, whole):
    """`name:rule:=value`, such as the one with which AD follows groups in groups."""
    found = EXTENDED.fullmatch(name)
    if not found or not (found[1] or found[3]):
        raise wrong(whole)
    parts = [ber.octets(found[3], 0x81)] if found[3] else []
    parts += [ber.octets(found[1], 0x82)] if found[1] else []
    parts.append(ber.octets(value, 0x83))
    parts += [ber.boolean(True, 0x84)] if found[2] else []
    return ber.sequence(*parts, tag=RULE)


def plain(value, whole):
    parts = re.split(r'\\([0-9A-Fa-f]{2})', value)
    if any('\\' in part for part in parts[::2]):
        raise wrong(whole)
    return b''.join(bytes.fromhex(part) if index % 2 else part.encode() for index, part in enumerate(parts))


def wrong(text):
    return Failure(f'검색 조건을 읽을 수 없습니다: {text}')
