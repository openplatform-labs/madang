import contextlib
import io
import runpy
import tempfile
import unittest
from datetime import datetime, timezone
from pathlib import Path
from unittest.mock import Mock, patch
from urllib.parse import parse_qs, urlsplit

from madang_chat import Failure, settings
from madang_chat.cli import main
from madang_chat.common import endpoint, named, secret
from madang_chat.http import Http, Madang, NoReply, Rejected, Reply
from madang_chat.journal import locked
from madang_chat.relay import Relay
from madang_chat.slack import Slack

NOW = 1_900_000_000
WHICH = (7, 'paperstar', 1)
OFFICE = 'https://office.example.com'


def stamp(when):
    return datetime.fromtimestamp(when, timezone.utc).isoformat()


def notice(**changes):
    return dict({**named(WHICH), 'kind': 'notice', 'to': 'U0123',
                 'subject': '견적 S00007 & <별>', 'location': 'quote/7',
                 'body': '보내지 않을 글', 'reply': 'reply-paperstar', 'until': stamp(NOW + 300)}, **changes)


def roster(members, cursor=''):
    return Reply(200, {'ok': True, 'members': members, 'response_metadata': {'next_cursor': cursor}})


class Setup(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.root = Path(folder.name)
        self.config = self.root / 'test.ini'
        self.config.write_text(Path('madang-chat.ini.example').read_text(), encoding='utf-8')
        self.wanted = settings.read(self.config)


class SlackCases(Setup):
    def setUp(self):
        super().setUp()
        self.http = Mock()
        self.sleep = Mock()
        self.now = NOW
        self.slack = Slack(self.wanted, 'slack-paperstar', http=self.http,
                           clock=lambda: self.now, sleep=self.sleep)

    def test_all_pages_and_all_rooms_on_every_send(self):
        pages = [roster(['U1000'], '별/+=&'), roster(['U0123']), roster(['U0999'])]
        self.http.request.side_effect = [*pages, Reply(200, {'ok': True}), *pages, Reply(200, {'ok': True})]
        self.assertEqual(self.slack.deliver(notice()), 'sent')
        self.assertEqual(self.slack.deliver(notice()), 'sent')
        calls = [call.args for call in self.http.request.call_args_list]
        self.assertEqual(calls[:4], calls[4:])
        for request, room in zip(calls, ['C001', 'C001', 'C002']):
            self.assertEqual(parse_qs(urlsplit(request[1]).query)['channel'], [room])
        self.assertEqual(parse_qs(urlsplit(calls[1][1]).query)['cursor'], ['별/+=&'])
        self.assertEqual(calls[3][3], {'channel': 'U0123', 'text': '견적 S00007 &amp; &lt;별&gt;\n' + OFFICE + '/#/quote/7',
                                       'mrkdwn': False, 'unfurl_links': False, 'unfurl_media': False})

    def test_found_person_cannot_bypass_a_broken_page_or_room(self):
        for replies in (
            [roster(['U0123'], 'next'), NoReply()],
            [roster(['U0123']), Reply(200, {'ok': False, 'error': 'not_in_channel'})],
            [roster(['U0123']), Reply(200, {'ok': True, 'members': []})],
            [roster(['U0123'], 'loop'), roster([], 'loop')],
        ):
            with self.subTest(replies=replies):
                self.http.reset_mock()
                self.http.request.side_effect = replies
                self.assertEqual(self.slack.deliver(notice()), 'roster')
                self.assertTrue(all(call.args[0] == 'GET' for call in self.http.request.call_args_list))

    def test_person_in_second_room_and_person_now_absent(self):
        self.http.request.side_effect = [roster([]), roster(['U0123']), Reply(200, {'ok': True}),
                                         roster([]), roster([])]
        self.assertEqual(self.slack.deliver(notice()), 'sent')
        self.assertEqual(self.slack.deliver(notice()), 'absent')
        self.assertEqual(self.http.request.call_count, 5)

    def test_refuses_wrong_kind_channel_ids_and_expired_notice(self):
        for row, result in [
            (notice(kind='letter'), 'wrong_kind'),
            (notice(to='C001'), 'bad_notice'),
            (notice(until=stamp(NOW)), 'expired'),
            (notice(location='a\nb'), 'bad_notice'),
        ]:
            self.assertEqual(self.slack.deliver(row), result)
        self.http.request.assert_not_called()

    def test_expired_after_roster(self):
        def page(_method, path, *_args, **_kwargs):
            if 'C002' in path:
                self.now = NOW + 300
            return roster(['U0123'])
        self.http.request.side_effect = page
        self.assertEqual(self.slack.deliver(notice()), 'expired')
        self.assertEqual(self.http.request.call_count, 2)

    def test_ambiguous_and_explicit_post_replies(self):
        for response, result in [
            (NoReply(), 'unknown'), (Reply(503), 'unknown'), (Reply(200), 'unknown'),
            (Reply(302), 'unknown'), (Reply(200, {'ok': False, 'error': 'invalid_auth'}), 'refused'),
            (Reply(200, {'ok': False, 'error': 'user_not_found'}), 'bad_target'),
            (Reply(200, {'ok': False, 'error': 'msg_too_long'}), 'too_long'),
        ]:
            with self.subTest(result=result, response=response):
                self.http.request.side_effect = [roster(['U0123']), roster([]), response]
                self.assertEqual(self.slack.deliver(notice()), result)

    def test_short_post_rate_limit_requires_fresh_rosters(self):
        self.http.request.side_effect = [roster(['U0123']), roster([]), Reply(429, retry_after='1'),
                                         roster([]), roster([])]
        self.assertEqual(self.slack.deliver(notice()), 'absent')
        self.sleep.assert_called_once_with(1)
        self.assertEqual([call.args[0] for call in self.http.request.call_args_list],
                         ['GET', 'GET', 'POST', 'GET', 'GET'])

    def test_short_roster_rate_limit_retries_the_page(self):
        self.http.request.side_effect = [Reply(429, retry_after='1'), roster([]),
                                         roster(['U0123']), Reply(200, {'ok': True})]
        self.assertEqual(self.slack.deliver(notice()), 'sent')
        self.sleep.assert_called_once_with(1)
        calls = self.http.request.call_args_list
        self.assertEqual(calls[0], calls[1])

    def test_long_or_unusable_post_rate_limit_does_not_wait(self):
        for retry in ('4', '900000', None, 'tomorrow'):
            self.http.request.side_effect = [roster(['U0123']), roster([]), Reply(429, retry_after=retry)]
            self.assertEqual(self.slack.deliver(notice()), 'rate')
        self.sleep.assert_not_called()

    def test_http_auth_failure_does_not_send_the_notice(self):
        self.http.request.side_effect = [roster(['U0123']), Reply(401)]
        self.assertEqual(self.slack.deliver(notice()), 'roster_auth')
        self.assertTrue(all(call.args[0] == 'GET' for call in self.http.request.call_args_list))


class RelayCases(Setup):
    def setUp(self):
        super().setUp()
        self.madang, self.slack = Mock(), Mock()
        self.slack.deliver.return_value = 'sent'
        capture = contextlib.redirect_stdout(io.StringIO())
        capture.__enter__()
        self.addCleanup(capture.__exit__, None, None, None)

    def test_batch_is_durable_before_send_and_result_before_done(self):
        second = (8, 'starpaper', 1)
        rows = [notice(), notice(**named(second), kind='letter')]
        with locked(self.wanted.journal) as journal:
            def ask(path, data):
                if path == 'out/take':
                    return {'messages': rows}
                self.assertEqual(journal.pending[(data['no'], data['mark'], data['attempt'])],
                                 'sent' if data['no'] == 7 else 'wrong_kind')
                self.assertIn(b'"result"', self.wanted.journal.read_bytes())
                return {'no': data['no']}

            def send(row):
                self.assertEqual(journal.last(), {'out': named(second), 'in': None})
                self.assertEqual(set(journal.pending), {WHICH, second} if row['no'] == 7 else {second})
                self.assertIn(b'"take"', self.wanted.journal.read_bytes())
                return 'wrong_kind' if row['kind'] != 'notice' else 'sent'
            self.madang.ask.side_effect = ask
            self.slack.deliver.side_effect = send
            Relay(journal, self.madang, self.slack).run()
            self.assertEqual(journal.sent, {WHICH[:2]})
        calls = [call.args for call in self.madang.ask.call_args_list]
        self.assertEqual(calls[0], ('out/take', {'last': {'out': None, 'in': None}}))
        self.assertEqual(calls[1][1]['last'], {'out': named(second), 'in': None})
        self.assertTrue(calls[2][1]['final'])
        raw = self.wanted.journal.read_bytes()
        for private in (b'U0123', b'S00007', b'reply-paperstar', '보내지 않을 글'.encode()):
            self.assertNotIn(private, raw)

    def test_lost_done_replays_the_exact_report_once_without_sending(self):
        self.madang.ask.side_effect = [{'messages': [notice()]}, NoReply(), {'no': 7}, {'messages': []}]
        with locked(self.wanted.journal) as journal, self.assertRaises(NoReply):
            Relay(journal, self.madang, self.slack).run()
        with locked(self.wanted.journal) as journal:
            Relay(journal, self.madang, self.slack).run()
            self.assertEqual(journal.pending, {})
        calls = self.madang.ask.call_args_list
        self.assertEqual(calls[1], calls[2])
        self.slack.deliver.assert_called_once()

    def test_interrupted_take_reports_unsure_and_stopped_touches_no_slack(self):
        with locked(self.wanted.journal) as journal:
            journal.append(['take', [named(WHICH)]])
        self.madang.ask.side_effect = [Rejected(409, stopped=True)]
        with locked(self.wanted.journal) as journal, self.assertRaises(Rejected):
            Relay(journal, self.madang, self.slack).run()
        self.assertEqual(self.madang.ask.call_args.args[1]['end'], 'unsure')
        self.slack.deliver.assert_not_called()

    def test_definite_item_conflict_continues_but_auth_stops(self):
        self.madang.ask.side_effect = [{'messages': [notice(), notice(no=8)]},
                                       Rejected(409), Rejected(401)]
        with locked(self.wanted.journal) as journal, self.assertRaises(Rejected):
            Relay(journal, self.madang, self.slack).run()
            self.assertEqual(journal.pending, {(8, 'paperstar', 1): 'sent'})

    def test_compare_batches_preserves_last_and_does_not_send(self):
        self.madang.ask.side_effect = [{'missing': 3}, {'missing': 1}]
        with locked(self.wanted.journal) as journal:
            journal.append(['take', [named(WHICH)]])
            journal.sent = {(i, 'paperstar') for i in range(1, 1002)}
            self.assertEqual(Relay(journal, self.madang, self.slack).compare(), (1001, 4))
            self.assertEqual(journal.last(), {'out': named(WHICH), 'in': None})
            self.assertEqual(journal.pending, {})
        self.assertEqual([len(call.args[1]['sent']) for call in self.madang.ask.call_args_list], [1000, 1])
        self.slack.deliver.assert_not_called()

    def test_refused_compare_keeps_pending(self):
        self.madang.ask.side_effect = Rejected(422)
        with locked(self.wanted.journal) as journal:
            journal.append(['take', [named(WHICH)]])
            with self.assertRaises(Rejected):
                Relay(journal, self.madang, self.slack).compare()
            self.assertEqual(journal.pending, {WHICH: None})

    def test_provider_http_auth_failure_is_reported_and_stops(self):
        self.slack.deliver.return_value = 'roster_auth'
        self.madang.ask.side_effect = [{'messages': [notice(), notice(no=8)]}, {'no': 7}]
        with locked(self.wanted.journal) as journal, self.assertRaises(Failure):
            Relay(journal, self.madang, self.slack).run()
        body = self.madang.ask.call_args.args[1]
        self.assertEqual(body['end'], 'failed')
        self.assertNotIn('final', body)
        self.slack.deliver.assert_called_once()


class Safety(Setup):
    def test_launcher_rejects_old_python_before_handling_arguments(self):
        output = io.StringIO()
        with patch('sys.version_info', (3, 10)), contextlib.redirect_stderr(output), self.assertRaises(SystemExit) as exit_:
            runpy.run_path('./madang-chat', run_name='__main__')
        self.assertNotEqual(exit_.exception.code, 0)
        self.assertEqual(output.getvalue(), 'madang-chat에는 Python 3.11 이상이 필요합니다.\n')

    def test_each_torn_journal_boundary_can_reopen(self):
        path = self.root / 'full'
        rows = [['take', [named(WHICH)]], ['result', named(WHICH), 'sent'], ['ack', named(WHICH)]]
        with locked(path) as journal:
            for row in rows:
                journal.append(row)
        raw = path.read_bytes()
        path.chmod(0o600)
        for length in range(len(raw) + 1):
            path.write_bytes(raw[:length])
            complete = raw[:length].count(b'\n')
            with locked(path) as journal:
                self.assertEqual(journal.last()['out'], named(WHICH) if complete else None)
                self.assertEqual(journal.sent, {WHICH[:2]} if complete >= 2 else set())
                self.assertEqual(bool(journal.pending), complete in (1, 2))

    def test_corrupt_complete_journal_and_overlap_stop(self):
        path = self.wanted.journal
        with locked(path), self.assertRaises(Failure), locked(path):
            pass
        path.write_bytes(b'[]\n')
        with self.assertRaises(Failure), locked(path):
            pass

    def test_private_regular_files_and_safe_cli_errors(self):
        token = self.wanted.madang_token
        token.write_text('secret-paperstar\n')
        token.chmod(0o600)
        self.assertEqual(secret(token), 'secret-paperstar')
        alias = self.root / 'alias'
        alias.symlink_to(token)
        with self.assertRaises(Failure):
            secret(alias)
        token.chmod(0o644)
        errors = io.StringIO()
        with contextlib.redirect_stderr(errors), patch('madang_chat.cli.Madang') as api:
            self.assertEqual(main(['--config', str(self.config)]), 1)
            api.assert_not_called()
        self.assertNotRegex(errors.getvalue(), 'secret-paperstar|Traceback')

    def test_url_policy(self):
        endpoint('http://[::1]:1234/api/')
        endpoint(OFFICE)
        for url in ['http://chat.example.com', 'http://127.0.0.2', 'http://[::1]bad/api/',
                    'http://localhost@chat.example.com', 'https://chat.example.com/#bad']:
            with self.subTest(url=url), self.assertRaises(ValueError):
                endpoint(url)

    def test_rejects_private_mode_with_an_extended_acl(self):
        token = self.wanted.madang_token
        token.write_text('secret-paperstar')
        token.chmod(0o600)
        with patch('madang_chat.common.has_extended_acl', return_value=True), self.assertRaises(Failure):
            secret(token)

    def test_unreadable_conflict_stops(self):
        api = Madang(self.wanted.madang, 'token-paperstar', None, 5)
        with patch.object(api.http, 'request', return_value=Reply(409)):
            with self.assertRaises(Failure):
                api.ask('out/done', {})
        with patch.object(api.http, 'request', return_value=Reply(409, {'stopped': True})):
            with self.assertRaises(Rejected) as error:
                api.ask('out/done', {})
            self.assertTrue(error.exception.stopped)

    def test_http_response_size_and_truncated_length(self):
        http = Http(self.wanted.madang)
        for length, raw in [(9, b'{"ok":1}'), (20, b'{"ok":1}'), (None, b' ' * 20)]:
            with patch('madang_chat.http.http.client.HTTPConnection') as line:
                answer = line.return_value.getresponse.return_value
                answer.status, answer.length, answer.read.return_value = 200, length, raw
                self.assertIsNone(http.request('GET', '/', {}, timeout=1, limit=10).data)
                if length is not None and length > 10:
                    answer.read.assert_not_called()


if __name__ == '__main__':
    unittest.main()
