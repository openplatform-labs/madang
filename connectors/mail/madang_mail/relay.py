"""One run: recover reports, bring mail in, carry out at most one batch."""

import sys
import time
from collections import Counter

from . import Failure, message
from .journal import identity, named
from .madang import Rejected

# The tests use a hook to kill the process independently of clocks and network timings.
def unchanged(_stage):
    pass


class Relay:
    def __init__(self, settings, journal, madang, send, hook=unchanged, clock=time.time):
        self.settings = settings
        self.journal = journal
        self.madang = madang
        self.send = send
        self.hook = hook
        self.clock = clock

    def ask(self, path, **data):
        return self.madang.ask(path, dict(data, last=self.journal.last()))

    def receive(self, mailbox, dry=False):
        settings = self.settings
        counts = Counter()
        estimated = {}
        for uid in mailbox.uids(settings.max_messages):
            self.hook('before_read')
            raw = mailbox.read(uid, settings.max_bytes)
            self.hook('after_read')
            if raw is None:
                continue
            try:
                if raw is False:
                    raise message.Review('크기 한도')
                mail = message.read(raw, settings)
                sender = None
                at = int(self.clock())
                if mail.task == 'inquiry.mail':
                    sender = message.digest(mail.parts['sender'].lower().encode())
                    seen = self.journal.inquiries.get(sender, {})
                    added = estimated.get(sender, ())
                    if mail.key not in added and self.journal.too_many(
                            sender, mail.key, at, settings.per_hour - len(added)):
                        raise message.Review('시간당 문의 한도')
                    if dry and mail.key not in seen:
                        estimated.setdefault(sender, set()).add(mail.key)
                if not dry:
                    self.hook('before_in')
                    try:
                        answer = self.ask('in/' + mail.task, key=mail.key, parts=mail.parts)
                    except Rejected as refusal:
                        if refusal.stopped or refusal.status not in (409, 422):
                            raise
                        raise message.Review(str(refusal.status)) from None
                    self.hook('after_in')
                    if type(answer.get('id')) is not int or not isinstance(answer.get('model'), str):
                        raise Failure('마당의 수신 응답을 읽을 수 없습니다.')
                    self.hook('before_in_record')
                    self.journal.append(['in', mail.task, mail.key, sender, at])
                    self.hook('after_in_record')
                counts[mail.task] += 1
                folder = settings.processed
            except message.Review as reason:
                counts['review'] += 1
                folder = settings.review
                if not dry:
                    print(f'수신 {uid.decode()}: 확인 ({reason})', file=sys.stderr)
            if not dry:
                self.hook('before_move')
                mailbox.move(uid, folder)
                self.hook('after_move')
        return counts

    def report(self, which, result):
        end, reason = result
        self.hook('before_done')
        answer = self.ask('out/done', **named(which), end=end, reason=reason)
        self.hook('after_done')
        if answer.get('no') != which[0]:
            raise Failure('마당의 발신 응답을 읽을 수 없습니다.')
        self.hook('before_ack')
        self.journal.append(['ack', named(which)])
        self.hook('after_ack')
        print(f'발신 {which[0]}: {end}')

    def save_result(self, which, result):
        self.hook('before_result')
        self.journal.append(['result', named(which), *result])
        self.hook('after_result')

    def recover(self):
        for which, result in list(self.journal.pending.items()):
            if result is None:
                result = ('unsure', '앞 실행이 끝나지 않음')
                self.save_result(which, result)
            self.report(which, result)

    def outgoing(self):
        self.hook('before_take')
        answer = self.ask('out/take')
        self.hook('after_take')
        parcels = answer.get('messages')
        if not isinstance(parcels, list) or len(parcels) > 10:
            raise Failure('마당의 발신 목록을 읽을 수 없습니다.')
        if not parcels:
            return
        try:
            ids = [identity(parcel) for parcel in parcels]
            if len(set(ids)) != len(ids):
                raise ValueError('take')
        except (KeyError, TypeError, ValueError):
            raise Failure('마당의 발신 번호를 읽을 수 없습니다.') from None
        self.hook('before_take_record')
        self.journal.append(['take', [named(which) for which in ids]])
        self.hook('after_take_record')
        for parcel, which in zip(parcels, ids):
            result = self.journal.outcomes.get(which)
            if result is None:
                self.hook('before_smtp')
                result = self.send(parcel)
                self.hook('after_smtp')
                self.save_result(which, result)
            elif which not in self.journal.pending:
                # An already acknowledged attempt is never sent again.
                raise Failure(f'발신 {which[0]}: 이미 끝난 시도입니다.')
            self.report(which, result)

    def compare(self):
        sent = [{'no': no, 'mark': mark} for no, mark in sorted(self.journal.sent)]
        missing = 0
        for start in range(0, len(sent) or 1, 1000):
            answer = self.ask('out/compare', sent=sent[start:start + 1000])
            count = answer.get('missing')
            if type(count) is not int or not 0 <= count <= len(sent[start:start + 1000]):
                raise Failure('마당의 대조 응답을 읽을 수 없습니다.')
            missing += count
        # The platform settles sent pairs and puts other in-flight parcels in review.
        self.journal.append(['compare'])
        return len(sent), missing
