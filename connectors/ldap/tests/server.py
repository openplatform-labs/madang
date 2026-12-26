"""A real OpenLDAP server with made up people, in a temporary folder and on free ports of this computer.

As a program (`python3 -m tests.server FOLDER`) it fills the folder with settings for `madang-ldap`, says so, and runs until
its standard input ends.

The server itself speaks without TLS here: the one that comes with macOS takes certificates only from the keychain. `Door`
stands in front of it, with TLS from the start and with StartTLS.
"""

import base64
import hashlib
import os
import shutil
import socket
import ssl
import subprocess
import sys
import threading
import time
from pathlib import Path

ROOT = 'dc=mosang,dc=example'
# In a database of its own: the one of macOS that can page takes only accounts of Apple's own directory.
ACCOUNTS = 'dc=accounts,dc=example'
READER = f'cn=reader,{ACCOUNTS}'
SECRET = 'only for tests'
SCHEMAS = [Path('/etc/openldap/schema'), Path('/etc/ldap/schema'), Path('/opt/homebrew/etc/openldap/schema')]
USERS, SALES, INNER = ('00000000-0000-4000-8000-0000000000%02d' % number for number in (90, 91, 92))


def find():
    """The server and its schemas, or nothing."""
    program = shutil.which('slapd', path=os.pathsep.join([os.environ.get('PATH', ''), '/usr/libexec', '/usr/sbin', '/usr/lib/openldap']))
    schemas = [folder for folder in SCHEMAS if (folder / 'inetorgperson.schema').exists()]
    return (program, schemas[0]) if program and schemas and shutil.which('openssl') else None


def database():
    """One that can give its answers page by page. The server of macOS has another one than those of Linux."""
    if sys.platform == 'darwin':
        return 'database bdb'
    folders = [Path(folder) for folder in ('/usr/lib/ldap', '/usr/lib64/openldap', '/usr/lib/openldap')]
    modules = [f'modulepath {folder}\nmoduleload back_mdb' for folder in folders if folder.exists()]
    return '\n'.join(modules[:1] + ['database mdb'])


def person(number, login, name, **more):
    lines = [f'dn: uid={login},ou=people,{ROOT}', 'objectClass: inetOrgPerson', f'uid: {login}', f'cn: {name}', f'sn: {name[0]}',
             f'entryUUID: 00000000-0000-4000-8000-{number:012d}']
    return '\n'.join(lines + [f'{kind}: {value}' for kind, value in more.items()])


def group(key, name, members):
    lines = [f'dn: cn={name},ou=groups,{ROOT}', 'objectClass: groupOfNames', f'cn: {name}', f'entryUUID: {key}']
    return '\n'.join(lines + [f'member: {member}' for member in members])


def usual():
    """Three people. The first leads the others, the last one is in the groups only through another group."""
    boss = f'uid=kim,ou=people,{ROOT}'
    return [
        person(1, 'kim', '김모의', employeeNumber='M1', mail='kim@mosang.example', title='부장', departmentNumber='영업부'),
        person(2, 'lee', '이모의', employeeNumber='M2', mail='lee@mosang.example', departmentNumber='영업부', manager=boss),
        person(3, 'park', '박모의', employeeNumber='M3', departmentNumber='구매부', manager=boss),
        group(INNER, 'team', [f'uid=park,ou=people,{ROOT}']),
        group(USERS, 'madang-users', [boss, f'uid=lee,ou=people,{ROOT}', f'cn=team,ou=groups,{ROOT}']),
        group(SALES, 'madang-sales', [boss]),
    ]


def free_port():
    with socket.socket() as one:
        one.bind(('127.0.0.1', 0))
        return one.getsockname()[1]


class Door:
    """TLS in front of the server."""

    # The request for StartTLS as message 1, and the answer that it may begin (RFC 4511, 4.14).
    ASKED = b'\x30\x1d\x02\x01\x01\x77\x18\x80\x161.3.6.1.4.1.1466.20037'
    GRANTED = b'\x30\x0c\x02\x01\x01\x78\x07\x0a\x01\x00\x04\x00\x04\x00'

    def __init__(self, folder, to):
        self.to = to
        self.tls = ssl.SSLContext(ssl.PROTOCOL_TLS_SERVER)
        self.tls.load_cert_chain(folder / 'server.pem', folder / 'server.key')
        self.listeners = [socket.create_server(('127.0.0.1', 0)) for _ in range(2)]
        self.plain, self.safe = (listener.getsockname()[1] for listener in self.listeners)
        for listener, is_plain in zip(self.listeners, (True, False)):
            threading.Thread(target=self.serve, args=(listener, is_plain), daemon=True).start()

    def serve(self, listener, is_plain):
        while True:
            try:
                near, _ = listener.accept()
            except OSError:
                return
            threading.Thread(target=self.guest, args=(near, is_plain), daemon=True).start()

    def guest(self, near, is_plain):
        try:
            if is_plain:
                if near.recv(4096) != self.ASKED:
                    near.close()
                    return
                near.sendall(self.GRANTED)
            near = self.tls.wrap_socket(near, server_side=True)
            far = socket.create_connection(('127.0.0.1', self.to))
        except OSError:
            near.close()
            return
        with near, far:
            there = threading.Thread(target=pass_on, args=(near, far), daemon=True)
            there.start()
            pass_on(far, near)
            there.join()

    def close(self):
        for listener in self.listeners:
            listener.close()


def pass_on(source, to, most=float('inf')):
    """Until one of the two hangs up, or `most` bytes have gone."""
    try:
        while most > 0:
            data = source.recv(min(most, 65536))
            if not data:
                break
            to.sendall(data)
            most -= len(data)
    except OSError:
        pass
    for one in (source, to):
        try:
            one.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass


class Server:
    def __init__(self, folder, entries, more=''):
        self.folder = Path(folder)
        self.program, self.schemas = find()
        self.process = None
        self.inner = free_port()
        self.certificates()
        self.door = Door(self.folder, self.inner)
        self.plain, self.safe = self.door.plain, self.door.safe
        (self.folder / 'data').mkdir()
        (self.folder / 'accounts').mkdir()
        schemas = '\n'.join(f'include "{self.schemas / name}.schema"' for name in ('core', 'cosine', 'inetorgperson'))
        self.settings = self.folder / 'slapd.conf'
        self.settings.write_text(f'''{schemas}
pidfile "{self.folder}/pid"
argsfile "{self.folder}/args"
{more}
{database()}
suffix "{ROOT}"
directory "{self.folder}/data"
access to * by dn.exact="{READER}" read by * none

database ldif
suffix "{ACCOUNTS}"
directory "{self.folder}/accounts"
access to attrs=userPassword by anonymous auth by * none
''')
        top = [f'dn: {ROOT}\nobjectClass: dcObject\nobjectClass: organization\ndc: mosang\no: mosang']
        top += [f'dn: ou={name},{ROOT}\nobjectClass: organizationalUnit\nou: {name}' for name in ('people', 'groups', 'left')]
        # An account like that of a company: it only reads, and the limits of the server count for it.
        salted = base64.b64encode(hashlib.sha1(SECRET.encode() + b'salt').digest() + b'salt').decode()
        self.load(ACCOUNTS, [
            f'dn: {ACCOUNTS}\nobjectClass: dcObject\nobjectClass: organization\ndc: accounts\no: accounts',
            f'dn: {READER}\nobjectClass: person\ncn: reader\nsn: reader\nuserPassword: {{SSHA}}{salted}'])
        self.top = top
        self.load(ROOT, top + entries)
        self.start()

    def certificates(self):
        def openssl(*arguments):
            subprocess.run(['openssl', *arguments], cwd=self.folder, check=True, capture_output=True)
        (self.folder / 'names').write_text('subjectAltName=DNS:localhost\nextendedKeyUsage=serverAuth\nauthorityKeyIdentifier=keyid\nsubjectKeyIdentifier=hash\n')
        for name in ('ca', 'stranger'):
            openssl('req', '-x509', '-newkey', 'rsa:2048', '-nodes', '-keyout', f'{name}.key', '-out', f'{name}.pem', '-days', '2',
                    '-subj', f'/CN={name}', '-addext', 'keyUsage=critical,keyCertSign,cRLSign')
        openssl('req', '-newkey', 'rsa:2048', '-nodes', '-keyout', 'server.key', '-out', 'server.csr', '-subj', '/CN=localhost')
        openssl('x509', '-req', '-in', 'server.csr', '-CA', 'ca.pem', '-CAkey', 'ca.key', '-CAcreateserial', '-out', 'server.pem',
                '-days', '2', '-extfile', 'names')

    def load(self, base, entries):
        """Only while it doesn't run."""
        # `slapadd` is the same program under another name, and the only way to choose the ids.
        subprocess.run([self.program, '-T', 'add', '-b', base, '-f', self.settings], input='\n\n'.join(entries), text=True, check=True, capture_output=True)

    def start(self):
        urls = f'ldap://127.0.0.1:{self.inner}/'
        log = open(self.folder / 'slapd.log', 'ab')
        self.process = subprocess.Popen([self.program, '-d', '0', '-f', self.settings, '-h', urls], stdout=log, stderr=log)
        log.close()
        for _ in range(200):
            if self.process.poll() is not None:
                raise RuntimeError((self.folder / 'slapd.log').read_text())
            try:
                socket.create_connection(('127.0.0.1', self.inner), 1).close()
                return
            except OSError:
                time.sleep(0.05)
        raise RuntimeError('slapd does not answer')

    def stop(self):
        if self.process:
            self.process.terminate()
            self.process.wait(10)
            self.process = None

    def close(self):
        self.stop()
        self.door.close()

    def replace(self, entries):
        """Other people from now on."""
        self.stop()
        shutil.rmtree(self.folder / 'data')
        (self.folder / 'data').mkdir()
        self.load(ROOT, self.top + entries)
        self.start()

    def url(self, scheme='ldaps'):
        return f"{scheme}://localhost:{self.safe if scheme == 'ldaps' else self.plain}"

    def write_settings(self, madang='http://127.0.0.1:8901/', token='madang_1_x', more=''):
        for name, text in (('password', SECRET), ('token', token)):
            path = self.folder / name
            path.write_text(text + '\n')
            path.chmod(0o600)
        path = self.folder / 'madang-ldap.ini'
        path.write_text(f'''[madang]
url = {madang}
token_file = token
[ldap]
kind = ldap
url = {self.url()}
user = {READER}
password_file = password
ca_file = ca.pem
base = {ROOT}
{more}
''', encoding='utf-8')
        return path


if __name__ == '__main__':
    server = Server(sys.argv[1], usual())
    try:
        server.write_settings()
        print('ready', flush=True)
        sys.stdin.read()
    finally:
        server.close()
