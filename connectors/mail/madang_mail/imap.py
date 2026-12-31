"""Read by UID and with PEEK. Move by UID so a failed command never expunges other mail."""

import imaplib
import re
from contextlib import contextmanager

from . import Failure
from .settings import trust


def quoted(text):
    return '"' + text.replace('\\', '\\\\').replace('"', '\\"') + '"'


@contextmanager
def open_mailbox(settings, password, read_only):
    server = None
    try:
        server = imaplib.IMAP4_SSL(settings.imap.hostname, settings.imap.port or 993,
                                  ssl_context=trust(settings.imap_ca), timeout=settings.timeout)
        # imaplib quotes the password but expects the user to be quoted by the caller.
        server.sock.settimeout(settings.timeout)
        checked(server.login(quoted(settings.imap_user), password))
        if not read_only:
            _, features = checked(server.capability())
            if b'MOVE' not in b' '.join(features).upper().split():
                raise Failure('IMAP 서버에 UID MOVE가 필요합니다.')
        checked(server.select(quoted(settings.inbox), readonly=read_only))
        yield Mailbox(server)
    except (OSError, imaplib.IMAP4.error):
        raise Failure('IMAP에 연결하거나 메일함을 처리하지 못했습니다.') from None
    finally:
        if server is not None:
            # CLOSE would expunge messages already marked by someone else.
            try:
                server.logout()
            except (OSError, imaplib.IMAP4.error):
                pass


def checked(reply):
    status, data = reply
    if status != 'OK':
        raise Failure('IMAP이 명령을 거절했습니다.')
    return reply


class Mailbox:
    def __init__(self, server):
        self.server = server

    def uids(self, limit):
        _, found = checked(self.server.uid('SEARCH', None, 'UNDELETED'))
        uids = (found[0] or b'').split()
        if any(not uid.isdigit() or len(uid) > 10 for uid in uids):
            raise Failure('IMAP이 메일 번호를 돌려주지 않았습니다.')
        return uids[:limit]

    def read(self, uid, limit):
        """None means expunged elsewhere. False means the size limit was reached."""
        _, found = checked(self.server.uid('FETCH', uid, '(UID RFC822.SIZE)'))
        if found == [None]:
            return None
        size = None
        for part in found:
            if not isinstance(part, bytes):
                continue
            match = re.search(rb'\bRFC822\.SIZE (\d+)\b', part)
            if match and has_uid(part, uid):
                size = int(match[1])
                break
        if size is None:
            raise Failure('IMAP이 메일 크기를 돌려주지 않았습니다.')
        if size > limit:
            return False
        _, found = checked(self.server.uid('FETCH', uid, f'(UID BODY.PEEK[]<0.{limit + 1}>)'))
        entries = [item for item in found if isinstance(item, tuple)]
        if not entries and found == [None]:
            return None
        # A server may put UID before or after the literal.
        if len(entries) != 1 or not has_uid(entries[0][0] + b' ' + b' '.join(
                item for item in found if isinstance(item, bytes)), uid):
            raise Failure('IMAP이 요청한 메일을 돌려주지 않았습니다.')
        raw = entries[0][1]
        if len(raw) > limit:
            return False
        if len(raw) != size:
            raise Failure('IMAP에서 메일 전체를 읽지 못했습니다.')
        return raw

    def move(self, uid, folder):
        checked(self.server.uid('MOVE', uid, quoted(folder)))


def has_uid(metadata, uid):
    return bool(re.search(rb'\bUID ' + uid + rb'\b', metadata))
