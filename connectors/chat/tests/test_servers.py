"""Run these cases only where loopback sockets can be opened."""

import os
import subprocess
import sys
import tempfile
import threading
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path
from urllib.parse import parse_qs, urlsplit

from .server import server


def notice():
    return {'no': 7, 'mark': 'paperstar', 'attempt': 1, 'kind': 'notice',
            'to': 'U0123', 'subject': '견적 S00007', 'location': 'quote/7',
            'until': (datetime.now(timezone.utc) + timedelta(minutes=5)).isoformat()}


class Servers(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.config = self.root / 'config.ini'
        for name, value in [('token', 'madang-paperstar'), ('slack-token', 'slack-paperstar')]:
            path = self.root / name
            path.write_text(value)
            path.chmod(0o600)
        self.command = [sys.executable, './madang-chat', '--config', str(self.config)]

    def configure(self, madang, slack):
        text = Path('madang-chat.ini.example').read_text(encoding='utf-8')
        text = text.replace('http://127.0.0.1:8780/', madang).replace('https://chat.example.com', slack)
        self.config.write_text(text, encoding='utf-8')

    def sync(self, *args, **kwargs):
        return subprocess.run(self.command + list(args), capture_output=True, text=True, timeout=12, **kwargs)

    def test_post_disconnect_and_lost_done_are_never_reposted(self):
        reports, posts, requests = [], [], []

        def api(req, body):
            requests.append((req.path, body, req.headers.get('Authorization'), req.headers.get('X-Madang')))
            if req.path.endswith('/take'):
                req.reply(200, {'messages': [notice()] if len(requests) == 1 else []})
            else:
                reports.append(body)
                if len(reports) > 1:
                    req.reply(200, {'no': 7})

        def slack(req, body):
            if req.command == 'GET':
                req.reply(200, {'ok': True, 'members': ['U0123'], 'response_metadata': {'next_cursor': ''}})
            else:
                posts.append((body, req.headers.get('Authorization')))

        with server(api) as a, server(slack) as s:
            self.configure(a, s)
            first, second = self.sync(), self.sync()
        self.assertEqual(first.returncode, 1)
        self.assertEqual(second.returncode, 0, second.stderr)
        self.assertEqual(len(posts), 1)
        self.assertEqual(posts[0][0]['channel'], 'U0123')
        self.assertEqual(posts[0][1], 'Bearer slack-paperstar')
        self.assertEqual(len(reports), 2)
        self.assertEqual(reports[0], reports[1])
        self.assertEqual(reports[0]['end'], 'unsure')
        self.assertTrue(all(auth == 'Bearer madang-paperstar' and header == '1' for _, _, auth, header in requests))

    def test_pagination_and_room_removal_after_take(self):
        roster_calls, reports = [], []
        current_members = ['U0123']

        def api(req, body):
            if req.path.endswith('/take'):
                req.reply(200, {'messages': [notice()]})
            else:
                reports.append(body)
                req.reply(200, {'no': body['no']})

        def slack(req, body):
            query = parse_qs(urlsplit(req.path).query)
            roster_calls.append((req.command, query))
            first = query.get('channel') == ['C001'] and 'cursor' not in query
            current_members.clear()
            req.reply(200, {'ok': True, 'members': current_members,
                           'response_metadata': {'next_cursor': 'page-two' if first else ''}})

        with server(api) as a, server(slack) as s:
            self.configure(a, s)
            run = self.sync()
        self.assertEqual(run.returncode, 0, run.stderr)
        self.assertEqual([row[0] for row in roster_calls], ['GET', 'GET', 'GET'])
        self.assertEqual(roster_calls[1][1]['cursor'], ['page-two'])
        self.assertEqual(reports[0]['end'], 'failed')
        self.assertTrue(reports[0]['final'])

    def test_redirect_is_not_followed_and_proxy_environment_is_ignored(self):
        leaked = []

        def sink(req, body):
            leaked.append(req.path)
            req.reply(200, {'messages': []})

        with server(sink) as other:
            def api(req, body):
                req.reply(302, {}, Location=other + '/redirected')

            with server(api) as a:
                self.configure(a, other)
                keys = ('http_proxy', 'https_proxy', 'HTTP_PROXY', 'HTTPS_PROXY', 'ALL_PROXY')
                env = dict(os.environ, **dict.fromkeys(keys, other), no_proxy='', NO_PROXY='')
                result = self.sync(env=env)
        self.assertEqual(result.returncode, 1)
        self.assertIn('302', result.stderr)
        self.assertEqual(leaked, [])

    def test_overlap_and_stopped_exit_without_chat_request(self):
        entered, release = threading.Event(), threading.Event()
        chat_calls = []

        def api(req, body):
            entered.set()
            release.wait(5)
            req.reply(409, {'stopped': True, 'error': 'private-paperstar'})

        def slack(req, body):
            chat_calls.append(req.path)
            req.reply(200, {'ok': True})

        with server(api) as a, server(slack) as s:
            self.configure(a, s)
            with subprocess.Popen(self.command, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True) as first:
                try:
                    self.assertTrue(entered.wait(5))
                    second = self.sync()
                finally:
                    release.set()
                    _, error = first.communicate(timeout=8)
        self.assertEqual(first.returncode, 1)
        self.assertIn('멈췄습니다', error)
        self.assertNotIn('private-paperstar', error)
        self.assertEqual(second.returncode, 1)
        self.assertIn('이미 실행 중', second.stderr)
        self.assertEqual(chat_calls, [])

    def test_killed_after_slack_accepts_recovers_as_unsure(self):
        accepted, release = threading.Event(), threading.Event()
        takes, reports, posts = [], [], []

        def api(req, body):
            if req.path.endswith('/take'):
                takes.append(body)
                req.reply(200, {'messages': [notice()] if len(takes) == 1 else []})
            else:
                reports.append(body)
                req.reply(200, {'no': body['no']})

        def slack(req, body):
            if req.command == 'GET':
                req.reply(200, {'ok': True, 'members': ['U0123'], 'response_metadata': {'next_cursor': ''}})
            else:
                posts.append(body)
                accepted.set()
                release.wait(5)
                req.reply(200, {'ok': True})

        with server(api) as a, server(slack) as s:
            self.configure(a, s)
            with subprocess.Popen(self.command, stdout=subprocess.PIPE, stderr=subprocess.PIPE) as first:
                try:
                    self.assertTrue(accepted.wait(5))
                    first.kill()
                finally:
                    release.set()
                    first.communicate(timeout=8)
            result = self.sync()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(len(posts), 1)
        self.assertEqual(len(reports), 1)
        self.assertEqual(reports[0]['end'], 'unsure')
