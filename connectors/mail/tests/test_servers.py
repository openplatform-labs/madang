"""Run outside a socket-restricted sandbox: python3 -m unittest tests.test_servers."""

import os
import shutil
import signal
import subprocess
import sys
import tempfile
import unittest
from contextlib import contextmanager
from email import policy
from email.parser import BytesParser
from pathlib import Path

from . import fake_madang, fakes
from .test_parts import BACK, INQUIRY, PARCEL, REPLY, VALID, mail

ROOT = Path(__file__).resolve().parents[1]
CRASH = """
import os, signal, sys
from madang_mail.cli import main
wanted, occurrence = sys.argv[2:]
left = int(occurrence)
def crash(stage):
    global left
    if stage == wanted:
        left -= 1
        if left == 0:
            os.kill(os.getpid(), signal.SIGKILL)
sys.exit(main(['--config', sys.argv[1]], hook=crash))
"""
IN_STAGES = ('read', 'in', 'in_record', 'move')
OUT_STAGES = ('take', 'take_record', 'smtp', 'smtp_connect', 'smtp_tls', 'smtp_login',
              'smtp_mail', 'smtp_rcpt', 'smtp_data', 'smtp_body', 'smtp_dot', 'smtp_reply',
              'result', 'done', 'ack')


class Services:
    def __init__(self, root, imap, smtp, api, cert, starttls):
        self.root, self.imap, self.smtp, self.api = root, imap, smtp, api
        self.config = root / 'madang-mail.ini'
        for name, value in [('token', fakes.TOKEN), ('imap-password', fakes.PASSWORD), ('smtp-password', fakes.PASSWORD)]:
            path = root / name
            path.write_text(value + '\n')
            path.chmod(0o600)
        scheme = 'smtp' if starttls else 'smtps'
        self.config.write_text(f"""
[madang]
url = http://127.0.0.1:{api.server_address[1]}
token_file = token
[imap]
url = imaps://127.0.0.1:{imap.server_address[1]}
user = {fakes.USER}
password_file = imap-password
ca_file = {cert}
[smtp]
url = {scheme}://127.0.0.1:{smtp.server_address[1]}
user = {fakes.USER}
password_file = smtp-password
ca_file = {cert}
[mail]
mailbox = {fakes.USER}
inquiry = {INQUIRY}
authserv_id = mx.example.com
timeout = 3
""")
        self.put(1, mail(lines=['Message-ID: <paperstar-1@example.com>', f'Authentication-Results: {VALID}']))
        self.put(2, mail(to=BACK, lines=['Message-ID: <paperstar-2@example.com>',
                                       f'Authentication-Results: {VALID}'], body='견적을 받았습니다.'))

    def put(self, uid, raw):
        (self.imap.spool / 'INBOX' / f'{uid}.eml').write_bytes(raw)

    def run(self, *args, stage=None, occurrence=1):
        if stage:
            cmd = [sys.executable, '-c', CRASH, str(self.config), stage, str(occurrence)]
        else:
            cmd = [sys.executable, str(ROOT / 'madang-mail'), '--config', str(self.config), *args]
        return subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, timeout=15,
                              env=dict(os.environ, PYTHONDONTWRITEBYTECODE='1'))


class WithServers(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        openssl = shutil.which('openssl')
        if not openssl:
            raise unittest.SkipTest('openssl is required for the temporary TLS certificate')
        folder = tempfile.TemporaryDirectory(prefix='paperstar-tls-')
        cls.addClassCleanup(folder.cleanup)
        root = Path(folder.name)
        cls.cert, cls.key = root / 'cert.pem', root / 'key.pem'
        config = root / 'certificate.cnf'
        config.write_text("""[req]
distinguished_name = dn
x509_extensions = local
prompt = no
[dn]
CN = localhost
[local]
subjectAltName = IP:127.0.0.1,DNS:localhost
basicConstraints = critical,CA:TRUE
""")
        subprocess.run([openssl, 'req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-days', '1',
                        '-config', str(config), '-keyout', str(cls.key), '-out', str(cls.cert)],
                       check=True, capture_output=True, timeout=20)

    @contextmanager
    def servers(self, starttls=True):
        with tempfile.TemporaryDirectory(prefix='paperstar-mail-') as folder:
            root = Path(folder)
            tls = fakes.tls_context(self.cert, self.key)
            with fakes.running(fakes.Server(0, fakes.Imap, tls)) as imap, \
                 fakes.running(fakes.Server(0, fakes.Smtp, tls, starttls)) as smtp, \
                 fakes.running(fake_madang.Server(dict(PARCEL))) as api:
                imap.spool = fakes.folders(root / 'imap')
                yield Services(root, imap, smtp, api, self.cert, starttls)

    def assert_recovered(self, service):
        restarted = service.run()
        self.assertEqual(restarted.returncode, 0, restarted.stderr)
        counts = [task for task, _ in service.api.inbox]
        self.assertCountEqual(counts, ['inquiry.mail', 'mail.reply'])
        self.assertEqual(len(list((service.imap.spool / 'Processed').glob('*.eml'))), 2)
        self.assertLessEqual(len(service.smtp.delivered), 1)
        # A further cron run must stay quiet.
        before = len(service.smtp.delivered)
        again = service.run()
        self.assertEqual(again.returncode, 0, again.stderr)
        self.assertEqual(len(service.smtp.delivered), before)
        return before

    def test_crash_before_and_after_each_inbound_step_for_both_messages(self):
        for step in IN_STAGES:
            for side in ('before', 'after'):
                for occurrence in (1, 2):
                    stage = side + '_' + step
                    with self.subTest(stage=stage, occurrence=occurrence), self.servers() as service:
                        killed = service.run(stage=stage, occurrence=occurrence)
                        self.assertEqual(killed.returncode, -signal.SIGKILL, killed.stderr)
                        self.assertEqual(self.assert_recovered(service), 1)

    def test_crash_before_and_after_each_outbound_step(self):
        for step in OUT_STAGES:
            for side in ('before', 'after'):
                stage = side + '_' + step
                with self.subTest(stage=stage), self.servers() as service:
                    killed = service.run(stage=stage)
                    self.assertEqual(killed.returncode, -signal.SIGKILL, killed.stderr)
                    if stage in ('after_take', 'before_take_record'):
                        service.api.expire()
                        self.assertEqual(service.api.state, 'unsure')
                    delivered = self.assert_recovered(service)
                    if stage in ('before_take', 'after_smtp', 'after_smtp_reply', 'before_result', 'after_result',
                                 'before_done', 'after_done', 'before_ack', 'after_ack'):
                        self.assertEqual(delivered, 1)
                    if stage == 'after_take_record' or stage == 'before_smtp':
                        self.assertEqual(service.api.state, 'unsure')
                    if stage in ('after_result', 'before_done', 'after_done', 'before_ack', 'after_ack'):
                        self.assertEqual(service.api.state, 'sent')

    def test_real_tls_servers_envelope_and_headers(self):
        for starttls in (True, False):
            with self.subTest(starttls=starttls), self.servers(starttls) as service:
                self.assertEqual(self.assert_recovered(service), 1)
                sender, recipient, raw = service.smtp.delivered[0]
                self.assertEqual(sender, f'<{BACK}>'.encode())
                self.assertEqual(recipient, b'<boram@example.com>')
                parsed = BytesParser(policy=policy.default).parsebytes(raw)
                self.assertEqual(str(parsed['Reply-To']), BACK)
                self.assertEqual(str(parsed['From']), fakes.USER)
                self.assertNotIn('Auto-Submitted', parsed)
                self.assertNotIn(REPLY.encode(), (service.root / 'mail.journal').read_bytes())

    def test_lost_in_and_done_http_responses_retry_without_duplicates(self):
        for path in ('/api/in/inquiry.mail', '/api/in/mail.reply', '/api/out/done'):
            with self.subTest(path=path), self.servers() as service:
                service.api.cut = path
                failed = service.run()
                self.assertEqual(failed.returncode, 1, failed.stderr)
                self.assertEqual(self.assert_recovered(service), 1)
                calls = [data for name, data in service.api.calls if path == name]
                self.assertEqual(len(calls), 2)
                if path.endswith('done'):
                    self.assertEqual(calls[0], calls[1])
                else:
                    self.assertEqual(calls[0]['key'], calls[1]['key'])
                    self.assertEqual(calls[0]['parts'], calls[1]['parts'])

    def test_lost_take_response_leaves_expired_mail_for_human_review(self):
        with self.servers() as service:
            service.api.cut = '/api/out/take'
            self.assertEqual(service.run().returncode, 1)
            service.api.expire()
            self.assertEqual(self.assert_recovered(service), 0)
            self.assertEqual(service.api.state, 'unsure')

    def test_smtp_rejection_and_lost_reply_are_distinct(self):
        for reject, cut, count, end in [
            ('rcpt', '', 0, 'failed'), ('data', '', 0, 'failed'),
            ('', 'before_data', 0, 'failed'), ('', 'after_data', 1, 'unsure'),
        ]:
            with self.subTest(reject=reject, cut=cut), self.servers() as service:
                service.smtp.cut, service.smtp.reject = cut, reject
                self.assertEqual(self.assert_recovered(service), count)
                self.assertEqual(service.api.state, end)

    def test_dry_run_and_stopped_compare(self):
        with self.servers() as service:
            preview = service.run('--dry-run')
            self.assertEqual(preview.returncode, 0, preview.stderr)
            self.assertIn('문의 1건, 답장 1건', preview.stdout)
            self.assertIn((b'EXAMINE', b''), service.imap.commands)
            self.assertEqual(service.api.calls, [])
            self.assertEqual(service.smtp.commands, [])
            self.assertEqual(len(list((service.imap.spool / 'INBOX').glob('*.eml'))), 2)
            self.assertEqual(self.assert_recovered(service), 1)
            service.api.stopped = True
            service.put(3, mail())
            stopped = service.run()
            self.assertEqual(stopped.returncode, 1, stopped.stderr)
            self.assertTrue((service.imap.spool / 'INBOX/3.eml').exists())
            compared = service.run('compare')
            self.assertEqual(compared.returncode, 0, compared.stderr)
            self.assertIn('대조 1건', compared.stdout)
            self.assertEqual(service.api.state, 'sent')

    def test_untrusted_certificates_are_rejected(self):
        with self.servers() as service:
            config = service.config.read_text()
            service.config.write_text(config.replace(f'ca_file = {self.cert}', '', 1))
            result = service.run()
            self.assertEqual(result.returncode, 1, result.stderr)
            self.assertEqual(service.api.calls, [])
            service.config.write_text(config.rsplit(f'ca_file = {self.cert}', 1)[0] +
                                      config.rsplit(f'ca_file = {self.cert}', 1)[1])
            result = service.run()
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(service.api.state, 'failed')
            self.assertEqual(service.smtp.delivered, [])

    def test_size_is_checked_before_fetching_body(self):
        with self.servers() as service:
            service.config.write_text(service.config.read_text() + 'max_bytes = 2048\n')
            service.put(3, b'x' * 4096)
            self.assertEqual(self.assert_recovered(service), 1)
            self.assertTrue((service.imap.spool / 'Review/3.eml').exists())
            self.assertNotIn(b'3', service.imap.body_reads)
