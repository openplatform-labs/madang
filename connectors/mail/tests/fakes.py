"""Small loopback servers for the mail connector. They speak only the test protocols."""

import argparse
import os
import re
import socket
import socketserver
import ssl
import threading
from contextlib import contextmanager
from pathlib import Path

PASSWORD = 'paperstar-password'
USER = 'sales@example.com'
TOKEN = 'made-up-token'
FOLDERS = ('INBOX', 'Processed', 'Review')


def tls_context(cert, key):
    tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
    tls.load_cert_chain(cert, key)
    return tls


class Server(socketserver.ThreadingTCPServer):
    allow_reuse_address = True
    daemon_threads = True

    def __init__(self, port, handler, tls=None, starttls=False):
        if 8900 <= port <= 8999:
            raise ValueError('Choose a test port outside 8900–8999.')
        super().__init__(('127.0.0.1', port), handler)
        if 8900 <= self.server_address[1] <= 8999:
            self.server_close()
            raise ValueError('The system selected a reserved port.')
        self.tls = tls
        self.starttls = starttls
        self.lock = threading.Lock()
        self.commands = []
        self.body_reads = []
        self.delivered = []
        self.cut = ''
        self.reject = ''
        self.spool = None

    def get_request(self):
        conn, peer = super().get_request()
        conn.settimeout(5)
        return conn, peer

    def handle_error(self, request, client_address):
        # Tests disconnect and kill clients deliberately.
        return


@contextmanager
def running(server):
    thread = threading.Thread(target=server.serve_forever, kwargs={'poll_interval': 0.01})
    thread.start()
    try:
        yield server
    finally:
        server.shutdown()
        server.server_close()
        thread.join()


def folders(path):
    path = Path(path)
    for name in FOLDERS:
        (path / name).mkdir(parents=True, exist_ok=True)
    return path


class Wire(socketserver.BaseRequestHandler):
    line = None
    wire = None

    def setup(self):
        self.wire = self.request
        self.secure = False
        if self.server.tls and not self.server.starttls:
            self.wire = self.server.tls.wrap_socket(self.wire, server_side=True)
            self.secure = True
        self.line = self.wire.makefile('rb')

    def send(self, text):
        self.wire.sendall(text)

    def finish(self):
        if self.line is not None:
            self.line.close()
        if self.wire is not None:
            self.wire.close()


class Imap(Wire):
    def handle(self):
        self.send(b'* OK Paperstar IMAP\r\n')
        folder = None
        readonly = True
        logged = False
        while True:
            line = self.line.readline(8192).strip()
            if not line:
                return
            tag, command, *rest = line.split(maxsplit=2)
            arg = rest[0] if rest else b''
            command = command.upper()
            self.server.commands.append((command, arg.split()[0] if command == b'UID' else b''))
            extra = b''
            ok = True
            if command == b'CAPABILITY':
                extra = b'* CAPABILITY IMAP4rev1 MOVE\r\n'
            elif command == b'LOGIN':
                logged = arg == f'"{USER}" "{PASSWORD}"'.encode()
                ok = logged
            elif command in (b'SELECT', b'EXAMINE') and logged:
                name = arg.decode('ascii').strip('"')
                ok = name in FOLDERS
                if ok:
                    folder = self.server.spool / name
                    readonly = command == b'EXAMINE'
                    size = len(list(folder.glob('*.eml')))
                    extra = f'* FLAGS (\\Seen \\Deleted)\r\n* {size} EXISTS\r\n* 0 RECENT\r\n* OK [UIDVALIDITY 1]\r\n'.encode()
                    extra += b'* OK [READ-ONLY]\r\n' if readonly else b'* OK [READ-WRITE]\r\n'
            elif command == b'UID' and folder is not None:
                extra, ok = self.uid(arg, folder, readonly)
            elif command == b'LOGOUT':
                self.send(b'* BYE Closing\r\n' + tag + b' OK done\r\n')
                return
            else:
                ok = False
            self.send(extra + tag + (b' OK done\r\n' if ok else b' NO rejected\r\n'))

    def uid(self, arg, folder, readonly):
        verb, *args = arg.split(maxsplit=2)
        with self.server.lock:
            if verb == b'SEARCH':
                numbers = sorted(int(item.stem) for item in folder.glob('*.eml') if item.stem.isascii() and item.stem.isdigit())
                return b'* SEARCH ' + ' '.join(map(str, numbers)).encode() + b'\r\n', True
            if len(args) != 2 or not args[0].isdigit():
                return b'', False
            uid, query = args
            file = folder / (uid.decode() + '.eml')
            if not file.exists():
                return b'', True
            if verb == b'FETCH' and b'RFC822.SIZE' in query:
                return b'* 1 FETCH (UID ' + uid + b' RFC822.SIZE ' + str(file.stat().st_size).encode() + b')\r\n', True
            if verb == b'FETCH' and b'BODY.PEEK[]' in query:
                self.server.body_reads.append(uid)
                limit = int(re.search(rb'<0\.(\d+)>', query)[1])
                with file.open('rb') as source:
                    raw = source.read(limit)
                # UID after the literal is legal, and exercises the client on this form.
                return (b'* 1 FETCH (BODY[]<0> {' + str(len(raw)).encode() + b'}\r\n'
                        + raw + b' UID ' + uid + b')\r\n'), True
            if verb == b'MOVE' and not readonly:
                target = query.decode('ascii').strip('"')
                if target in FOLDERS:
                    dest = self.server.spool / target / file.name
                    if dest.exists():
                        return b'', False
                    os.rename(file, dest)
                    return b'* 1 EXPUNGE\r\n', True
        return b'', False


class Smtp(Wire):
    def handle(self):
        self.send(b'220 Paperstar SMTP\r\n')
        sender = recipient = None
        logged = False
        while True:
            line = self.line.readline(8192)
            if not line:
                return
            command = line.split(maxsplit=1)[0].upper()
            self.server.commands.append(command)
            if command == b'EHLO':
                listing = b'250-Paperstar\r\n250 AUTH PLAIN\r\n' if self.secure else b'250-Paperstar\r\n250 STARTTLS\r\n'
                self.send(listing)
            elif command == b'STARTTLS' and not self.secure and self.server.starttls:
                self.send(b'220 Go ahead\r\n')
                self.line.close()
                self.wire = self.server.tls.wrap_socket(self.wire, server_side=True)
                self.line = self.wire.makefile('rb')
                self.secure = True
            elif not self.secure:
                self.send(b'530 TLS required\r\n')
            elif command == b'AUTH':
                import base64
                logged = base64.b64decode(line.split()[2]) == f'\0{USER}\0{PASSWORD}'.encode()
                self.send(b'235 Accepted\r\n' if logged else b'535 Denied\r\n')
            elif command == b'MAIL' and logged:
                sender = line.partition(b':')[2].strip()
                self.send(b'250 Sender OK\r\n')
            elif command == b'RCPT' and sender:
                if self.server.reject == 'rcpt':
                    self.send(b'550 Rejected\r\n')
                else:
                    recipient = line.partition(b':')[2].strip()
                    self.send(b'250 Recipient OK\r\n')
            elif command == b'DATA' and recipient:
                if not self.data(sender, recipient):
                    return
                sender = recipient = None
            elif command == b'QUIT':
                self.send(b'221 Closing\r\n')
                return
            else:
                self.send(b'503 Bad sequence\r\n')

    def data(self, sender, recipient):
        if self.server.cut == 'before_data':
            return False
        self.send(b'354 End with dot\r\n')
        lines = []
        while True:
            line = self.line.readline(65536)
            if not line:
                return False
            if line == b'.\r\n':
                break
            lines.append(line[1:] if line.startswith(b'..') else line)
        if self.server.reject == 'data':
            self.send(b'554 Rejected\r\n')
            return True
        mail = b''.join(lines)
        with self.server.lock:
            self.server.delivered.append((sender, recipient, mail))
            if self.server.spool is not None:
                name = f'{len(self.server.delivered):06}.eml'
                file = self.server.spool / name
                with file.open('xb') as output:
                    output.write(mail)
        if self.server.cut == 'after_data':
            return False
        self.send(b'250 Accepted\r\n')
        return True


def serve(kind):
    parser = argparse.ArgumentParser(description=f'Loopback-only fake {kind.upper()} server')
    parser.add_argument('--port', type=int, default=0)
    parser.add_argument('--cert', required=True)
    parser.add_argument('--key', required=True)
    parser.add_argument('--spool', type=Path, required=True)
    if kind == 'smtp':
        parser.add_argument('--starttls', action='store_true')
    args = parser.parse_args()
    server = Server(args.port, Imap if kind == 'imap' else Smtp, tls_context(args.cert, args.key),
                    getattr(args, 'starttls', False))
    if kind == 'imap':
        server.spool = folders(args.spool)
    else:
        args.spool.mkdir(parents=True, exist_ok=True)
        server.spool = args.spool
    with server:
        print(server.server_address[1], flush=True)
        try:
            server.serve_forever()
        except KeyboardInterrupt:
            pass
