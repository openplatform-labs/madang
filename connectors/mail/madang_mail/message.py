"""Turn message bytes into deterministic parts or a reason to review."""

import hashlib
import re
import unicodedata
from dataclasses import dataclass
from email import errors, policy
from email.parser import BytesParser
from html.parser import HTMLParser

from .settings import DOMAIN, LOCAL, address

REPLY = re.compile(r'[a-z0-9]{32}')
MESSAGE_ID = re.compile(rf'<{LOCAL}@{DOMAIN}>')
RECIPIENTS = ('delivered-to', 'x-original-to', 'to', 'cc')
MAX_BODY = 16000
TRUNCATED = '[본문이 잘렸습니다.]'
REDACTED = '[답장 주소 생략]'
CHARSETS = ('utf-8', 'cp949')
VOID = set('area base br col embed hr img input link meta param source track wbr'.split())
BLOCKS = set('address article aside blockquote dd div dl dt footer h1 h2 h3 h4 h5 h6 header hr li main nav ol p pre section table td th tr ul br'.split())
INVISIBLE = set('head script style template noscript title svg canvas iframe object audio video'.split())
HIDDEN_STYLE = re.compile(r'(?:^|;)\s*(?:display\s*:\s*none|visibility\s*:\s*(?:hidden|collapse)|opacity\s*:\s*0(?:\.0*)?)(?:\s*!important)?\s*(?:;|$)', re.I)


@dataclass
class Incoming:
    task: str
    key: str
    parts: dict


class Review(ValueError):
    """Mail with no safe automatic destination. Reasons are fixed words."""


def digest(*pieces):
    sha = hashlib.sha256()
    for part in pieces:
        sha.update(len(part).to_bytes(8, 'big'))
        sha.update(part)
    return sha.hexdigest()


def clean(text, multiline=False):
    text = text.replace('\r\n', '\n').replace('\r', '\n')
    return ''.join(
        char if char != '\n' or multiline else ' '
        for char in text
        if char == '\n' or unicodedata.category(char) not in ('Cc', 'Cf', 'Cs')
    )


def addresses(header, single=False):
    if header is None or any(not isinstance(defect, errors.UndecodableBytesDefect) for defect in header.defects):
        return []
    if single and (len(header.addresses) != 1 or any(group.display_name is not None for group in header.groups)):
        return []
    found = []
    for item in header.addresses:
        try:
            found.append(address(item.addr_spec))
        except ValueError:
            if single:
                return []
    return found


def recipients(msg):
    # Delivered-To and X-Original-To are not address header types in email.policy.
    for name, raw in msg.raw_items():
        if name.lower() in RECIPIENTS:
            yield from addresses(policy.default.header_factory('To', raw))


def reply_address(mailbox, token):
    if not isinstance(token, str) or not REPLY.fullmatch(token):
        raise ValueError('reply')
    local, domain = mailbox.split('@')
    return f'{local}+{token}@{domain}'


def routing(msg, mailbox, inquiry):
    local, domain = mailbox.lower().split('@')
    pattern = re.compile(r'(?i:' + re.escape(local) + r')\+([a-z0-9]{32})@' + re.escape(domain))
    targets = set(recipients(msg))
    replies = {match[1] for item in targets if (match := pattern.fullmatch(item))}
    if len(replies) > 1:
        raise Review('답장 주소 여럿')
    if replies:
        return 'mail.reply', next(iter(replies))
    if any(item.lower() == inquiry.lower() for item in targets):
        return 'inquiry.mail', None
    raise Review('받는 주소 없음')


# Read only the first Authentication-Results. Quoted strings are single tokens,
# even when they contain semicolons or property-looking text.
AUTH_TOKEN = re.compile(r'\s+|"(?:\\[^\r\n]|[^"\\\r\n])*"|\\[^\r\n]|[();=]|[^\s"\\();=]+')
AUTH_NAME = re.compile(r'[a-z][a-z0-9_.-]*(?:/[0-9]+)?', re.I)


def auth_sections(text):
    sections = [[]]
    depth = 0
    end = 0
    for match in AUTH_TOKEN.finditer(text):
        if match.start() != end:
            return []
        end = match.end()
        word = match[0]
        if word == '(':
            depth += 1
        elif word == ')':
            depth -= 1
            if depth < 0:
                return []
        elif depth == 0:
            if word.startswith('\\'):
                return []
            if word == ';':
                sections.append([])
            elif not word.isspace():
                sections[-1].append(word)
    return sections if end == len(text) and depth == 0 else []


def own_result(msg, received_above):
    """The first result, if our server can have put it there. Each server adds its Received on top, so what lies deeper than
    our own ones was in the message when it came in and may be forged."""
    received = 0
    for name, raw in msg.raw_items():
        name = name.lower()
        if name == 'authentication-results':
            return raw if received == received_above else ''
        received += name == 'received'
    return ''


def verified(msg, sender, authserv, received_above=0):
    if not sender or not authserv:
        return False
    sections = auth_sections(own_result(msg, received_above))
    if not sections:
        return False
    source, *results = sections
    if (not source or source[0].strip('"').lower() != authserv or len(source) > 2
            or (len(source) == 2 and not re.fullmatch(r'[0-9]+', source[1]))):
        return False
    domain = sender.rsplit('@', 1)[1].lower()
    for tokens in results:
        if len(tokens) < 6 or len(tokens) % 3 or tokens[1] != '=' or tokens[2].lower() != 'pass':
            continue
        method = tokens[0].lower().split('/')[0]
        prop = {'dmarc': 'header.from', 'dkim': 'header.d'}.get(method)
        if prop is None or not AUTH_NAME.fullmatch(tokens[0]):
            continue
        properties = {}
        for key, eq, value in zip(tokens[3::3], tokens[4::3], tokens[5::3]):
            key = key.lower()
            if eq != '=' or key in properties or not AUTH_NAME.fullmatch(key):
                break
            properties[key] = value.strip('"').lower()
        else:
            if properties.get(prop) == domain:
                return True
    return False


def automatic(msg):
    auto = any(str(line).split(';')[0].strip().lower() != 'no' for line in msg.get_all('Auto-Submitted', []))
    precedence = any(str(line).strip().lower() in ('bulk', 'list', 'junk', 'auto_reply')
                     for line in msg.get_all('Precedence', []))
    bounce = any(str(line).strip() in ('', '<>') for line in msg.get_all('Return-Path', []))
    return (auto or precedence or bounce or 'List-Id' in msg or 'X-Autoreply' in msg
            or 'X-Autorespond' in msg or msg.get_content_type() == 'multipart/report')


class Visible(HTMLParser):
    def __init__(self, reply):
        super().__init__(convert_charrefs=True)
        self.output = []
        self.stack = []
        self.hidden = 0
        self.quoted = 0
        self.reply = reply

    def line(self):
        if not self.hidden:
            self.output.append('\n')

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        hidden = (tag in INVISIBLE or 'hidden' in attrs or (attrs.get('aria-hidden') or '').lower() == 'true'
                  or HIDDEN_STYLE.search(attrs.get('style') or '') is not None)
        if tag in BLOCKS:
            self.line()
        if tag not in VOID:
            if len(self.stack) >= 256:
                raise Review('HTML 들여쓰기 한도')
            quoted = self.reply and tag == 'blockquote'
            self.stack.append((tag, hidden, quoted))
            self.hidden += hidden
            self.quoted += quoted

    def handle_startendtag(self, tag, attrs):
        self.handle_starttag(tag, attrs)
        self.handle_endtag(tag)

    def handle_endtag(self, tag):
        if tag in VOID:
            return
        for index in range(len(self.stack) - 1, -1, -1):
            if self.stack[index][0] == tag:
                for _, hidden, quoted in self.stack[index:]:
                    self.hidden -= hidden
                    self.quoted -= quoted
                del self.stack[index:]
                break
        if tag in BLOCKS:
            self.line()

    def handle_data(self, text):
        if not self.hidden:
            text = re.sub(r'\s+', ' ', text)
            if self.quoted and text.strip():
                at_start = not self.output or self.output[-1].endswith('\n')
                if at_start:
                    self.output.append('> ')
            self.output.append(text)

    def text(self):
        return '\n'.join(line.strip() for line in ''.join(self.output).split('\n')).strip()


def decoded(part):
    raw = part.get_payload(decode=True)
    if raw is None:
        return ''
    charset = part.get_content_charset()
    for name in (charset, *CHARSETS):
        if name:
            try:
                return raw.decode(name)
            except (LookupError, UnicodeError):
                pass
    return raw.decode('utf-8', errors='replace')


ATTRIBUTION = re.compile(r'^(?:On .{3,500} wrote:|.{2,500}(?:님이 작성:|님이 씀:|님이 썼습니다:))$', re.I)


def unquote(text):
    lines = text.rstrip().split('\n')
    boundary = len(lines)
    quoted = 0
    while boundary and (not lines[boundary - 1].strip() or lines[boundary - 1].lstrip().startswith('>')):
        boundary -= 1
        quoted += lines[boundary].lstrip().startswith('>')
    attributed = boundary and ATTRIBUTION.fullmatch(lines[boundary - 1].strip())
    if not quoted or not (attributed or quoted >= 2):
        return text
    prefix = '\n'.join(lines[:boundary - bool(attributed)]).rstrip()
    return prefix if prefix else text


def shorten(text, size, suffix):
    return text if len(text) <= size else text[:size - len(suffix)] + suffix


def attachments(msg, redact):
    if not msg.is_multipart():
        return
    for item in msg.iter_parts():
        filename = item.get_filename()
        if filename is not None or item.get_content_disposition() == 'attachment':
            if item.is_multipart():
                size = len(item.as_bytes(policy=policy.SMTP).partition(b'\r\n\r\n')[2])
            else:
                size = len(item.get_payload(decode=True) or b'')
            yield f'{shorten(redact(clean(filename or "(이름 없음)")), 240, "…")} ({size} B)'
        elif item.is_multipart():
            yield from attachments(item, redact)


def body_parts(msg):
    kind = msg.get_content_type()
    if msg.get_filename() is not None or msg.get_content_disposition() == 'attachment':
        return
    if kind in ('text/plain', 'text/html'):
        yield msg
    elif msg.get_content_maintype() == 'multipart' and msg.is_multipart():
        children = list(msg.iter_parts())
        if kind == 'multipart/related' and children:
            start = msg.get_param('start')
            root = next((child for child in children if start and child.get('Content-ID') == start), children[0])
            children = [root]
        for child in children:
            yield from body_parts(child)


def body_of(msg, is_reply, redact):
    part = None
    for candidate in body_parts(msg):
        if candidate.get_content_type() == 'text/plain':
            part = candidate
            break
        if part is None:
            part = candidate
    text = decoded(part) if part else ''
    if part and part.get_content_type() == 'text/html':
        html = Visible(is_reply)
        html.feed(text)
        html.close()
        text = html.text()
    text = redact(clean(text, multiline=True)).strip()
    if is_reply:
        text = unquote(text)
    names = []
    for name in attachments(msg, redact):
        if len(names) == 24:
            names.append('… 첨부 목록이 잘렸습니다.')
            break
        names.append(name)
    tail = '\n\n[첨부]\n' + '\n'.join(names) if names else ''
    return (shorten(text, MAX_BODY - len(tail), '\n' + TRUNCATED) + tail).strip()


def read(raw, settings):
    try:
        msg = BytesParser(policy=policy.default).parsebytes(raw)
        task, reply = routing(msg, settings.mailbox, settings.inquiry)
        from_headers = msg.get_all('From', [])
        senders = addresses(from_headers[0], single=True) if len(from_headers) == 1 else []
        if not senders:
            raise Review('보낸 주소 없음')
        sender = senders[0]
        if sender.lower() in {item.lower() for item in settings.own_addresses}:
            raise Review('자기 메일')
        is_automatic = automatic(msg)
        if is_automatic and not reply:
            raise Review('자동 메일')

        def redact(text):
            local, domain = settings.mailbox.split('@')
            pattern = re.escape(local) + r'\+[a-z0-9]{32}@' + re.escape(domain)
            text = re.sub(pattern, REDACTED, text, flags=re.I)
            return re.sub(re.escape(reply), REDACTED, text, flags=re.I) if reply else text

        # To preserve the address as identity, send a reply address found in From to review.
        if redact(sender) != sender:
            raise Review('자기 메일')
        subject = shorten(redact(clean(str(msg.get('Subject', '')))).strip(), 998, '…')
        parts = {'sender': sender, 'subject': subject, 'body': body_of(msg, bool(reply), redact),
                 'is_verified': verified(msg, sender, settings.authserv_id, settings.received_above)}
        if reply:
            parts.update(reply=reply, is_automatic=is_automatic)
        ids = [value.strip() for name, value in msg.raw_items() if name.lower() == 'message-id']
        scope = settings.mailbox.lower().encode(), settings.inbox.encode()
        if len(ids) == 1 and len(ids[0]) <= 254 and MESSAGE_ID.fullmatch(ids[0]):
            key = digest(*scope, b'id', ids[0].encode())
        else:
            key = digest(*scope, b'raw', raw)
        return Incoming(task, key, parts)
    except Review:
        raise
    except Exception:
        # The parsers of the library raise nearly anything, AssertionError too. One mail must not hold up all others.
        raise Review('메일을 읽을 수 없음') from None
