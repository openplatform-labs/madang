"""Append-only notice record. A newline commits a whole record."""

import json
import os
from contextlib import contextmanager
from pathlib import Path

from . import Failure
from .common import exclusive, identity, named, private_fd
from .outcome import OUTCOMES

MAX_LINE = 64 * 1024


@contextmanager
def locked(path):
    with exclusive(Path(str(path) + '.lock')):
        with os.fdopen(private_fd(path, os.O_RDWR | os.O_CREAT), 'r+b') as file:
            journal = Journal(file)
            journal.load()
            # Persist the directory entry before the first possible send.
            directory = os.open(path.parent, os.O_RDONLY | os.O_DIRECTORY)
            try:
                os.fsync(directory)
            finally:
                os.close(directory)
            yield journal


class Journal:
    def __init__(self, file):
        self.file = file
        self.out = None
        self.pending = {}
        self.outcomes = {}
        self.sent = set()

    def load(self):
        while True:
            start = self.file.tell()
            line = self.file.readline(MAX_LINE + 1)
            if not line:
                return
            if len(line) > MAX_LINE:
                raise Failure('기록의 한 줄이 너무 깁니다.')
            if not line.endswith(b'\n'):
                self.file.truncate(start)
                self.file.seek(start)
                os.fsync(self.file.fileno())
                return
            try:
                self.apply(json.loads(line))
            except (TypeError, ValueError, KeyError, RecursionError):
                raise Failure('기록의 완전한 줄이 손상되었습니다.') from None

    def append(self, row):
        wire = json.dumps(row, ensure_ascii=True, separators=(',', ':')).encode('ascii') + b'\n'
        if len(wire) > MAX_LINE:
            raise Failure('기록의 한 줄이 너무 깁니다.')
        self.file.write(wire)
        self.file.flush()
        os.fsync(self.file.fileno())
        self.apply(row)

    def apply(self, row):
        if not isinstance(row, list) or not row:
            raise ValueError('record')
        kind = row[0]
        if kind == 'take' and len(row) == 2 and isinstance(row[1], list) and 1 <= len(row[1]) <= 10:
            for fields in row[1]:
                self.out = identity(fields)
                if self.out not in self.outcomes:
                    self.pending.setdefault(self.out, None)
        elif kind == 'result' and len(row) == 3:
            which, result = identity(row[1]), row[2]
            if result not in OUTCOMES or which not in self.pending or self.pending[which] is not None:
                raise ValueError('result')
            self.outcomes[which] = self.pending[which] = result
            if result == 'sent':
                self.sent.add(which[:2])
        elif kind == 'ack' and len(row) == 2:
            which = identity(row[1])
            if self.pending.get(which) is None:
                raise ValueError('ack')
            del self.pending[which]
        elif kind == 'compare' and len(row) == 1:
            for which in self.pending:
                self.outcomes.setdefault(which, 'interrupted')
            self.pending.clear()
        else:
            raise ValueError('record')

    def last(self):
        return {'out': named(self.out) if self.out is not None else None, 'in': None}
