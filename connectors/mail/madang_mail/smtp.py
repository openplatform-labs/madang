"""A final SMTP DATA reply is the only proof of delivery to the server."""

import re
import smtplib
import time
import unicodedata
from datetime import datetime, timezone
from email import policy
from email.message import EmailMessage
from email.utils import formatdate

from .journal import identity
from .message import reply_address
from .settings import address, trust


def prepared(parcel, mailbox):
    no, mark, attempt = identity(parcel)
    reply = reply_address(mailbox, parcel['reply'])
    recipient = address(parcel['to'])
    subject, body = parcel['subject'], parcel['body']
    if not isinstance(body, str) or not isinstance(subject, str) or any(
            unicodedata.category(char) in ('Cc', 'Cs') for char in subject):
        raise ValueError('message')
    stamp = parcel['until']
    until = datetime.fromisoformat(stamp[:-1] + '+00:00' if stamp.endswith('Z') else stamp)
    if until.tzinfo is None or until.utcoffset() != timezone.utc.utcoffset(None):
        raise ValueError('until')
    message = EmailMessage(policy=policy.SMTP)
    message['From'] = mailbox
    message['Reply-To'] = reply
    message['To'] = recipient
    message['Subject'] = subject
    message['Date'] = formatdate(usegmt=True)
    message['Message-ID'] = f'<{no}.{mark}.{attempt}@{mailbox.split("@")[1]}>'
    message.set_content(body, cte='quoted-printable')
    wire = re.sub(rb'(?m)^\.', b'..', message.as_bytes())
    return reply, recipient, wire, until.timestamp()


def no_checkpoint(_stage):
    pass


def deliver(parcel, settings, password, clock=time.time, hook=no_checkpoint):
    try:
        reply, recipient, wire, until = prepared(parcel, settings.mailbox)
        if clock() >= until:
            return 'failed', '기한 지남'
    except (KeyError, TypeError, ValueError, AttributeError, OverflowError, OSError):
        return 'failed', '편지 형식 오류'

    server = None
    final_started = False
    try:
        url, timeout = settings.smtp, settings.timeout
        tls = trust(settings.smtp_ca)
        wait = min(timeout, until - clock())
        if wait <= 0:
            return 'failed', '기한 지남'
        if url.scheme == 'smtps':
            server = smtplib.SMTP_SSL(timeout=wait, context=tls)
        else:
            server = smtplib.SMTP(timeout=wait)
        # connect() on an empty instance does not set the SNI name.
        server._host = url.hostname
        hook('before_smtp_connect')
        code, _ = server.connect(url.hostname, url.port or (465 if url.scheme == 'smtps' else 587))
        hook('after_smtp_connect')
        if code != 220:
            return 'failed', 'SMTP 접속 거절'
        if url.scheme == 'smtp':
            hook('before_smtp_tls')
            server.starttls(context=tls)
            hook('after_smtp_tls')
        server.ehlo_or_helo_if_needed()
        if settings.smtp_user:
            hook('before_smtp_login')
            server.login(settings.smtp_user, password)
            hook('after_smtp_login')
        hook('before_smtp_mail')
        code, _ = server.mail(reply)
        hook('after_smtp_mail')
        if code != 250:
            return 'failed', 'SMTP 보낸 주소 거절'
        hook('before_smtp_rcpt')
        code, _ = server.rcpt(recipient)
        hook('after_smtp_rcpt')
        if code not in (250, 251, 252):
            return 'failed', 'SMTP 받는 주소 거절'
        if clock() >= until:
            return 'failed', '기한 지남'
        hook('before_smtp_data')
        code, _ = server.docmd('DATA')
        hook('after_smtp_data')
        if code != 354:
            return 'failed', 'SMTP DATA 거절'
        hook('before_smtp_body')
        server.send(wire)
        hook('after_smtp_body')
        wait = min(timeout, until - clock())
        if wait <= 0:
            return 'failed', '기한 지남'
        server.sock.settimeout(wait)
        # sendall() may raise after the bytes have left the process. From here on
        # only a positive or negative SMTP reply can settle the result.
        final_started = True
        hook('before_smtp_dot')
        server.send(b'.\r\n')
        hook('after_smtp_dot')
        hook('before_smtp_reply')
        code, _ = server.getreply()
        hook('after_smtp_reply')
        if code == 250:
            return 'sent', ''
        if 400 <= code < 600:
            return 'failed', 'SMTP 본문 거절'
        return 'unsure', 'SMTP 마지막 응답 불명'
    except (OSError, ValueError):
        if final_started:
            return 'unsure', 'SMTP 마지막 응답 없음'
        return 'failed', 'SMTP 전송 중단'
    finally:
        if server is not None:
            try:
                server.close()
            except OSError:
                pass
