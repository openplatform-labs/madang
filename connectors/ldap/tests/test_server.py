"""With a real OpenLDAP server, and a stand-in for Madang that writes down what it gets."""

import contextlib
import io
import json
import socket
import tempfile
import threading
import unittest
from http.server import BaseHTTPRequestHandler
from pathlib import Path
from socketserver import TCPServer

from madang_ldap import Failure, settings
from madang_ldap.cli import main
from madang_ldap.ldap import Ldap, Unreachable

from . import server as ldap_server
from .server import INNER, READER, ROOT, SALES, SECRET, USERS, Server, person


class Madang(BaseHTTPRequestHandler):
    def do_POST(self):
        it = self.server
        body = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        path = self.path.rsplit('/', 1)[1]
        it.heard.append((path, body, dict(self.headers)))
        if it.drops.pop(path, None):
            self.close_connection = True
            return
        answers = {'begin': {'run': 7, 'groups': it.groups}, 'finish': {'plan': ['계획']} if body.get('dry_run') else it.end}
        status, answer = it.refuses or (200, answers.get(path, {}))
        raw = json.dumps(answer).encode()
        self.send_response(status)
        self.send_header('Content-Length', str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def log_message(self, *_):
        pass


@unittest.skipUnless(ldap_server.find(), 'there is no slapd here')
class WithServer(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        folder = tempfile.TemporaryDirectory()
        cls.addClassCleanup(folder.cleanup)
        cls.folder = Path(folder.name)
        many = [person(number, f'man{number:04d}', f'사람{number}', title='사원', employeeType='left' if number == 1200 else 'staff')
                for number in range(100, 1201)]
        cls.ldap = Server(cls.folder, ldap_server.usual() + many, more='sizelimit size.soft=500 size.hard=500 size.prtotal=unlimited')
        cls.addClassCleanup(cls.ldap.close)

    def setUp(self):
        # Not `HTTPServer`: it asks for the name of this computer, which can take half a minute.
        self.madang = TCPServer(('127.0.0.1', 0), Madang)
        self.madang.heard, self.madang.drops, self.madang.refuses = [], {}, None
        self.madang.groups, self.madang.end = [USERS, SALES], {'end': 'waiting', 'reason': ''}
        threading.Thread(target=self.madang.serve_forever, daemon=True).start()
        self.addCleanup(self.madang.server_close)
        self.addCleanup(self.madang.shutdown)

    def run_it(self, *arguments, more='', change=lambda text: text):
        path = self.ldap.write_settings(f'http://127.0.0.1:{self.madang.server_address[1]}/', more=more)
        path.write_text(change(path.read_text(encoding='utf-8')), encoding='utf-8')
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = main(['--config', str(path), *arguments])
        return code, out.getvalue(), err.getvalue()

    def rows(self, kind):
        return [row for path, body, _ in self.madang.heard if path == kind for row in body['rows']]

    def test_everybody_comes_page_by_page(self):
        code, out, err = self.run_it(more='[people]\ninactive_attribute = employeeType\ninactive_values = left')
        self.assertEqual((code, err.count('telephoneNumber')), (0, 1), err)
        self.assertIn('승인을 기다립니다', out)
        people = {row['login']: row for row in self.rows('people')}
        self.assertEqual(len(people), 1104)
        self.assertEqual([path for path, _, _ in self.madang.heard], ['begin', 'people', 'people', 'people', 'groups', 'finish'])
        kim, lee = people['kim'], people['lee']
        self.assertEqual((kim['name'], kim['code'], kim['department'], kim['manager'], kim['active']), ('김모의', 'M1', '영업부', '', True))
        self.assertEqual((lee['manager'], lee['title']), (kim['id'], ''))
        self.assertFalse(people['man1200']['active'])
        # Nobody has a telephone, so nothing is said about it.
        self.assertNotIn('phone', kim)
        finish = self.madang.heard[-1][1]
        self.assertEqual((finish['people'], finish['groups'], finish['dry_run']), (1104, 2, False))
        headers = self.madang.heard[-1][2]
        self.assertEqual((headers['Authorization'], headers['X-Madang']), ('Bearer madang_1_x', '1'))

    def test_groups_in_groups(self):
        self.run_it()
        ids = {row['login']: row['id'] for row in self.rows('people')}
        groups = {row['id']: row['members'] for row in self.rows('groups')}
        self.assertEqual(groups[USERS], sorted([ids['kim'], ids['lee'], ids['park']]))
        self.assertEqual(groups[SALES], [ids['kim']])

    def test_a_look_says_what_would_be_done(self):
        code, out, _ = self.run_it('--dry-run')
        self.assertEqual(code, 0)
        self.assertIn('계획', out)
        self.assertTrue(self.madang.heard[-1][1]['dry_run'])

    def test_the_groups_are_listed_without_madang(self):
        code, out, _ = self.run_it('groups')
        self.assertEqual((code, self.madang.heard), (0, []))
        self.assertIn(f'{INNER}  team', out)

    def test_a_group_that_is_not_there_is_told(self):
        self.madang.groups = [USERS, 'gone']
        _, _, err = self.run_it()
        self.assertIn('gone', err)
        self.assertEqual(self.madang.heard[-1][1]['groups'], 1)

    def test_an_answer_that_gets_lost(self):
        self.madang.drops = {'people': 1}
        code, _, _ = self.run_it()
        self.assertEqual(code, 0)
        parts = [body['part'] for path, body, _ in self.madang.heard if path == 'people']
        self.assertEqual(parts, [0, 0, 1, 2])
        # The end isn't sent twice.
        self.madang.heard, self.madang.drops = [], {'finish': 1}
        code, _, err = self.run_it()
        self.assertEqual((code, [path for path, _, _ in self.madang.heard].count('finish')), (1, 1))
        self.assertIn('관리 창구에서', err)

    def test_what_madang_refuses_is_told(self):
        self.madang.refuses = (401, {'error': '토큰이 맞지 않습니다.'})
        code, _, err = self.run_it()
        self.assertEqual((code, len(self.madang.heard)), (1, 1))
        self.assertIn('토큰이 맞지 않습니다', err)
        self.assertNotIn('madang_1_x', err)
        self.madang.refuses, self.madang.end = None, {'end': 'broken', 'reason': '수가 다릅니다'}
        code, _, err = self.run_it()
        self.assertEqual(code, 1)
        self.assertIn('수가 다릅니다', err)

    def test_start_tls(self):
        code, _, err = self.run_it(change=lambda text: text.replace(self.ldap.url(), self.ldap.url('ldap')))
        self.assertEqual(code, 0, err)

    def test_a_certificate_of_somebody_else(self):
        for scheme in ('ldaps', 'ldap'):
            for change in (lambda text: text.replace('ca.pem', 'stranger.pem'), lambda text: text.replace('ca_file = ca.pem\n', ''),
                           # It is for `localhost` only.
                           lambda text: text.replace('localhost', '127.0.0.1')):
                code, _, err = self.run_it(change=lambda text: change(text.replace(self.ldap.url(), self.ldap.url(scheme))))
                self.assertEqual(code, 1)
                self.assertIn('인증서', err)
        self.assertEqual(self.madang.heard, [])

    def test_a_wrong_password(self):
        path = self.ldap.write_settings()
        (path.parent / 'password').write_text('wrong')
        err = io.StringIO()
        with contextlib.redirect_stderr(err):
            self.assertEqual(main(['--config', str(path)]), 1)
        self.assertIn('비밀번호가 맞지 않습니다', err.getvalue())
        self.assertNotIn('wrong', err.getvalue())
        with Ldap(self.ldap.url(), self.folder / 'ca.pem') as ldap, self.assertRaisesRegex(Failure, '비었습니다'):
            ldap.log_in(READER, '')

    def test_the_next_server_is_asked(self):
        nobody = f'ldaps://localhost:{ldap_server.free_port()}'
        code, _, err = self.run_it(change=lambda text: text.replace(f'url = {self.ldap.url()}', f'url =\n  {nobody}\n  {self.ldap.url()}'))
        self.assertEqual(code, 0, err)
        self.assertIn('다음 서버', err)

    def test_every_kind_of_filter_is_understood_by_the_server(self):
        with Ldap(self.ldap.url(), self.folder / 'ca.pem') as ldap:
            ldap.log_in(READER, SECRET)
            for text, count in (
                    ('(uid=kim)', 1), ('(cn=김모의)', 1), ('(cn=\\ea\\b9\\80모의)', 1), ('(cn=김*)', 1), ('(cn=*모*)', 3), ('(&(uid=k*m)(!(uid=lee)))', 1),
                    ('(|(uid=kim)(uid=lee))', 2), ('(&(uid=kim)(createTimestamp>=20000101000000Z))', 1),
                    ('(&(uid=kim)(createTimestamp<=20000101000000Z))', 0), ('(uid:caseExactMatch:=kim)', 1), ('(uid:caseExactMatch:=KIM)', 0),
                    (f'(entryUUID={USERS})', 1), ('(manager=*)', 2)):
                with self.subTest(text):
                    self.assertEqual(len(ldap.search(ROOT, text, ['uid'])), count)
            one = ldap.search(f'uid=kim,ou=people,{ROOT}', '(objectClass=*)', ['cn'], whole=False)
            self.assertEqual([entry.values['cn'] for entry in one], [['김모의'.encode()]])
            with self.assertRaisesRegex(Failure, 'LDAP 32'):
                ldap.search(f'ou=nowhere,{ROOT}', '(uid=*)', ['uid'])

    def test_more_than_the_server_gives(self):
        with Ldap(self.ldap.url(), self.folder / 'ca.pem') as ldap:
            ldap.log_in(READER, SECRET)
            self.assertEqual(len(ldap.search(ROOT, '(uid=*)', ['uid'], page=100)), 1104)

    def test_a_line_that_breaks_sends_nothing(self):
        """In the middle of the answer."""
        broken = Cutter(self.ldap.safe, 20_000)
        self.addCleanup(broken.close)
        code, _, err = self.run_it(change=lambda text: text.replace(str(self.ldap.safe), str(broken.port)))
        self.assertEqual(code, 1)
        self.assertIn('끊겼습니다', err)
        self.assertEqual([path for path, _, _ in self.madang.heard], ['begin'])

    def test_a_server_that_is_gone(self):
        with self.assertRaises(Unreachable):
            Ldap(f'ldaps://localhost:{ldap_server.free_port()}')
        with self.assertRaises(Failure):
            settings.read(self.folder / 'nothing.ini')


class Cutter:
    """Passes everything on until so many bytes have come back, and then hangs up."""

    def __init__(self, port, most):
        self.to, self.most = port, most
        self.listener = socket.create_server(('127.0.0.1', 0))
        self.port = self.listener.getsockname()[1]
        threading.Thread(target=self.serve, daemon=True).start()

    def serve(self):
        try:
            near, _ = self.listener.accept()
        except OSError:
            return
        far = socket.create_connection(('127.0.0.1', self.to))
        threading.Thread(target=ldap_server.pass_on, args=(near, far), daemon=True).start()
        ldap_server.pass_on(far, near, self.most)

    def close(self):
        self.listener.close()


if __name__ == '__main__':
    unittest.main()
