"""Turns what the directory says into what Madang expects (`docs/EMPLOYEES.md`, 4 and 6)."""

import time
import uuid
from dataclasses import dataclass, field

from . import Failure, filters, names

DISABLED = 0x2
NEVER = (0, 0x7FFFFFFFFFFFFFFF)
# Between 1601, from which AD counts, and 1970.
EPOCH_SECONDS = 11_644_473_600
IN_GROUP = 'memberOf:1.2.840.113556.1.4.1941:'
GROUPS = {
    'ad': '(objectCategory=group)',
    'ldap': '(|(objectClass=groupOfNames)(objectClass=groupOfUniqueNames)(objectClass=posixGroup))',
}
MEMBERS = ('member', 'uniquemember')


@dataclass
class Found:
    people: list
    groups: list
    # What whoever runs it should know, though it goes on.
    notes: list = field(default_factory=list)


def read(ldap, settings, wanted):
    """`wanted` are the ids of groups that Madang asks for."""
    entries, holders, notes = people(ldap, settings)
    keys = {name: key for key, (name, _) in entries.items()}
    rows, more = describe(settings, entries, keys)
    find = groups_of_ad if settings.kind == 'ad' else groups_of_ldap
    groups = find(ldap, settings, wanted, keys, holders, notes)
    known = {group['id'] for group in groups}
    notes += more + [f'마당이 찾는 그룹이 없습니다: {key}' for key in wanted if key not in known]
    return Found(rows, groups, notes)


def people(ldap, settings):
    """By id, each with its name and its entry. Then who has which `uid`, also of those who are left out."""
    asked = {settings.id, *[name for all_of in settings.fields.values() for name in all_of]}
    if settings.kind == 'ldap':
        asked.add('uid')
    if settings.kind == 'ad':
        asked |= {'userAccountControl', 'accountExpires'}
    if settings.inactive_attribute:
        asked.add(settings.inactive_attribute)
    out = [names.parse(base) for base in settings.exclude]
    entries, holders, nameless = {}, {}, 0
    for base in settings.people:
        for entry in ldap.search(base, settings.filter, sorted(asked)):
            name = names.parse(entry.dn)
            for uid in entry.values.get('uid', []):
                holders.setdefault(text(entry, uid), set()).add(name)
            if any(names.is_below(name, base) for base in out):
                continue
            if not entry.values.get(settings.id.lower()):
                raise Failure(f"'{entry.dn}'에 {settings.id}이(가) 없습니다. 읽는 계정의 권한과 [fields]의 id를 확인하십시오.")
            # Such as a computer or a contact that the filter lets through. Without a login there is no account.
            if not any(entry.values.get(login.lower()) for login in settings.fields['login']):
                nameless += 1
                continue
            entries.setdefault(key(entry, settings), (name, entry))
    return entries, holders, [f'로그인이 없는 {nameless}명은 뺐습니다.'] if nameless else []


def describe(settings, entries, keys):
    """The rows for Madang. A field that nobody has was not read, most likely for lack of rights, and is left out: an empty
    one would empty it for everybody."""
    seen = {name for _, entry in entries.values() for name, values in entry.values.items() if values}
    mark = settings.inactive_attribute
    if entries and mark and mark.lower() not in seen:
        # Most likely it may not be read. Then those who left would come back.
        raise Failure(f'아무에게도 {mark}이(가) 없어 누가 떠났는지 알 수 없으므로 아무것도 보내지 않습니다. '
                      '읽는 계정의 권한을 확인하십시오. 아직 아무도 쓰지 않는 속성이면 설정에서 빼 두십시오.')
    rows, notes, read_fields = [], [], []
    for name, sources in settings.fields.items():
        if not sources:
            continue
        if any(source.lower() in seen for source in sources):
            read_fields.append((name, sources))
        elif entries:
            notes.append(f"아무에게도 {', '.join(sources)}이(가) 없어 '{name}'은(는) 보내지 않습니다.")
    companies = [(company, names.parse(base)) for company, base in settings.companies]
    # The closest unit counts.
    companies.sort(key=lambda pair: -len(pair[1]))
    now = time.time()
    for key_, (dn, entry) in entries.items():
        row = {'id': key_, 'active': is_active(settings, dn, entry, now)}
        for name, sources in read_fields:
            value = first(entry, sources)
            if name == 'manager' and value:
                # One who isn't among the people is unknown, which is not the same as nobody.
                value = keys.get(names.parse(value))
                if value is None:
                    continue
            row[name] = value
        for company, base in companies:
            if names.is_below(dn, base):
                row['company'] = company
                break
        rows.append(row)
    return rows, notes


def is_active(settings, name, entry, now):
    if any(names.is_below(name, names.parse(base)) for base in settings.inactive_base):
        return False
    if settings.inactive_attribute:
        values = entry.values.get(settings.inactive_attribute.lower(), [])
        if any(text(entry, value).lower() in settings.inactive_values for value in values):
            return False
    if settings.kind != 'ad':
        return True
    # AD gives both to every user, so one that is missing may not be read.
    flags, expires = number(entry, 'userAccountControl'), number(entry, 'accountExpires')
    for name, value in (('userAccountControl', flags), ('accountExpires', expires)):
        if value is None:
            raise Failure(f"'{entry.dn}'의 {name}을(를) 읽을 수 없습니다. 재직인지 알 수 없으므로 아무것도 보내지 않습니다.")
    is_over = expires not in NEVER and expires / 10_000_000 - EPOCH_SECONDS <= now
    return not flags & DISABLED and not is_over


def groups_of_ad(ldap, settings, wanted, keys, *_):
    """AD follows groups in groups itself."""
    groups = []
    for key_ in wanted:
        guid = as_uuid(key_)
        if guid is None:
            continue
        found = ldap.search(settings.base, f'({settings.id}={filters.escape(guid.bytes_le)})', ['cn'])
        if not found:
            continue
        within = f'(&{settings.filter}({IN_GROUP}={filters.escape(found[0].dn)}))'
        members = set()
        for base in settings.people:
            for entry in ldap.search(base, within, [settings.id]):
                members.add(keys.get(names.parse(entry.dn)))
        groups.append({'id': key_, 'members': sorted(members - {None})})
    return groups


def groups_of_ldap(ldap, settings, wanted, keys, holders, notes):
    all_of = {}
    by_id = {}
    for entry in ldap.search(settings.base, GROUPS['ldap'], [settings.id, *MEMBERS, 'memberUid']):
        name = names.parse(entry.dn)
        all_of[name] = entry
        by_id[same(key(entry, settings))] = name
    shared = set()
    groups = []
    for key_ in wanted:
        if same(key_) not in by_id:
            continue
        members, seen, open_ = set(), set(), [by_id[same(key_)]]
        while open_:
            name = open_.pop()
            if name in keys:
                members.add(keys[name])
            if name in seen or name not in all_of:
                continue
            seen.add(name)
            entry = all_of[name]
            for kind in MEMBERS:
                # A group that has to have somebody is often given an empty name.
                open_ += [names.parse(text(entry, value)) for value in entry.values.get(kind, []) if value]
            for login in entry.values.get('memberuid', []):
                # Always a `uid`, whatever the login in Madang is taken from.
                found = holders.get(text(entry, login), set())
                if len(found) > 1:
                    # Nobody knows whom it means, and it may give rights.
                    shared.add(text(entry, login))
                else:
                    members |= {keys[name] for name in found if name in keys}
        groups.append({'id': key_, 'members': sorted(members)})
    notes += [f"uid '{login}'이(가) 여러 명이어서 memberUid로는 아무도 그룹에 넣지 않았습니다." for login in sorted(shared)]
    return groups


def list_groups(ldap, settings):
    """`(name, id)` of all groups, to find the ids that Madang asks for."""
    found = ldap.search(settings.base, GROUPS[settings.kind], ['cn', settings.id])
    return sorted((first(entry, ['cn']), key(entry, settings)) for entry in found if entry.values.get(settings.id.lower()))


def key(entry, settings):
    value = entry.values[settings.id.lower()][0]
    if settings.id.lower() == 'objectguid':
        if len(value) != 16:
            raise Failure(f"'{entry.dn}'의 objectGUID를 읽을 수 없습니다.")
        return str(uuid.UUID(bytes_le=value))
    return text(entry, value)


def same(key_):
    """People copy ids from tools that write them with capitals or in braces."""
    guid = as_uuid(key_)
    return str(guid) if guid else key_


def as_uuid(key_):
    try:
        return uuid.UUID(key_)
    except ValueError:
        return None


def first(entry, sources):
    for source in sources:
        # The order of several values means nothing and may change, so it must not decide.
        values = sorted(text(entry, value).strip() for value in entry.values.get(source.lower(), []))
        values = [value for value in values if value]
        if values:
            return values[0]
    return ''


def number(entry, name):
    values = entry.values.get(name.lower())
    if not values:
        return None
    try:
        return int(values[0])
    except ValueError as error:
        raise Failure(f"'{entry.dn}'의 {name}을(를) 읽을 수 없습니다.") from error


def text(entry, raw):
    try:
        return raw.decode()
    except UnicodeDecodeError as error:
        raise Failure(f"'{entry.dn}'에 UTF-8이 아닌 글자가 있습니다.") from error
