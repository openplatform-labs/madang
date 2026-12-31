"""Recover earlier results, then take and handle at most one batch."""

from . import Failure
from .common import identity, named
from .http import NoReply, Rejected
from .outcome import OUTCOMES


class Relay:
    def __init__(self, journal, madang, slack):
        self.journal = journal
        self.madang = madang
        self.slack = slack

    def report(self, which, result):
        end, reason, final = OUTCOMES[result]
        data = dict(named(which), end=end, reason=reason, last=self.journal.last())
        if final:
            data['final'] = True
        try:
            response = self.madang.ask('out/done', data)
        except Rejected as error:
            if error.stopped or error.status not in (409, 422):
                raise
            summary = f'마당이 결과를 거절했습니다 ({error.status}).'
        else:
            if type(response.get('no')) is not int or response['no'] != which[0]:
                raise NoReply()
            summary = end
        self.journal.append(['ack', named(which)])
        print(f'알림 {which[0]} {summary}')

    def save(self, which, result):
        self.journal.append(['result', named(which), result])

    def recover(self):
        for which, result in list(self.journal.pending.items()):
            if result is None:
                result = 'interrupted'
                self.save(which, result)
            self.report(which, result)

    def run(self):
        self.recover()
        rows = self.madang.ask('out/take', {'last': self.journal.last()}).get('messages')
        if not isinstance(rows, list) or len(rows) > 10:
            raise Failure('마당의 발신 목록을 읽을 수 없습니다.')
        if not rows:
            return
        try:
            ids = [identity(row) for row in rows]
            if len(set(ids)) != len(ids):
                raise ValueError('batch')
        except ValueError:
            raise Failure('마당의 발신 번호를 읽을 수 없습니다.') from None
        self.journal.append(['take', [named(which) for which in ids]])
        for which, row in zip(ids, rows):
            if which not in self.journal.pending:
                print(f'알림 {which[0]} 이미 끝난 시도')
                continue
            result = self.slack.deliver(row)
            self.save(which, result)
            self.report(which, result)
            if result in ('roster_auth', 'post_auth'):
                raise Failure('채팅 토큰과 권한을 확인하십시오.')

    def compare(self):
        sent = [{'no': no, 'mark': mark} for no, mark in sorted(self.journal.sent)]
        missing = 0
        for start in range(0, len(sent) or 1, 1000):
            batch = sent[start:start + 1000]
            count = self.madang.ask('out/compare', {'sent': batch}).get('missing')
            if type(count) is not int or not 0 <= count <= len(batch):
                raise Failure('마당의 대조 응답을 읽을 수 없습니다.')
            missing += count
        self.journal.append(['compare'])
        return len(sent), missing
