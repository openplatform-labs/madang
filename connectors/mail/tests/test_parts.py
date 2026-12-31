import io
import json
import os
import tempfile
import time
import unittest
from contextlib import redirect_stderr, redirect_stdout
from email import policy
from email.message import EmailMessage
from email.parser import BytesParser
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import patch

from madang_mail import Failure, message, settings, smtp
from madang_mail.cli import main
from madang_mail.journal import Journal, locked, named
from madang_mail.madang import Rejected
from madang_mail.relay import Relay

REPLY = 'q' * 32
BOX = 'sales@example.com'
BACK = f'sales+{REPLY}@example.com'
INQUIRY = 'ask@example.com'
VALID = 'mx.example.com; dmarc=pass header.from=example.com'
MAIL_SETTINGS = SimpleNamespace(
    mailbox=BOX, inquiry=INQUIRY, inbox='INBOX', processed='Processed', review='Review',
    own_addresses={BOX, INQUIRY}, authserv_id='mx.example.com', received_above=0, max_messages=50,
    max_bytes=4096, per_hour=2, timeout=10, smtp_ca=None, smtp_user='',
    smtp=settings.endpoint('smtps://relay.example.com', ('smtps',)),
)
WHICH = (15, 'paperstar321', 1)
PARCEL = dict(named(WHICH), to='boram@example.com', reply=REPLY, subject='종이별 견적',
              body='여기에 적었습니다.\n.본문\n', until='2037-01-01T10:00:00Z')


def mail(to=INQUIRY, sender='보람 <boram@example.com>', lines=(), body='종이별을 찾습니다.'):
    headers = [f'From: {sender}', f'To: {to}', 'Subject: 종이별', *lines]
    return ('\r\n'.join(headers) + '\r\n\r\n' + body).encode()


class Incoming(unittest.TestCase):
    def test_korean_plain_and_alternatives(self):
        text = EmailMessage(policy=policy.SMTP)
        text['From'] = '보람 <boram@example.com>'
        text['To'] = INQUIRY
        text['Subject'] = '종이별 문의'
        text.set_content('한글 본문', charset='euc-kr')
        text.add_alternative('<p>다른 내용</p>', subtype='html')
        found = message.read(text.as_bytes(), MAIL_SETTINGS)
        self.assertEqual(found.parts, dict(sender='boram@example.com', subject='종이별 문의',
                                           body='한글 본문', is_verified=False))

    def test_unknown_charset_and_controller_characters(self):
        raw = (b'From: boram@example.com\r\nTo: ask@example.com\r\n'
               b'Content-Type: text/plain; charset=moonspeak\r\n\r\n' + '종이'.encode('cp949') + b'\x00\x1b')
        self.assertEqual(message.read(raw, MAIL_SETTINGS).parts['body'], '종이')

    def test_html_discards_invisible_content(self):
        html = ('<head><title>숨김</title></head><p>종이 &amp; 별</p><script>숨김</script>'
                '<style>가림</style><div hidden>숨김<b>가림</b></div><div style="display: none !important">숨김</div>'
                '<div aria-hidden="true">가림</div><div style="opacity: 0">가림</div><p>끝</p>')
        raw = mail(lines=['Content-Type: text/html; charset=utf-8'], body=html)
        body = message.read(raw, MAIL_SETTINGS).parts['body']
        self.assertIn('종이 & 별', body)
        self.assertIn('끝', body)
        self.assertNotRegex(body, '숨김|가림')

    def test_quote_is_cut_only_for_a_confident_reply(self):
        quoted = '새 글\n\nOn Friday, Boram wrote:\n> 앞의 글\n> 다음 줄'
        self.assertEqual(message.read(mail(to=BACK, body=quoted), MAIL_SETTINGS).parts['body'], '새 글')
        self.assertIn('앞의 글', message.read(mail(body=quoted), MAIL_SETTINGS).parts['body'])
        for uncertain in ['새 글\n> 수량 10', '> 머리\n> 내용', '새 글\n> 인용\n새로운 결론']:
            with self.subTest(uncertain=uncertain):
                self.assertEqual(message.read(mail(to=BACK, body=uncertain), MAIL_SETTINGS).parts['body'], uncertain)

    def test_attachments_truncation_and_reply_secrets(self):
        text = EmailMessage(policy=policy.SMTP)
        text['From'] = 'boram@example.com'
        text['Delivered-To'] = BACK
        text['Subject'] = REPLY
        text.set_content(REPLY + ' ' + BACK + ' ' + '별' * 20000)
        text.add_attachment(b'this data stays out', maintype='application', subtype='octet-stream',
                            filename=f'{REPLY}-종이별.txt')
        result = message.read(text.as_bytes(), MAIL_SETTINGS)
        self.assertEqual(result.parts['reply'], REPLY)
        self.assertEqual(len(result.parts['body']), 16000)
        self.assertIn('본문이 잘렸습니다.', result.parts['body'])
        self.assertIn('종이별.txt (19 B)', result.parts['body'])
        self.assertNotIn('this data stays out', result.parts['body'])
        self.assertNotIn(REPLY, result.parts['subject'] + result.parts['body'])

    def test_key_comes_from_exactly_one_valid_message_id_or_the_bytes(self):
        # The same Message-ID with changed content must reach Madang as a conflict.
        one = mail(lines=['Message-ID: <paperstar@example.com>'])
        two = mail(lines=['Message-ID: <paperstar@example.com>'], body='다른 글')
        self.assertEqual(message.read(one, MAIL_SETTINGS).key, message.read(two, MAIL_SETTINGS).key)
        self.assertNotEqual(message.read(one, MAIL_SETTINGS).parts, message.read(two, MAIL_SETTINGS).parts)
        for lines in [[], ['Message-ID: ???'], ['Message-ID: <paperstar@example.com>'] * 2]:
            first = mail(lines=lines)
            second = mail(lines=lines, body='다른 글')
            self.assertEqual(message.read(first, MAIL_SETTINGS), message.read(first, MAIL_SETTINGS))
            self.assertNotEqual(message.read(first, MAIL_SETTINGS).key, message.read(second, MAIL_SETTINGS).key)
        self.assertNotEqual(message.read(one, MAIL_SETTINGS).key,
                            message.read(one, SimpleNamespace(**dict(vars(MAIL_SETTINGS), inbox='Other'))).key)

    def test_routes_with_all_four_headers_and_reply_wins(self):
        for field in message.RECIPIENTS:
            with self.subTest(field=field):
                raw = mail(lines=[f'{field}: {BACK}'])
                self.assertEqual(message.read(raw, MAIL_SETTINGS).task, 'mail.reply')
        self.assertEqual(message.read(mail(to='somebody@example.com', lines=[f'Cc: {INQUIRY}']),
                                      MAIL_SETTINGS).task, 'inquiry.mail')
        for to in ['other@example.com', 'sales+' + 'r' * 31 + '@example.com',
                   f'{BACK}, sales+' + 'r' * 32 + '@example.com']:
            with self.assertRaises(message.Review):
                message.read(mail(to=to), MAIL_SETTINGS)

    def test_automatic_and_own_mail(self):
        for line in ['Auto-Submitted: auto-replied', 'Return-Path: <>', 'Precedence: bulk',
                     'List-Id: <news.example.com>', 'Content-Type: multipart/report',
                     'X-Autoreply: yes']:
            with self.subTest(line=line):
                self.assertTrue(message.read(mail(to=BACK, lines=[line]), MAIL_SETTINGS).parts['is_automatic'])
                with self.assertRaises(message.Review):
                    message.read(mail(lines=[line]), MAIL_SETTINGS)
        self.assertFalse(message.read(mail(to=BACK, lines=['Auto-Submitted: no']), MAIL_SETTINGS).parts['is_automatic'])
        for sender in [BOX, INQUIRY, BACK, 'broken', 'boram@example.com, nari@example.com']:
            with self.assertRaises(message.Review):
                message.read(mail(sender=sender), MAIL_SETTINGS)

    def test_auth_result_must_cover_the_from_domain(self):
        for statement, expected in [
            (VALID, True), ('mx.example.com; dkim=pass header.d=example.com', True),
            ('mx.example.com (서버);\r\n dkim=pass header.d="EXAMPLE.COM"', True),
            ('mx.example.com; dmarc=pass header.from=other.example.com', False),
            ('mx.example.com; dkim=pass header.d=other.example.com', False),
            ('mx.example.com; spf=pass smtp.mailfrom=example.com', False),
            (r'mx.example.com (server \) comment); dkim=pass header.d=example.com', True),
            ('mx.example.com; dkim=pass reason="quoted; dkim=pass header.d=example.com"', False),
            ('mx.example.com; dkim=pass (header.d=example.com) header.d=other.example.com', False),
            (VALID + ' header.from=other.example.com', False),
        ]:
            with self.subTest(statement=statement):
                found = message.read(mail(lines=[f'Authentication-Results: {statement}']), MAIL_SETTINGS)
                self.assertIs(found.parts['is_verified'], expected)

    def test_injected_mta_header_cannot_hide_below_real_top_result(self):
        for real in ['mx.example.com; dmarc=fail header.from=example.com',
                     'other.invalid; none', 'mx.example.com; none']:
            raw = mail(lines=[f'Authentication-Results: {real}', f'Authentication-Results: {VALID}'])
            self.assertFalse(message.read(raw, MAIL_SETTINGS).parts['is_verified'])
        msg = BytesParser(policy=policy.default).parsebytes(mail(lines=[f'Authentication-Results: {VALID}']))
        self.assertFalse(message.verified(msg, None, 'mx.example.com'))
        self.assertFalse(message.verified(msg, 'boram@example.com', ''))

    def test_result_below_a_received_was_brought_by_the_sender(self):
        hop, result = 'Received: from far.example by mx.example.com; today', f'Authentication-Results: {VALID}'
        below = SimpleNamespace(**dict(vars(MAIL_SETTINGS), received_above=1))
        for lines, at_top, at_one in [([result, hop], True, False), ([hop, result], False, True),
                                      ([hop, hop, result], False, False), ([hop], False, False)]:
            with self.subTest(lines=lines):
                raw = '\r\n'.join(lines).encode() + b'\r\n' + mail()
                self.assertIs(message.read(raw, MAIL_SETTINGS).parts['is_verified'], at_top)
                self.assertIs(message.read(raw, below).parts['is_verified'], at_one)

    def test_a_mail_that_no_parser_can_read_is_reviewed(self):
        for body in ['<![foo[', '<![foo[x]]>', '<!DOCTYPE [<!foo', '<![if x', '&#xffffffffff;']:
            with self.subTest(body=body):
                try:
                    message.read(mail(lines=['Content-Type: text/html'], body=body), MAIL_SETTINGS)
                except message.Review:
                    pass
        with patch.object(message.Visible, 'feed', side_effect=AssertionError), self.assertRaises(message.Review):
            message.read(mail(lines=['Content-Type: text/html'], body='<p>'), MAIL_SETTINGS)


class JournalFile(unittest.TestCase):
    def test_every_byte_boundary_can_reopen(self):
        with tempfile.TemporaryDirectory() as folder:
            full = Path(folder) / 'complete'
            with locked(full) as journal:
                journal.append(['in', 'inquiry.mail', 'key', 'hash', 1])
                journal.append(['take', [named(WHICH)]])
                journal.append(['result', named(WHICH), 'sent', ''])
                journal.append(['ack', named(WHICH)])
            raw = full.read_bytes()
            self.assertEqual(full.stat().st_mode & 0o777, 0o600)
            shard = Path(folder) / 'shard'
            shard.touch(mode=0o600)
            for length in range(len(raw) + 1):
                with self.subTest(length=length):
                    shard.write_bytes(raw[:length])
                    expected = Journal()
                    for row in raw[:length].splitlines(keepends=True):
                        if row.endswith(b'\n'):
                            expected.apply(json.loads(row))
                    with locked(shard) as reopened:
                        self.assertEqual(reopened.last(), expected.last())
                        self.assertEqual(reopened.sent, expected.sent)
                        self.assertEqual(reopened.pending, expected.pending)
                        reopened.append(['in', 'mail.reply', 'new', None, 2])
                    with locked(shard, True) as reopened:
                        self.assertEqual(reopened.last()['in']['key'], 'new')

    def test_overlapping_run_and_public_files_are_refused(self):
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / 'ledger'
            with locked(file):
                with self.assertRaises(Failure), locked(file):
                    pass
            file.chmod(0o644)
            with self.assertRaises(Failure), locked(file):
                pass

    def test_complete_corrupt_record_is_not_treated_as_a_torn_tail(self):
        with self.assertRaises(Failure):
            Journal().load(io.BytesIO(b'[]\n'))


class Imap:
    def __init__(self, *rows):
        self.rows = dict(zip([str(i).encode() for i in range(1, len(rows) + 1)], rows))
        self.moves = []

    def uids(self, limit):
        return list(self.rows)[:limit]

    def read(self, uid, limit):
        return self.rows[uid]

    def move(self, uid, folder):
        self.moves.append((uid, folder))
        del self.rows[uid]


class Api:
    def __init__(self, error=None, parcels=()):
        self.calls = []
        self.error = error
        self.parcels = parcels

    def ask(self, path, data):
        self.calls.append((path, data))
        if self.error:
            raise self.error
        if path == 'out/take':
            return {'messages': list(self.parcels)}
        if path == 'out/done':
            return {'no': data['no']}
        if path == 'out/compare':
            return {'missing': 0}
        return {'model': 'inquiry.request', 'id': 5}


class Run(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)
        self.path = Path(self.folder.name) / 'journal'
        self.output = io.StringIO()
        self.capture(redirect_stderr(self.output))
        self.capture(redirect_stdout(self.output))

    def capture(self, context):
        context.__enter__()
        self.addCleanup(context.__exit__, None, None, None)

    def test_receipt_records_before_move_and_tolerates_bad_mail_and_rate_limits(self):
        api = Api()
        imap = Imap(False, b'not a message', mail(), mail(body='둘'), mail(body='셋'), mail(to=BACK))
        with locked(self.path) as journal:
            counts = Relay(MAIL_SETTINGS, journal, api, None, clock=lambda: 10000).receive(imap)
            self.assertEqual(counts, {'review': 3, 'inquiry.mail': 2, 'mail.reply': 1})
            self.assertEqual(journal.last()['in']['task'], 'mail.reply')
        self.assertEqual([folder for _, folder in imap.moves],
                         ['Review', 'Review', 'Processed', 'Processed', 'Review', 'Processed'])
        self.assertEqual(api.calls[1][1]['last']['in']['key'], api.calls[0][1]['key'])
        self.assertNotIn(REPLY.encode(), self.path.read_bytes())
        self.assertNotIn(b'boram@example.com', self.path.read_bytes())

    def test_api_failures_keep_mail_and_stopped_wins_over_conflict(self):
        for problem in [Rejected(401), Rejected(403), Rejected(429), Rejected(503), Rejected(409, True), Failure('연결')]:
            with self.subTest(problem=problem), locked(self.path) as journal:
                imap = Imap(mail(), False)
                with self.assertRaises(Failure):
                    Relay(MAIL_SETTINGS, journal, Api(problem), None).receive(imap)
                self.assertEqual(imap.moves, [])
        for status in [409, 422]:
            with self.subTest(status=status), locked(self.path) as journal:
                imap = Imap(mail())
                Relay(MAIL_SETTINGS, journal, Api(Rejected(status)), None).receive(imap)
                self.assertEqual(imap.moves, [(b'1', 'Review')])

    def test_dry_run_only_reads_and_reports_counts(self):
        with locked(self.path, True) as journal:
            imap = Imap(mail(), False, mail(to=BACK))
            counts = Relay(MAIL_SETTINGS, journal, None, None).receive(imap, dry=True)
            self.assertEqual(counts, {'inquiry.mail': 1, 'review': 1, 'mail.reply': 1})
            self.assertEqual(imap.moves, [])
            self.assertFalse(self.path.exists())

    def test_lost_done_is_retried_without_resending(self):
        outbound = []
        def send(row):
            outbound.append(row['no'])
            return 'sent', ''
        def die(stage):
            if stage == 'after_done':
                raise Failure('시험 중단')
        api = Api(parcels=[PARCEL])
        with locked(self.path) as journal, self.assertRaises(Failure):
            Relay(MAIL_SETTINGS, journal, api, send, die).outgoing()
        with locked(self.path) as journal:
            Relay(MAIL_SETTINGS, journal, api, send).recover()
            self.assertEqual(journal.pending, {})
            self.assertEqual(journal.sent, {WHICH[:2]})
        self.assertEqual(outbound, [WHICH[0]])
        self.assertEqual(api.calls[-1], api.calls[-2])

    def test_unknown_taken_mail_reports_unsure_on_restart(self):
        def die(stage):
            if stage == 'after_take_record':
                raise Failure('시험 중단')
        api = Api(parcels=[PARCEL])
        with locked(self.path) as journal, self.assertRaises(Failure):
            Relay(MAIL_SETTINGS, journal, api, None, die).outgoing()
        with locked(self.path) as journal:
            Relay(MAIL_SETTINGS, journal, api, None).recover()
        self.assertEqual(api.calls[-1][1]['end'], 'unsure')

    def test_compare_chunks_sent_pairs_without_reporting_again(self):
        api = Api()
        with locked(self.path) as journal:
            journal.sent = {(n, 'paperstar') for n in range(1, 1002)}
            self.assertEqual(Relay(MAIL_SETTINGS, journal, api, None).compare(), (1001, 0))
        self.assertEqual([len(data['sent']) for _, data in api.calls], [1000, 1])
        self.assertTrue(all(path == 'out/compare' for path, _ in api.calls))


class SmtpParts(unittest.TestCase):
    def test_headers_and_envelope(self):
        from_, to, content, _ = smtp.prepared(PARCEL, BOX)
        self.assertEqual((from_, to), (BACK, 'boram@example.com'))
        self.assertIn(b'\r\n..', content)
        msg = BytesParser(policy=policy.default).parsebytes(content)
        self.assertEqual(str(msg['Reply-To']), BACK)
        self.assertEqual(str(msg['Message-ID']), '<15.paperstar321.1@example.com>')
        self.assertNotIn('Auto-Submitted', msg)
        for key, value in [('to', 'boram@example.com, other@example.com'),
                           ('to', 'boram@example.com\r\nBcc: other@example.com'),
                           ('subject', '견적\r\nBcc: other@example.com')]:
            with self.assertRaises(ValueError):
                smtp.prepared(dict(PARCEL, **{key: value}), BOX)

    def test_expired_parcels_do_not_connect(self):
        with patch('madang_mail.smtp.smtplib.SMTP_SSL') as socket:
            end = smtp.deliver(dict(PARCEL, until='2020-01-01T10:00:00Z'), MAIL_SETTINGS, None)
            self.assertEqual(end[0], 'failed')
            socket.assert_not_called()

    def test_deadline_after_body_does_not_send_a_terminator(self):
        now = time.time()
        stage = ''

        def changed(next_stage):
            nonlocal stage
            stage = next_stage

        def clock():
            return now + 10**9 if stage == 'after_smtp_body' else now

        with patch('madang_mail.smtp.smtplib.SMTP_SSL') as socket:
            server = socket.return_value
            server.connect.return_value = (220, b'')
            server.mail.return_value = (250, b'')
            server.rcpt.return_value = (250, b'')
            server.docmd.return_value = (354, b'')
            self.assertEqual(smtp.deliver(PARCEL, MAIL_SETTINGS, None, clock, changed), ('failed', '기한 지남'))
            server.send.assert_called_once()
            server.getreply.assert_not_called()

    def test_outcome_depends_on_data_boundary(self):
        for problem, code, expected in [('body', 250, 'failed'), ('dot', 250, 'unsure'),
                                        ('reply', 250, 'unsure'), ('', 550, 'failed'), ('', 250, 'sent')]:
            with self.subTest(problem=problem, code=code), patch('madang_mail.smtp.smtplib.SMTP_SSL') as socket:
                server = socket.return_value
                server.connect.return_value = (220, b'')
                server.mail.return_value = (250, b'')
                server.rcpt.return_value = (250, b'')
                server.docmd.return_value = (354, b'')
                server.getreply.return_value = (code, b'')
                error = OSError('outside response')
                if problem == 'body':
                    server.send.side_effect = [error]
                elif problem == 'dot':
                    server.send.side_effect = [None, error]
                elif problem == 'reply':
                    server.getreply.side_effect = error
                self.assertEqual(smtp.deliver(PARCEL, MAIL_SETTINGS, None)[0], expected)


class Configuration(unittest.TestCase):
    def test_loopback_and_secret_files(self):
        for url in ['http://localhost:8780', 'https://127.0.0.1:8780', 'https://[::1]:8780']:
            settings.endpoint(url, ('http', 'https'), local=True)
        for url in ['https://relay.example.com', 'http://127.0.0.1@relay.example.com',
                    'http://127.0.0.1/redirect', 'http://0.0.0.0']:
            with self.assertRaises(ValueError):
                settings.endpoint(url, ('http', 'https'), local=True)
        with tempfile.TemporaryDirectory() as folder:
            file = Path(folder) / 'token'
            file.write_text('made-up-token\n')
            file.chmod(0o644)
            with self.assertRaises(Failure):
                settings.secret(file)
            file.chmod(0o600)
            self.assertEqual(settings.secret(file), 'made-up-token')
            alias = file.with_name('alias')
            alias.symlink_to(file)
            with self.assertRaises(Failure):
                settings.secret(alias)

    def test_dry_run_uses_examine_and_does_not_open_madang(self):
        example = Path('madang-mail.ini.example').read_text()
        with tempfile.TemporaryDirectory() as folder, redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
            path = Path(folder) / 'config'
            path.write_text(example.replace('authserv_id = mx.example.com', 'authserv_id ='))
            password = path.with_name('imap-password')
            password.write_text('made-up')
            os.chmod(password, 0o600)
            with patch('madang_mail.cli.open_mailbox') as opened, patch('madang_mail.cli.Madang') as api:
                opened.return_value.__enter__.return_value = Imap(mail())
                self.assertEqual(main(['--config', str(path), '--dry-run']), 0)
                api.assert_not_called()
                self.assertIs(opened.call_args.args[-1], True)
