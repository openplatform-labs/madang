"""Handle drafts in memory. Madang owns the lease, retry count, and final text."""

import time

from . import Failure
from .common import deadline, identity, named
from .http import NoReply, Rejected


class Relay:
    def __init__(self, madang, claude, max_drafts, *, clock=time.time):
        self.madang = madang
        self.claude = claude
        self.max_drafts = max_drafts
        self.clock = clock

    def report(self, which, result, until):
        body = dict(named(which), **result.report())
        for attempt in range(2):
            left = self.madang.timeout if until is None else until - self.clock()
            if attempt and left <= 0:
                raise NoReply()
            try:
                response = self.madang.ask('draft/done', body,
                                           timeout=min(self.madang.timeout, max(0.1, left)))
                if type(response.get('no')) is not int or response['no'] != which[0]:
                    raise NoReply()
            except Rejected as error:
                if not error.stopped and error.status in (409, 422):
                    print(f'초안 {which[0]} 마당이 결과를 거절했습니다 ({error.status}).')
                    return
                if attempt or not 500 <= error.status < 600:
                    raise
            except NoReply:
                if attempt:
                    raise
            else:
                print(f'초안 {which[0]} {body["end"]}')
                return

    def run(self):
        for _ in range(self.max_drafts):
            answer = self.madang.ask('draft/take', {})
            if 'draft' not in answer:
                raise Failure('마당의 초안 응답을 읽을 수 없습니다.')
            row = answer['draft']
            if row is None:
                return
            try:
                which = identity(row)
            except ValueError:
                raise Failure('마당의 초안 번호를 읽을 수 없습니다.') from None
            try:
                until = deadline(row.get('until'))
            except (ValueError, OverflowError, OSError):
                until = None
            result = self.claude.draft(row, until)
            self.report(which, result, until)
            if result.stop:
                raise Failure('AI 열쇠, 권한 또는 결제를 확인하십시오.')
