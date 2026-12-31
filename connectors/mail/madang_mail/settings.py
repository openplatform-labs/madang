"""Read settings and keep secrets in private files."""

import configparser
import ipaddress
import os
import re
import ssl
import stat
from dataclasses import dataclass
from pathlib import Path
from typing import Optional
from urllib.parse import SplitResult, urlsplit

from . import Failure

LOCAL = r"[a-zA-Z0-9!#$%&'*+/=?^_`{|}~-]+(?:\.[a-zA-Z0-9!#$%&'*+/=?^_`{|}~-]+)*"
LABEL = r"[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?"
DOMAIN = rf"{LABEL}(?:\.{LABEL})*"
ADDRESS = re.compile(rf"({LOCAL})@({DOMAIN})")
FOLDER = re.compile(r"[ -~]{1,128}")


def address(text):
    match = ADDRESS.fullmatch(text)
    if not match or len(text) > 254 or len(match[1]) > 64:
        raise ValueError('address')
    return match[1] + '@' + match[2].lower()


@dataclass(frozen=True)
class Settings:
    madang: SplitResult
    token_file: Path
    madang_ca: Optional[Path]
    imap: SplitResult
    imap_user: str
    imap_password: Path
    imap_ca: Optional[Path]
    smtp: SplitResult
    smtp_user: str
    smtp_password: Optional[Path]
    smtp_ca: Optional[Path]
    mailbox: str
    inquiry: str
    own_addresses: frozenset
    authserv_id: str
    received_above: int
    inbox: str
    processed: str
    review: str
    journal: Path
    max_bytes: int
    max_messages: int
    per_hour: int
    timeout: int


def endpoint(text, schemes, local=False):
    if any(char.isspace() or ord(char) < 32 for char in text):
        raise ValueError('url')
    url = urlsplit(text)
    if (url.scheme not in schemes or not url.hostname or url.username is not None
            or url.path not in ('', '/') or url.query or url.fragment or url.port == 0):
        raise ValueError('url')
    if local:
        # Resolve localhost ourselves so neither DNS nor a proxy can receive the token.
        if url.hostname != 'localhost' and not ipaddress.ip_address(url.hostname).is_loopback:
            raise ValueError('url')
    return url


def read(path):
    path = Path(path)
    file = configparser.ConfigParser(interpolation=None, delimiters=('=',))
    known = {
        'madang': {'url', 'token_file', 'ca_file'},
        'imap': {'url', 'user', 'password_file', 'ca_file', 'inbox', 'processed', 'review'},
        'smtp': {'url', 'user', 'password_file', 'ca_file'},
        'mail': {'mailbox', 'inquiry', 'own_addresses', 'authserv_id', 'received_above', 'journal',
                 'max_bytes', 'max_messages', 'per_hour', 'timeout'},
    }

    def get(section, key, default=None):
        value = file[section].get(key, default)
        if value is None or (default is None and not value) or '\n' in value:
            raise ValueError('setting')
        return value

    def beside(section, key, default=None):
        value = get(section, key, default)
        return path.parent / value if value else None

    def number(key, default, upper, lower=1):
        value = int(get('mail', key, str(default)))
        if not lower <= value <= upper:
            raise ValueError('limit')
        return value

    try:
        file.read_string(path.read_text(encoding='utf-8'))
        if file.defaults() or set(file.sections()) != set(known):
            raise ValueError('section')
        if any(set(file[section]) - keys for section, keys in known.items()):
            raise ValueError('setting')
        mailbox = address(get('mail', 'mailbox'))
        local_part = mailbox.split('@')[0]
        if len(local_part) > 31 or '+' in local_part:
            raise ValueError('mailbox')
        inquiry = address(get('mail', 'inquiry', mailbox))
        own = {mailbox, inquiry}
        own.update(address(item.strip()) for item in get('mail', 'own_addresses', '').split(',') if item.strip())
        authserv = get('mail', 'authserv_id', '').lower()
        if authserv and not re.fullmatch(DOMAIN, authserv):
            raise ValueError('authserv_id')
        folders = [get('imap', key, default) for key, default in
                   [('inbox', 'INBOX'), ('processed', 'Processed'), ('review', 'Review')]]
        if (not all(FOLDER.fullmatch(folder) for folder in folders)
                or len({folder.casefold() for folder in folders}) != len(folders)):
            raise ValueError('folder')
        imap_user = get('imap', 'user')
        smtp_user = get('smtp', 'user', '')
        if not all(user.isascii() and (not user or user.isprintable()) for user in (imap_user, smtp_user)):
            raise ValueError('user')
        smtp_password = beside('smtp', 'password_file', '')
        if bool(smtp_user) != bool(smtp_password):
            raise ValueError('smtp login')
        return Settings(
            endpoint(get('madang', 'url'), ('http', 'https'), local=True),
            beside('madang', 'token_file'), beside('madang', 'ca_file', ''),
            endpoint(get('imap', 'url'), ('imaps',)), imap_user,
            beside('imap', 'password_file'), beside('imap', 'ca_file', ''),
            endpoint(get('smtp', 'url'), ('smtps', 'smtp')), smtp_user,
            smtp_password, beside('smtp', 'ca_file', ''), mailbox, inquiry,
            frozenset(own), authserv, number('received_above', 0, 20, lower=0), *folders, beside('mail', 'journal', 'mail.journal'),
            number('max_bytes', 2 * 1024 * 1024, 25 * 1024 * 1024),
            number('max_messages', 50, 10000), number('per_hour', 10, 10000),
            number('timeout', 30, 120))
    except (OSError, ValueError, configparser.Error):
        raise Failure('설정을 읽을 수 없습니다. 예제의 주소, 폴더와 한도를 확인하십시오.') from None


def private_fd(path, flags):
    fd = os.open(path, flags | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
    stat_ = os.fstat(fd)
    if not stat.S_ISREG(stat_.st_mode) or stat_.st_uid != os.getuid() or stat_.st_mode & 0o077:
        os.close(fd)
        raise Failure('비밀 또는 기록 파일은 이 계정 소유의 0600 일반 파일이어야 합니다.')
    return fd


def secret(path):
    try:
        with os.fdopen(private_fd(path, os.O_RDONLY), encoding='utf-8') as file:
            text = file.read(4097).rstrip('\r\n')
        if not text or len(text) > 4096 or not text.isascii() or not text.isprintable():
            raise ValueError('secret')
        return text
    except (OSError, ValueError):
        raise Failure('비밀 파일을 읽을 수 없습니다.') from None


def trust(ca_file):
    safe = ssl.create_default_context(cafile=str(ca_file) if ca_file else None)
    safe.minimum_version = ssl.TLSVersion.TLSv1_2
    return safe
