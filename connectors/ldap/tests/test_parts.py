"""What can be checked without a server."""

import tempfile
import unittest
import uuid
from pathlib import Path

from madang_ldap import Failure, ber, filters, madang, names, people, settings
from madang_ldap.ldap import Entry

BASE = 'DC=mosang,DC=example'


class Ber(unittest.TestCase):
    def test_lengths_and_numbers_come_back(self):
        for size in (0, 127, 128, 255, 256, 70_000):
            self.assertEqual(ber.items(ber.octets(b'x' * size)), [(ber.OCTETS, b'x' * size)])
        for value in (0, 1, 127, 128, 255, 256, 2**31 - 1):
            self.assertEqual(ber.number(ber.items(ber.integer(value))[0][1]), value)

    def test_what_is_cut_off_is_waited_for_or_refused(self):
        whole = ber.octets(b'x' * 300)
        self.assertIsNone(ber.head(whole[:3]))
        for bad in (whole[:-1], b'\x04\x80', b'\x1f\x81\x00', b'\x04\x89' + b'\x01' * 9):
            with self.assertRaises(Failure):
                ber.items(bad)


class Filters(unittest.TestCase):
    def test_the_bytes_are_those_of_the_standard(self):
        equal = b'\xa3\x09\x04\x03uid\x04\x02ab'
        self.assertEqual(filters.pack('(uid=ab)'), equal)
        self.assertEqual(filters.pack('(uid=\\61b)'), equal)
        self.assertEqual(filters.pack('(!(uid=ab))'), b'\xa2\x0b' + equal)
        self.assertEqual(filters.pack('(&(uid=ab)(cn=*))'), b'\xa0\x0f' + equal + b'\x87\x02cn')
        self.assertEqual(filters.pack('(cn=a*b*c)'), b'\xa4\x0f\x04\x02cn\x30\x09\x80\x01a\x81\x01b\x82\x01c')
        self.assertEqual(filters.pack('(memberOf:1.2:=x)'), b'\xa9\x12\x81\x031.2\x82\x08memberOf\x83\x01x')

    def test_half_a_filter_is_refused(self):
        for bad in ('', 'uid=a', '(uid=a', '(uid=a))', '(&)', '(!(a=1)(b=2))', '(uid)', '(uid=\\zz)', '((uid=a))', '(a=1)(b=2)'):
            with self.subTest(bad), self.assertRaises(Failure):
                filters.pack(bad)

    def test_a_value_stays_a_value(self):
        self.assertEqual(filters.escape('a)(uid=*'), 'a\\29\\28uid\\3d\\2a')
        self.assertEqual(filters.pack(f"(cn={filters.escape('김*')})"), b'\xa3\x0a\x04\x02cn\x04\x04\xea\xb9\x80*')


class Names(unittest.TestCase):
    def test_the_same_name_in_other_words(self):
        one = names.parse('CN=Kim\\, Mo,OU=People,DC=mosang,DC=example')
        for other in ('cn=kim\\2c mo, ou=people, dc=MOSANG, dc=example', 'cn=Kim\\, Mo,ou=People,dc=mosang,dc=example'):
            self.assertEqual(names.parse(other), one)
        self.assertEqual(names.parse('cn=\\ea\\b9\\80'), names.parse('cn=김'))
        self.assertEqual(names.parse('cn=a+sn=b,dc=c'), names.parse('sn=B+cn=A,dc=c'))
        self.assertNotEqual(names.parse('cn=a,dc=c'), names.parse('cn=a\\,dc=c'))

    def test_below(self):
        base = names.parse('OU=Left,DC=c')
        self.assertTrue(names.is_below(names.parse('cn=a,ou=left,dc=c'), base))
        self.assertTrue(names.is_below(base, base))
        self.assertFalse(names.is_below(names.parse('cn=a,ou=notleft,dc=c'), base))


def config(folder, text):
    path = Path(folder) / 'x.ini'
    path.write_text(text, encoding='utf-8')
    return settings.read(path)


def usual(kind='ad', more='', madang_url='http://127.0.0.1:8901/', url='ldaps://dc1.mosang.example'):
    return f'''[madang]
url = {madang_url}
token_file = token
[ldap]
kind = {kind}
url = {url}
user = reader@mosang.example
password_file = password
base = {BASE}
{more}
'''


class Settings(unittest.TestCase):
    def setUp(self):
        self.folder = tempfile.TemporaryDirectory()
        self.addCleanup(self.folder.cleanup)

    def test_the_example_is_right(self):
        found = settings.read(Path(__file__).parent.parent / 'madang-ldap.ini.example')
        self.assertEqual(found.kind, 'ad')

    def test_slips_are_told(self):
        for text, word in (
                (usual(more='[people]\nfliter = (a=b)'), 'fliter'),
                (usual(more='[poeple]\n'), 'poeple'),
                (usual(kind='nt'), 'kind'),
                (usual(url='http://dc1'), 'ldaps://'),
                (usual(url='ldaps://me:word@dc1'), 'ldaps://'),
                (usual(madang_url='http://erp.example:8901/'), 'https://'),
                (usual(madang_url='http://127.0.0.1:8901/a2ui'), '관리 창구'),
                (usual(more='[people]\nbase = nonsense'), 'nonsense'),
                (usual(more='[people]\ninactive_attribute = employeeType'), 'inactive_values'),
                (usual(more='[fields]\ncompany = company\n[companies]\n가 = OU=a'), '회사'),
                (usual(more='[fields]\nlogin ='), 'login'),
                (usual().replace('base = ' + BASE, ''), 'base')):
            with self.subTest(word), self.assertRaisesRegex(Failure, word):
                config(self.folder.name, text)

    def test_a_secret_that_others_can_read_is_not_used(self):
        path = Path(self.folder.name) / 'token'
        path.write_text('word\n')
        path.chmod(0o644)
        with self.assertRaisesRegex(Failure, '600'):
            settings.secret(path)
        path.chmod(0o600)
        self.assertEqual(settings.secret(path), 'word')
        path.write_text('\n')
        with self.assertRaisesRegex(Failure, '비어'):
            settings.secret(path)


KIM, LEE, USERS = (uuid.UUID(int=number) for number in (0x112233445566778899AABBCCDDEEFF01, 2, 3))


class Ad:
    """Answers like AD would. The rules of AD are written down here, since no AD was at hand."""

    def __init__(self, *entries):
        self.entries = entries
        self.asked = []

    def search(self, base, text, wanted):
        filters.pack(text)
        self.asked.append(text)
        if text.startswith('(objectGUID='):
            return [Entry(f'CN=Users\\, all,{BASE}')] if text == f'(objectGUID={filters.escape(USERS.bytes_le)})' else []
        if people.IN_GROUP in text:
            return [entry for entry in self.entries if b'in' in entry.values.get('test', [])]
        return list(self.entries)


def man(guid, login, unit='OU=People', **more):
    values = {'objectguid': [guid.bytes_le], 'samaccountname': [login.encode()], 'useraccountcontrol': [b'512'], 'accountexpires': [b'0']}
    values.update({name.lower(): value if isinstance(value, list) else [str(value).encode()] for name, value in more.items()})
    return Entry(f'CN={login},{unit},{BASE}', values)


class People(unittest.TestCase):
    def read(self, *entries, more='', wanted=(str(USERS),)):
        with tempfile.TemporaryDirectory() as folder:
            self.ad = Ad(*entries)
            return people.read(self.ad, config(folder, usual(more=more)), wanted)

    def row(self, *entries, **more):
        return self.read(*entries, **more).people[0]

    def test_a_person_of_ad(self):
        boss = man(LEE, 'lee', displayName='이모의')
        kim = man(KIM, 'Kim', displayName='김모의', mail='kim@x', manager=f'cn=LEE, ou=people, {BASE}', test='in')
        found = self.read(kim, boss)
        self.assertEqual(found.people[0], {
            'id': '11223344-5566-7788-99aa-bbccddeeff01', 'active': True, 'login': 'Kim', 'name': '김모의', 'email': 'kim@x', 'manager': str(LEE)})
        self.assertEqual(found.people[1]['manager'], '')
        self.assertEqual(found.groups, [{'id': str(USERS), 'members': [str(KIM)]}])
        self.assertIn('Users\\5c\\2c\\20all', self.ad.asked[-1])

    def test_a_group_is_found_however_its_id_is_written(self):
        written = '{' + str(USERS).upper() + '}'
        self.assertEqual(self.read(man(KIM, 'kim'), wanted=[written]).groups[0]['id'], written)
        found = self.read(man(KIM, 'kim'), wanted=['g-users', str(LEE)])
        self.assertEqual(found.groups, [])
        self.assertEqual(len([note for note in found.notes if '그룹이 없습니다' in note]), 2)

    def test_who_still_works(self):
        year_2020 = (1_577_836_800 + people.EPOCH_SECONDS) * 10_000_000
        year_2100 = (4_102_444_800 + people.EPOCH_SECONDS) * 10_000_000
        for more, works in (({}, True), ({'userAccountControl': 514}, False), ({'accountExpires': 0}, True), ({'accountExpires': people.NEVER[1]}, True),
                            ({'accountExpires': year_2020}, False), ({'accountExpires': year_2100}, True)):
            with self.subTest(more):
                self.assertEqual(self.row(man(KIM, 'kim', **more))['active'], works)
        left = '[people]\ninactive_base = OU=Left,' + BASE
        self.assertFalse(self.row(man(KIM, 'kim', unit='OU=Left'), more=left)['active'])
        gone = '[people]\ninactive_attribute = employeeType\ninactive_values = left, Retired'
        self.assertFalse(self.row(man(KIM, 'kim', employeeType='retired'), more=gone)['active'])

    def test_nothing_is_sent_if_it_is_unknown_who_works(self):
        for name in ('userAccountControl', 'accountExpires'):
            with self.assertRaisesRegex(Failure, name):
                self.read(man(KIM, 'kim'), man(LEE, 'lee', **{name: []}))
        gone = '[people]\ninactive_attribute = employeeType\ninactive_values = left'
        with self.assertRaisesRegex(Failure, 'employeeType'):
            self.read(man(KIM, 'kim'), man(LEE, 'lee'), more=gone)
        self.assertTrue(self.read(man(KIM, 'kim'), man(LEE, 'lee', employeeType='staff'), more=gone).people[0]['active'])

    def test_a_uid_puts_only_its_one_holder_in_a_group(self):
        def one(number, *uids, unit='ou=people', **more):
            values = {'entryuuid': [str(uuid.UUID(int=number)).encode()], 'uid': [uid.encode() for uid in uids]}
            return Entry(f'cn={number},{unit},{BASE}', {**values, **{name: [value.encode()] for name, value in more.items()}})
        group = Entry(f'cn=g,{BASE}', {'entryuuid': [str(USERS).encode()], 'memberuid': [b'kim', b'lee', b'root', b'gone', b'robot']})
        everybody = [
            one(11, 'a', 'kim'), one(12, 'kim'),  # two have it
            one(13, 'lee', mail='gone'), one(14, 'park', mail='root'),  # an address is no uid
            one(15, 'choi', 'robot'), one(16, 'robot', unit='ou=service')]  # nor does it help to be like one who is left out

        class Ldap:
            def search(self, _, text, __):
                return [group] if text == people.GROUPS['ldap'] else everybody
        for login in ('uid', 'uid, mail', 'mail, uid'):
            with self.subTest(login), tempfile.TemporaryDirectory() as folder:
                more = f'[people]\nexclude = ou=service,{BASE}\n[fields]\nlogin = {login}'
                found = people.read(Ldap(), config(folder, usual(kind='ldap', more=more)), [str(USERS)])
                self.assertEqual(found.groups[0]['members'], [str(uuid.UUID(int=13))])
                self.assertEqual(len([note for note in found.notes if 'memberUid' in note]), 2)

    def test_not_read_is_not_empty(self):
        found = self.read(man(KIM, 'kim', title='부장'), man(LEE, 'lee'))
        self.assertEqual(found.people[1]['title'], '')
        self.assertNotIn('phone', found.people[1])
        self.assertTrue(any('telephoneNumber' in note for note in found.notes))
        # A boss who isn't among them is unknown.
        found = self.read(man(KIM, 'kim', manager=f'CN=other,{BASE}'), man(LEE, 'lee'))
        self.assertNotIn('manager', found.people[0])
        self.assertEqual(found.people[1]['manager'], '')

    def test_who_is_left_out(self):
        found = self.read(man(KIM, 'kim'), man(LEE, 'robot', unit='OU=Service'), Entry(f'CN=x,{BASE}', {'objectguid': [USERS.bytes_le]}),
                          more='[people]\nexclude = OU=Service,' + BASE)
        self.assertEqual([row['login'] for row in found.people], ['kim'])
        self.assertTrue(any('1명' in note for note in found.notes))
        with self.assertRaisesRegex(Failure, 'objectGUID'):
            self.read(Entry(f'CN=x,{BASE}', {'samaccountname': [b'x']}))

    def test_companies_by_unit(self):
        more = f'[companies]\n본사 = {BASE}\n둘째 회사 = OU=Second,{BASE}'
        found = self.read(man(KIM, 'kim', unit='OU=Second'), man(LEE, 'lee'), more=more)
        self.assertEqual([row['company'] for row in found.people], ['둘째 회사', '본사'])

    def test_several_values_always_give_the_same(self):
        for order in ([b'b', b'a'], [b'a', b'b']):
            self.assertEqual(self.row(man(KIM, 'kim', mail=order))['email'], 'a')
        self.assertEqual(self.row(man(KIM, 'kim', cn='김'))['name'], '김')


class Parts(unittest.TestCase):
    def test_rows_go_in_parts_that_the_server_takes(self):
        rows = [{'id': str(number)} for number in range(1201)]
        self.assertEqual([len(part) for part in madang.parts(rows)], [500, 500, 201])
        self.assertEqual(list(madang.parts([])), [[]])
        big = [{'id': str(number), 'members': ['가' * 110_000]} for number in range(5)]
        self.assertEqual([len(part) for part in madang.parts(big)], [2, 2, 1])
        with self.assertRaisesRegex(Failure, '너무 많아'):
            list(madang.parts([{'id': 'g', 'members': ['x' * madang.MOST_BYTES]}]))


if __name__ == '__main__':
    unittest.main()
