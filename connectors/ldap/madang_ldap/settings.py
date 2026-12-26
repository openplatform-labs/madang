"""The file with the settings. It says which directory to read and how, and where the two secrets are, but never holds them."""

import configparser
import ipaddress
import os
import stat
from dataclasses import dataclass, field
from pathlib import Path
from urllib.parse import urlsplit

from . import Failure, names

FIELDS = ('login', 'name', 'code', 'title', 'email', 'phone', 'department', 'company', 'manager')
USUAL = {
    'ad': {
        'id': 'objectGUID', 'login': 'sAMAccountName', 'name': 'displayName, cn', 'code': 'employeeID', 'title': 'title',
        'email': 'mail', 'phone': 'telephoneNumber', 'department': 'department', 'company': '', 'manager': 'manager',
        'filter': '(&(objectCategory=person)(objectClass=user))',
    },
    'ldap': {
        'id': 'entryUUID', 'login': 'uid', 'name': 'displayName, cn', 'code': 'employeeNumber', 'title': 'title',
        'email': 'mail', 'phone': 'telephoneNumber', 'department': 'departmentNumber', 'company': '', 'manager': 'manager',
        'filter': '(objectClass=inetOrgPerson)',
    },
}
KNOWN = {
    'madang': {'url', 'token_file', 'ca_file'},
    'ldap': {'kind', 'url', 'user', 'password_file', 'ca_file', 'base'},
    'people': {'base', 'filter', 'exclude', 'inactive_base', 'inactive_attribute', 'inactive_values'},
    'fields': {'id', *FIELDS},
    'companies': None,
}


@dataclass
class Settings:
    madang: str
    token_file: Path
    madang_ca: str
    kind: str
    servers: list
    user: str
    password_file: Path
    ldap_ca: str
    base: str
    people: list
    filter: str
    id: str
    # For each field the attributes to take it from. The first that isn't empty counts.
    fields: dict
    exclude: list = field(default_factory=list)
    inactive_base: list = field(default_factory=list)
    inactive_attribute: str = ''
    inactive_values: set = field(default_factory=set)
    # `(name of the company, base)`
    companies: list = field(default_factory=list)


def read(path):
    path = Path(path)
    file = configparser.ConfigParser(delimiters=('=',), comment_prefixes=('#',), interpolation=None, strict=True)
    file.optionxform = str
    try:
        file.read_string(path.read_text(encoding='utf-8'), str(path))
    except (OSError, UnicodeDecodeError, configparser.Error) as error:
        raise Failure(f'설정을 읽을 수 없습니다: {error}') from error
    for section in file.sections():
        if section not in KNOWN:
            raise Failure(f'{path}: [{section}]은(는) 없는 이름입니다.')
        for name in file[section]:
            # A slip would otherwise be passed over, and somebody would wonder why nothing changes.
            if KNOWN[section] is not None and name not in KNOWN[section]:
                raise Failure(f"{path}: [{section}]에 '{name}'은(는) 없는 이름입니다.")

    def get(section, name, usual=None):
        value = file.get(section, name, fallback=usual)
        if value is None or (usual is None and not value.strip()):
            raise Failure(f"{path}: [{section}]에 '{name}'을(를) 적으십시오.")
        return value.strip()

    def lines(section, name, usual=''):
        return [line.strip() for line in get(section, name, usual).splitlines() if line.strip()]

    def beside(name):
        return path.parent / name if name else None

    kind = get('ldap', 'kind')
    if kind not in USUAL:
        raise Failure(f"{path}: [ldap]의 kind는 ad나 ldap입니다.")
    usual = USUAL[kind]
    base = get('ldap', 'base')
    wanted = {name: split(get('fields', name, usual[name])) for name in FIELDS}
    if not wanted['login']:
        raise Failure(f"{path}: [fields]의 login은 비울 수 없습니다.")
    found = Settings(
        madang=get('madang', 'url'), token_file=beside(get('madang', 'token_file')),
        madang_ca=beside(get('madang', 'ca_file', '')),
        kind=kind, servers=lines('ldap', 'url', None), user=get('ldap', 'user'),
        password_file=beside(get('ldap', 'password_file')), ldap_ca=beside(get('ldap', 'ca_file', '')),
        base=base, people=lines('people', 'base', base), filter=get('people', 'filter', usual['filter']),
        id=get('fields', 'id', usual['id']), fields=wanted,
        exclude=lines('people', 'exclude'), inactive_base=lines('people', 'inactive_base'),
        inactive_attribute=get('people', 'inactive_attribute', ''),
        inactive_values={value.lower() for value in split(get('people', 'inactive_values', ''))},
        companies=list(file['companies'].items()) if file.has_section('companies') else [])
    check(found, path)
    return found


def split(value):
    return [part.strip() for part in value.split(',') if part.strip()]


def check(found, path):
    for name in [found.base, *found.people, *found.exclude, *found.inactive_base, *[base for _, base in found.companies]]:
        names.parse(name)
    for url in found.servers:
        if urlsplit(url).scheme not in ('ldap', 'ldaps') or not host(url):
            raise Failure(f'{path}: {url}: ldaps://나 ldap://로 시작하는 주소를 적으십시오. ldap://는 언제나 StartTLS로 바꾸어 씁니다.')
    if bool(found.inactive_attribute) != bool(found.inactive_values):
        raise Failure(f'{path}: inactive_attribute와 inactive_values는 함께 적습니다.')
    if found.companies and found.fields['company']:
        raise Failure(f'{path}: 회사는 [fields]의 company와 [companies] 가운데 하나로만 정합니다.')
    scheme, name = urlsplit(found.madang).scheme, host(found.madang)
    if scheme not in ('http', 'https') or not name or urlsplit(found.madang).path.strip('/'):
        raise Failure(f'{path}: {found.madang}: 관리 창구의 주소를 적으십시오. 예: http://127.0.0.1:8901/')
    if scheme == 'http' and not is_here(name):
        raise Failure(f'{path}: {found.madang}: 다른 컴퓨터에는 https://로만 보냅니다. 토큰과 사원의 자료가 그대로 보이기 때문입니다.')


def host(url):
    try:
        parts = urlsplit(url)
        _ = parts.port
    except ValueError:
        return None
    # A password in an address ends up in logs.
    return None if parts.username is not None else parts.hostname


def is_here(name):
    if name == 'localhost':
        return True
    try:
        return ipaddress.ip_address(name).is_loopback
    except ValueError:
        return False


def secret(path):
    """What is in a file that nobody else may read."""
    try:
        with open(path, encoding='utf-8') as file:
            if os.name == 'posix' and stat.S_IMODE(os.fstat(file.fileno()).st_mode) & 0o077:
                raise Failure(f'{path}: 다른 사람이 읽을 수 있습니다. chmod 600으로 막으십시오.')
            text = file.read().rstrip('\r\n')
    except (OSError, UnicodeDecodeError) as error:
        raise Failure(f'{path}: 읽을 수 없습니다: {error}') from error
    if not text:
        raise Failure(f'{path}: 비어 있습니다.')
    return text
