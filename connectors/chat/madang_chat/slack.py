"""Read every configured roster afresh before writing to one Slack user."""

import html
import re
import time
import unicodedata
from urllib.parse import urlencode

from .common import deadline
from .http import Expired, Http, NoReply

PERSON = re.compile(r'[UW][A-Z0-9]{1,127}')


class UnreadableRoster(Exception):
    pass


class RosterAuth(UnreadableRoster):
    pass


class Slack:
    def __init__(self, settings, token, *, http=None, clock=time.time, sleep=time.sleep):
        self.http = http if http is not None else Http(settings.slack, settings.slack_ca)
        self.base = settings.slack.path.rstrip('/') or '/api'
        self.settings = settings
        self.headers = {'Authorization': 'Bearer ' + token}
        self.clock = clock
        self.sleep = sleep

    def wait(self, reply, until):
        value = (reply.retry_after or '').strip()
        if not re.fullmatch(r'[0-9]{1,10}', value):
            return False
        seconds = int(value)
        pause = max(1, seconds)
        if seconds > self.settings.retry_after_limit or self.clock() + pause >= until:
            return False
        self.sleep(pause)
        return self.clock() < until

    def request(self, method, path, until, body=None):
        if self.clock() >= until:
            raise Expired()
        headers = self.headers if body is None else {
            **self.headers, 'Content-Type': 'application/json; charset=utf-8',
        }
        return self.http.request(method, self.base + '/' + path, headers, body,
                                 timeout=self.settings.timeout, cutoff=until)

    def roster_page(self, room, cursor, until):
        values = {'channel': room, 'limit': 200}
        if cursor:
            values['cursor'] = cursor
        try:
            path = 'conversations.members?' + urlencode(values)
        except UnicodeError:
            raise UnreadableRoster() from None
        reply = self.request('GET', path, until)
        while reply.status == 429 and self.wait(reply, until):
            reply = self.request('GET', path, until)
        if reply.status in (401, 403):
            raise RosterAuth()
        data = reply.data
        if reply.status != 200 or not isinstance(data, dict) or data.get('ok') is not True:
            raise UnreadableRoster()
        members, metadata = data.get('members'), data.get('response_metadata')
        cursor = metadata.get('next_cursor') if isinstance(metadata, dict) else None
        if (not isinstance(members, list) or not all(isinstance(item, str) for item in members)
                or not isinstance(cursor, str) or len(cursor) > 4096):
            raise UnreadableRoster()
        return members, cursor

    def eligible(self, to, until):
        found = False
        for room in self.settings.rooms:
            cursor, seen = '', set()
            while True:
                members, cursor = self.roster_page(room, cursor, until)
                found = found or to in members
                if not cursor:
                    break
                if cursor in seen:
                    raise UnreadableRoster()
                seen.add(cursor)
        return found

    def deliver(self, row):
        if row.get('kind') != 'notice':
            return 'wrong_kind'
        to, subject, location = (row.get(key) for key in ('to', 'subject', 'location'))
        if (not isinstance(to, str) or not PERSON.fullmatch(to)
                or not isinstance(subject, str) or not isinstance(location, str)
                or not location.lstrip('/') or any(char.isspace() for char in location)
                or any(unicodedata.category(char) in ('Cc', 'Cs') for char in subject + location)):
            return 'bad_notice'
        try:
            until = deadline(row.get('until'))
        except (ValueError, OverflowError, OSError):
            return 'bad_notice'
        link = self.settings.office + '/#/' + location.lstrip('/')
        text = subject + '\n' + link if subject else link
        body = {'channel': to, 'text': html.escape(text, quote=False), 'mrkdwn': False,
                'unfurl_links': False, 'unfurl_media': False}
        # An HTTP 429 is an explicit refusal. Retrying after a wait requires new rosters.
        while True:
            if self.clock() >= until:
                return 'expired'
            try:
                found = self.eligible(to, until)
            except RosterAuth:
                return 'roster_auth'
            except (NoReply, UnreadableRoster):
                return 'roster'
            if self.clock() >= until:
                return 'expired'
            if not found:
                return 'absent'
            try:
                reply = self.request('POST', 'chat.postMessage', until, body)
            except Expired:
                return 'expired'
            except NoReply:
                return 'unknown'
            if reply.status != 429:
                return post_result(reply)
            if not self.wait(reply, until):
                return 'rate'


def post_result(reply):
    if reply.status in (401, 403):
        return 'post_auth'
    if 400 <= reply.status < 500:
        return 'refused'
    data = reply.data
    if reply.status != 200 or not isinstance(data, dict):
        return 'unknown'
    if data.get('ok') is True:
        return 'sent'
    if data.get('ok') is False:
        error = data.get('error')
        if error in ('channel_not_found', 'user_not_found', 'is_archived'):
            return 'bad_target'
        if error == 'msg_too_long':
            return 'too_long'
        if error == 'ratelimited':
            return 'rate'
        return 'refused'
    return 'unknown'
