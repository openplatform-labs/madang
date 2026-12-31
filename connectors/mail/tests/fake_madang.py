"""In-memory implementation of the Stage 3 wire contract for crash tests."""

import json
import socket
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from threading import Lock

from .fakes import TOKEN


class Server(ThreadingHTTPServer):
    def __init__(self, parcel):
        super().__init__(('127.0.0.1', 0), Madang)
        if 8900 <= self.server_address[1] <= 8999:
            self.server_close()
            raise ValueError('The system selected a reserved port.')
        self.parcel = parcel
        self.state = 'waiting' if parcel else 'empty'
        self.inbox = {}
        self.calls = []
        self.lock = Lock()
        self.cut = None
        self.stopped = False

    def expire(self):
        with self.lock:
            if self.state == 'taken':
                self.state = 'unsure'

    def respond(self, path, req):
        if not isinstance(req.get('last'), dict) or set(req['last']) != {'in', 'out'}:
            return 422, {}
        if self.stopped and path != '/api/out/compare':
            return 409, {'stopped': True}
        if path == '/api/out/take':
            if self.state == 'waiting':
                self.state = 'taken'
                return 200, {'messages': [self.parcel]}
            return 200, {'messages': []}
        if path == '/api/out/done':
            if self.state == 'waiting' or any(req[key] != self.parcel[key] for key in ('no', 'mark', 'attempt')):
                return 409, {}
            self.state = req['end']
            return 200, {'no': self.parcel['no']}
        if path == '/api/out/compare':
            if not self.stopped:
                return 422, {}
            self.state = 'sent' if req['sent'] else 'unsure'
            return 200, {'missing': 0}
        if path.startswith('/api/in/'):
            task = path.removeprefix('/api/in/')
            parts = req['parts']
            if task == 'mail.reply' and parts.get('reply') != self.parcel['reply']:
                return 422, {}
            key = task, req['key']
            if key not in self.inbox:
                model = 'sale.order' if task == 'mail.reply' else 'inquiry.request'
                self.inbox[key] = parts, {'id': len(self.inbox) + 1, 'model': model}
            old, result = self.inbox[key]
            return (200, result) if parts == old else (409, {})
        return 404, {}


class Madang(BaseHTTPRequestHandler):
    def do_POST(self):
        if self.headers.get('Authorization') != 'Bearer ' + TOKEN:
            self.send_error(401)
            return
        data = json.loads(self.rfile.read(int(self.headers['Content-Length'])))
        with self.server.lock:
            self.server.calls.append((self.path, data))
            status, answer = self.server.respond(self.path, data)
            cut = self.server.cut == self.path
            if cut:
                self.server.cut = None
        if cut:
            self.connection.shutdown(socket.SHUT_RDWR)
            return
        raw = json.dumps(answer).encode()
        self.send_response(status)
        self.send_header('Content-Type', 'application/json')
        self.send_header('Content-Length', str(len(raw)))
        self.end_headers()
        self.wfile.write(raw)

    def log_message(self, *_args):
        pass
