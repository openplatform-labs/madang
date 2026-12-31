"""Read private files and validate values used by both sides of this connector."""

import configparser
import ctypes
import errno
import fcntl
import os
import re
import stat
import sys
from contextlib import contextmanager
from datetime import datetime, timedelta
from urllib.parse import urlsplit

from . import Failure

LOCAL = {'127.0.0.1', 'localhost', '::1'}
IDENTITY_KEYS = ('no', 'mark', 'attempt')
AUTHORITY = re.compile(r'(?:\[[0-9a-f:.]+\]|[a-z0-9](?:[a-z0-9.-]*[a-z0-9])?\.?)(?::[0-9]+)?')


def endpoint(value, *, madang=False):
    if not value.isascii() or any(not 33 <= ord(char) < 127 for char in value):
        raise ValueError('url')
    url = urlsplit(value)
    if (url.scheme not in ('http', 'https') or not url.hostname
            or not AUTHORITY.fullmatch(url.netloc.lower()) or url.port == 0
            or any(char in value for char in '\\?#')):
        raise ValueError('url')
    if url.scheme == 'http' and url.hostname not in LOCAL:
        raise ValueError('url')
    if madang and (url.hostname not in {'127.0.0.1', 'localhost'} or url.path not in ('', '/')):
        raise ValueError('url')
    return url


def read_config(path, known):
    config = configparser.ConfigParser(interpolation=None, delimiters=('=',))
    config.read_string(path.read_text(encoding='utf-8'))
    if config.defaults() or set(config.sections()) != set(known):
        raise ValueError('section')
    for section, keys in known.items():
        if set(config[section]) - keys or any('\n' in value for value in config[section].values()):
            raise ValueError('setting')
    return config


def file_path(config_path, section, key):
    value = section[key]
    if not value:
        raise ValueError('file')
    return config_path.parent / value


def optional_file(config_path, section, key):
    return file_path(config_path, section, key) if section.get(key) else None


def limit(section, key, default, low, high):
    value = section.getint(key, default)
    if not low <= value <= high:
        raise ValueError('limit')
    return value


def has_extended_acl(fd):
    # POSIX access ACLs use the group mode bits as their mask. Darwin ACLs
    # can grant access even on a file with mode 0600.
    if sys.platform != 'darwin':
        return False
    darwin = ctypes.CDLL(None, use_errno=True)
    get_acl = darwin.acl_get_fd_np
    get_acl.argtypes = [ctypes.c_int, ctypes.c_int]
    get_acl.restype = ctypes.c_void_p
    free_acl = darwin.acl_free
    free_acl.argtypes = [ctypes.c_void_p]
    free_acl.restype = ctypes.c_int
    acl_type_extended = 0x100
    acl = get_acl(fd, acl_type_extended)
    if acl:
        free_acl(acl)
        return True
    error = ctypes.get_errno()
    if error not in (errno.ENOENT, errno.ENOTSUP):
        raise OSError(error, 'acl')
    return False


def private_fd(path, flags):
    fd = os.open(path, flags | os.O_NOFOLLOW | os.O_NONBLOCK, 0o600)
    try:
        info = os.fstat(fd)
        if (not stat.S_ISREG(info.st_mode) or info.st_uid != os.getuid()
                or info.st_mode & 0o077 or has_extended_acl(fd)):
            raise Failure('비밀, 기록, 잠금 파일은 이 계정만 쓸 수 있는 일반 파일이어야 합니다.')
    except BaseException:
        os.close(fd)
        raise
    return fd


def secret(path):
    try:
        with os.fdopen(private_fd(path, os.O_RDONLY), 'rb') as file:
            value = file.read(4099)
        if len(value) > 4098:
            raise ValueError('secret')
        value = value.rstrip(b'\r\n')
        if not value or len(value) > 4096 or not all(33 <= byte <= 126 for byte in value):
            raise ValueError('secret')
        return value.decode('ascii')
    except (OSError, ValueError):
        raise Failure('비밀 파일을 읽을 수 없습니다.') from None


@contextmanager
def exclusive(path):
    with os.fdopen(private_fd(path, os.O_RDWR | os.O_CREAT), 'rb') as guard:
        try:
            fcntl.flock(guard, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except BlockingIOError:
            raise Failure('이미 실행 중입니다.') from None
        yield


def identity(row):
    if not isinstance(row, dict):
        raise ValueError('identity')
    no, mark, attempt = (row.get(key) for key in IDENTITY_KEYS)
    if (type(no) is not int or no < 1 or type(attempt) is not int or attempt < 1
            or not isinstance(mark, str) or not re.fullmatch(r'[a-zA-Z0-9-]{1,128}', mark)):
        raise ValueError('identity')
    return no, mark, attempt


def named(which):
    return dict(zip(IDENTITY_KEYS, which))


def deadline(value):
    if not isinstance(value, str):
        raise ValueError('deadline')
    stamp = datetime.fromisoformat(value[:-1] + '+00:00' if value.endswith('Z') else value)
    if stamp.utcoffset() != timedelta(0):
        raise ValueError('deadline')
    return stamp.timestamp()
