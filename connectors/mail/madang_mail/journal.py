"""Append-only connector record. A newline commits a whole record."""

import fcntl
import json
import os
import re
from contextlib import contextmanager
from pathlib import Path

from . import Failure
from .settings import private_fd

ENDS = {'sent', 'failed', 'unsure'}


def identity(parcel):
    no, mark, attempt = (parcel[key] for key in ('no', 'mark', 'attempt'))
    if (type(no) is not int or no < 1 or type(attempt) is not int or attempt < 1
            or not isinstance(mark, str) or not re.fullmatch(r'[a-zA-Z0-9-]{1,128}', mark)):
        raise ValueError('parcel')
    return no, mark, attempt


def named(which):
    return dict(zip(('no', 'mark', 'attempt'), which))


@contextmanager
def locked(path, read_only=False):
    # Keep the lock separate so reading/recovering the journal never replaces its inode.
    lock = Path(str(path) + '.lock')
    try:
        with os.fdopen(private_fd(lock, os.O_RDWR | os.O_CREAT), 'rb') as guard:
            try:
                fcntl.flock(guard, fcntl.LOCK_EX | fcntl.LOCK_NB)
            except BlockingIOError:
                raise Failure('이미 실행 중입니다.') from None
            ledger = Journal()
            try:
                flags = os.O_RDONLY if read_only else os.O_RDWR | os.O_CREAT
                fd = private_fd(path, flags)
            except FileNotFoundError:
                if not read_only:
                    raise
                yield ledger
                return
            with os.fdopen(fd, 'rb' if read_only else 'r+b') as file:
                ledger.load(file)
                if not read_only:
                    # Also persist the directory entry on the first run.
                    directory = os.open(path.parent, os.O_RDONLY)
                    try:
                        os.fsync(directory)
                    finally:
                        os.close(directory)
                    if file.read(1):
                        file.truncate(ledger.offset)
                        file.seek(ledger.offset)
                        os.fsync(file.fileno())
                    ledger.file = file
                yield ledger
    except OSError:
        raise Failure('기록이나 잠금 파일을 쓰거나 읽을 수 없습니다.') from None


class Journal:
    def __init__(self):
        self.file = None
        self.offset = 0
        self.out = None
        self.received = None
        self.pending = {}
        self.outcomes = {}
        self.sent = set()
        self.inquiries = {}

    def load(self, file):
        for line in file:
            if not line.endswith(b'\n'):
                break
            try:
                self.apply(json.loads(line))
            except (IndexError, KeyError, TypeError, ValueError):
                raise Failure('기록의 완전한 줄이 손상되었습니다.') from None
            self.offset += len(line)
        file.seek(self.offset)

    def append(self, record):
        data = json.dumps(record, ensure_ascii=True, separators=(',', ':')).encode() + b'\n'
        self.file.write(data)
        self.file.flush()
        os.fsync(self.file.fileno())
        self.apply(record)

    def apply(self, record):
        kind = record[0]
        if kind == 'take':
            for parcel in record[1]:
                self.out = identity(parcel)
                if self.out not in self.outcomes:
                    self.pending.setdefault(self.out, None)
        elif kind == 'result':
            which, end, reason = identity(record[1]), record[2], record[3]
            if end not in ENDS or which not in self.pending:
                raise ValueError('result')
            self.pending[which] = self.outcomes[which] = (end, reason)
            if end == 'sent':
                self.sent.add(which[:2])
        elif kind == 'ack':
            del self.pending[identity(record[1])]
        elif kind == 'compare':
            self.pending.clear()
        elif kind == 'in':
            _, task, key, sender, at = record
            self.received = {'task': task, 'key': key}
            if sender:
                self.inquiries.setdefault(sender, {}).setdefault(key, at)
        else:
            raise ValueError('record')

    def last(self):
        return {'out': named(self.out) if self.out else None, 'in': self.received}

    def too_many(self, sender, key, now, limit):
        seen = self.inquiries.get(sender, {})
        return key not in seen and sum(at > now - 3600 for at in seen.values()) >= limit
