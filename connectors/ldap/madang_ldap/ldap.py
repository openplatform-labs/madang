"""An LDAP client that can do what this program needs: connect safely, log in, and read (RFC 4511, RFC 2696).

There is no way to go without TLS or without checking the certificate. The password of the service account would be read by
anybody in between, and what comes back decides who may do what in Madang.
"""

import socket
import ssl
from dataclasses import dataclass, field
from urllib.parse import urlsplit

from . import Failure, ber, filters

BIND, BOUND, UNBIND, SEARCH, ENTRY, DONE, REFERENCE, EXTENDED, ANSWERED = (
    0x60, 0x61, 0x42, 0x63, 0x64, 0x65, 0x73, 0x77, 0x78)
START_TLS = '1.3.6.1.4.1.1466.20037'
PAGES = '1.2.840.113556.1.4.319'
CONTROLS = 0xA0
SECONDS = 60
MOST_BYTES = 64 * 1024 * 1024
WHY = {
    3: '시간이 오래 걸려 서버가 그만두었습니다', 4: '서버가 이 계정에 주는 수를 넘었습니다. 서버에서 이 계정의 sizelimit을 푸십시오', 8: '서버가 더 안전한 연결을 요구합니다',
    10: '서버가 다른 서버로 가라고 합니다. base를 이 서버에 있는 것으로 바꾸십시오', 11: '서버가 정한 한도를 넘었습니다',
    12: '서버가 나누어 읽기를 할 수 없습니다', 32: '그런 이름(DN)이 없습니다', 34: '이름(DN)의 모양이 잘못되었습니다',
    48: '이 계정으로는 로그인할 수 없습니다', 49: '계정이나 비밀번호가 맞지 않습니다', 50: '이 계정에 읽을 권한이 없습니다',
    51: '서버가 바쁩니다', 52: '서버가 지금 일하지 않습니다',
}


@dataclass
class Entry:
    dn: str
    # By the name in lower case. The values are bytes.
    values: dict = field(default_factory=dict)


class Ldap:
    """One connection. Use it with `with`."""

    def __init__(self, url, ca_file=None, seconds=SECONDS):
        self.last_id = 0
        self.waiting = b''
        parts = urlsplit(url)
        safe = trust(ca_file)
        port = parts.port or (636 if parts.scheme == 'ldaps' else 389)
        try:
            self.socket = socket.create_connection((parts.hostname, port), seconds)
        except OSError as error:
            raise Unreachable(f'{url}에 연결할 수 없습니다: {error}') from error
        try:
            if parts.scheme == 'ldap':
                self.start_tls()
            self.socket = safe.wrap_socket(self.socket, server_hostname=parts.hostname)
        except ssl.SSLCertVerificationError as error:
            self.close()
            raise Failure(f'{url}의 인증서를 믿을 수 없습니다: {error.verify_message}. '
                          '회사의 인증서를 ca_file에 적고, 주소는 인증서에 있는 이름으로 적으십시오.') from error
        except OSError as error:
            self.close()
            raise Unreachable(f'{url}와 안전하게 연결할 수 없습니다: {error}') from error
        except Failure:
            self.close()
            raise

    def __enter__(self):
        return self

    def __exit__(self, *_):
        try:
            self.send(ber.pack(UNBIND, b''))
        except Failure:
            pass
        self.close()

    def close(self):
        self.socket.close()

    def start_tls(self):
        self.send(ber.sequence(ber.octets(START_TLS, 0x80), tag=EXTENDED))
        check('TLS를 시작할 수 없습니다', self.receive(ANSWERED)[1])
        # What came after the answer came without protection, so nobody knows from whom.
        if self.waiting:
            raise ber.broken()

    def log_in(self, dn, password):
        # The server would take an empty one for somebody without a name, and say yes.
        if not dn or not password:
            raise Failure('LDAP 계정이나 비밀번호가 비었습니다.')
        self.send(ber.sequence(ber.integer(3), ber.octets(dn), ber.octets(password, 0x80), tag=BIND))
        check('LDAP에 로그인할 수 없습니다', self.receive(BOUND)[1])

    def search(self, base, text, names, whole=True, page=500):
        """All entries that fit, or a failure. `whole` is everything below `base`, or else only the entry itself."""
        packed, cookie, found = filters.pack(text), b'', []
        while True:
            ask = ber.sequence(
                ber.octets(base), ber.integer(2 if whole else 0, ber.ENUMERATED), ber.integer(0, ber.ENUMERATED),
                ber.integer(0), ber.integer(0), ber.boolean(False), packed,
                ber.sequence(*[ber.octets(name) for name in names]), tag=SEARCH)
            pages = ber.sequence(ber.integer(page), ber.octets(cookie))
            self.send(ask, ber.sequence(ber.octets(PAGES), ber.boolean(True), ber.octets(pages)))
            while True:
                tag, body, controls = self.receive(ENTRY, REFERENCE, DONE)
                if tag == DONE:
                    break
                # Another part of the forest. What is there has to be named in the settings.
                if tag == ENTRY:
                    found.append(entry(body))
            check(f"'{base}'을(를) 읽을 수 없습니다", body)
            cookie = next_page(controls)
            if not cookie:
                return found

    def send(self, body, *controls):
        self.last_id += 1
        parts = [ber.integer(self.last_id), body]
        if controls:
            parts.append(ber.sequence(*controls, tag=CONTROLS))
        try:
            self.socket.sendall(ber.sequence(*parts))
        except OSError as error:
            raise lost(error) from error

    def receive(self, *wanted):
        """The next message, as its tag, its content and the controls. All of them answer the last request."""
        parts = ber.items(self.message())
        if len(parts) < 2 or parts[0][0] != ber.INTEGER:
            raise ber.broken()
        number, (tag, body) = ber.number(parts[0][1]), parts[1]
        if number == 0 and tag == ANSWERED:
            raise Failure('LDAP 서버가 연결을 끊었습니다.')
        if number != self.last_id or tag not in wanted:
            raise ber.broken()
        controls = [content for kind, content in parts[2:] if kind == CONTROLS]
        return tag, body, controls[0] if controls else b''

    def message(self):
        while True:
            told = ber.head(self.waiting)
            if told:
                tag, begin, end = told
                if tag != ber.SEQUENCE or end > MOST_BYTES:
                    raise ber.broken()
                if len(self.waiting) >= end:
                    whole, self.waiting = self.waiting[begin:end], self.waiting[end:]
                    return whole
            try:
                more = self.socket.recv(256 * 1024)
            except OSError as error:
                raise lost(error) from error
            if not more:
                raise lost('서버가 끊었습니다')
            self.waiting += more


class Unreachable(Failure):
    """Another server may still answer."""


def trust(ca_file):
    try:
        safe = ssl.create_default_context(cafile=ca_file)
    except (OSError, ssl.SSLError) as error:
        raise Failure(f'인증서 파일을 읽을 수 없습니다: {ca_file}: {error}') from error
    safe.minimum_version = ssl.TLSVersion.TLSv1_2
    return safe


def lost(error):
    return Failure(f'LDAP 서버와 연결이 끊겼습니다: {error}')


def check(what, body):
    parts = ber.items(body)
    if len(parts) < 3:
        raise ber.broken()
    code = ber.number(parts[0][1])
    if code:
        # The text of the server stays out: it may repeat what was sent.
        raise Failure(f'{what}. {WHY.get(code, "서버가 거절했습니다")} (LDAP {code}).')


def entry(body):
    parts = ber.items(body)
    if len(parts) != 2:
        raise ber.broken()
    found = Entry(text(parts[0][1]))
    for _, attribute in ber.items(parts[1][1]):
        pair = ber.items(attribute)
        if len(pair) != 2:
            raise ber.broken()
        name, *options = text(pair[0][1]).lower().split(';')
        # AD gives long lists in pieces, and a piece must not pass for the whole.
        if any(option.startswith('range=') for option in options):
            raise Failure(f"'{found.dn}'의 {name}이(가) 너무 길어 서버가 일부만 주었습니다.")
        values = [value for _, value in ber.items(pair[1][1])]
        found.values.setdefault(name, []).extend(values)
    return found


def next_page(controls):
    for _, control in ber.items(controls):
        parts = ber.items(control)
        if parts and parts[0][1] == PAGES.encode():
            inner = ber.items(ber.items(parts[-1][1])[0][1])
            if len(inner) != 2:
                raise ber.broken()
            return inner[1][1]
    return b''


def text(raw):
    try:
        return raw.decode()
    except UnicodeDecodeError as error:
        raise ber.broken() from error
