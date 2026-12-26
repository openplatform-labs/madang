"""The part of BER (X.690) that LDAP uses: tags of one byte and lengths that are told in front."""

from . import Failure

INTEGER, OCTETS, ENUMERATED, SEQUENCE, SET = 0x02, 0x04, 0x0A, 0x30, 0x31


def pack(tag, body):
    length = len(body)
    if length < 0x80:
        return bytes([tag, length]) + body
    size = length.to_bytes((length.bit_length() + 7) // 8, 'big')
    return bytes([tag, 0x80 | len(size)]) + size + body


def integer(value, tag=INTEGER):
    return pack(tag, value.to_bytes(value.bit_length() // 8 + 1, 'big', signed=True))


def boolean(value, tag=0x01):
    return pack(tag, b'\xff' if value else b'\x00')


def octets(value, tag=OCTETS):
    return pack(tag, value.encode() if isinstance(value, str) else value)


def sequence(*parts, tag=SEQUENCE):
    return pack(tag, b''.join(parts))


def number(body):
    if not body:
        raise broken()
    return int.from_bytes(body, 'big', signed=True)


def head(data, start=0):
    """The tag, and where the content begins and ends. Nothing if the head isn't all there yet."""
    if len(data) < start + 2:
        return None
    tag, length, begin = data[start], data[start + 1], start + 2
    if tag & 0x1F == 0x1F or length == 0x80:
        raise broken()
    if length > 0x80:
        size = length & 0x7F
        if size > 8:
            raise broken()
        if len(data) < begin + size:
            return None
        length = int.from_bytes(data[begin:begin + size], 'big')
        begin += size
    return tag, begin, begin + length


def items(data):
    """All values in `data` as `(tag, content)`."""
    found, place = [], 0
    while place < len(data):
        told = head(data, place)
        if told is None or told[2] > len(data):
            raise broken()
        tag, begin, end = told
        found.append((tag, data[begin:end]))
        place = end
    return found


def broken():
    return Failure('LDAP 서버의 답을 읽을 수 없습니다.')
