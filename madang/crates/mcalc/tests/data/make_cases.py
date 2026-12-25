#!/usr/bin/env python3
"""Writes the random cases that tests/oracle.rs checks, with results from exact fractions. The taxes of a line are
found by solving their definitions as linear equations, which is not how mcalc finds them.

usage: python3 -I make_cases.py [TAX_COUNT [PRICE_COUNT [COST_COUNT [SEED]]]] > oracle.jsonl
"""
import json, math, random, sys
from fractions import Fraction as F

TINY = F(1, 10**6)


def rounded(value, step):
    count = math.floor(abs(value) / step + F(1, 2)) * step
    return -count if value < 0 else count


def text(value):
    """The nearest number with 6 decimals, written like Dec."""
    raw = rounded(value, TINY) / TINY
    whole, part = divmod(abs(int(raw)), 10**6)
    return ('-' if raw < 0 else '') + (f'{whole}.{part:06d}'.rstrip('0').rstrip('.'))


# Taxes

def counts(taxes, earlier, later):
    return earlier < later and taxes[earlier]['affects'] and taxes[later]['affected']


def beside(taxes, index):
    """The division taxes that share a gross amount: neighbours that agree in all but the rate."""
    def joined(left):
        a, b = taxes[left], taxes[left + 1]
        same = all(a[key] == b[key] for key in ('kind', 'included', 'affects'))
        return same and not counts(taxes, left, left + 1)
    first = last = index
    while first > 0 and joined(first - 1):
        first -= 1
    while last + 1 < len(taxes) and joined(last):
        last += 1
    return range(first, last + 1)


def solve(rows):
    """Gauss-Jordan elimination of rows [coefficients..., right side]. None if there is no single answer."""
    size = len(rows)
    for column in range(size):
        pivot = next((r for r in range(column, size) if rows[r][column]), None)
        if pivot is None:
            return None
        rows[column], rows[pivot] = rows[pivot], rows[column]
        lead = rows[column][column]
        rows[column] = [value / lead for value in rows[column]]
        for r in range(size):
            if r != column and rows[r][column]:
                factor = rows[r][column]
                rows[r] = [a - factor * b for a, b in zip(rows[r], rows[column])]
    return [row[-1] for row in rows]


def fixed_amount(tax, price, quantity):
    return tax['rate'] * quantity * (-1 if price < 0 else 1)


def exact_line(taxes, gross, price, quantity):
    """The unknowns are the tax amounts and, last, the untaxed amount."""
    size = len(taxes)
    rows = []
    for i, tax in enumerate(taxes):
        row = [F(0)] * (size + 2)
        row[i] = F(1)
        if tax['kind'] == 'fixed':
            row[-1] = fixed_amount(tax, price, quantity)
        else:
            if tax['kind'] == 'division':
                row[i] = 1 - sum(taxes[j]['rate'] for j in beside(taxes, i)) / 100
            for j in [j for j in range(size) if counts(taxes, j, i)] + [size]:
                row[j] -= tax['rate'] / 100
        rows.append(row)
    rows.append([F(int(tax['included'])) for tax in taxes] + [F(1), gross])
    return solve(rows)


def raw_line(taxes, line, step):
    price, quantity, discount = line
    gross = price * quantity * (100 - discount) / 100
    if step is None:
        found = exact_line(taxes, gross, price, quantity)
        return found and (found[-1], found[:-1])
    gross = rounded(gross, step)
    found = exact_line(taxes, gross, price, quantity)
    if found is None:
        return None
    amounts = [rounded(x, step) if tax['included'] else None for x, tax in zip(found, taxes)]
    untaxed = gross - sum(x for x in amounts if x is not None)
    for i, tax in enumerate(taxes):
        if amounts[i] is None:
            base = untaxed + sum(amounts[j] for j in range(i) if counts(taxes, j, i))
            if tax['kind'] == 'fixed':
                amount = fixed_amount(tax, price, quantity)
            elif tax['kind'] == 'percent':
                amount = base * tax['rate'] / 100
            else:
                shared = sum(taxes[j]['rate'] for j in beside(taxes, i))
                amount = base * tax['rate'] / (100 - shared)
            amounts[i] = rounded(amount, step)
    return untaxed, amounts


def fitted(values, step):
    """The values rounded to step, where the largest of those that rounding moved give way until the sum is right."""
    result = [rounded(value, step) for value in values]
    missing = rounded(sum(values), step) - sum(result)
    change = -step if missing < 0 else step
    wrong = [i for i, value in enumerate(values) if (value - result[i]) * change > 0]
    wrong.sort(key=lambda i: -abs(rounded(values[i], TINY)))
    for i in wrong[:int(abs(missing) / step)]:
        result[i] += change
    assert sum(result) == rounded(sum(values), step)
    return result


def settled(raws, tax_lists, step, held=False):
    """raws is a list of (untaxed, amounts). Gives the same, rounded. If all taxes are held in the prices, it is the
    totals of the lines that are rounded, and otherwise the untaxed amounts."""
    done = [[None] * len(taxes) for taxes in tax_lists]
    ids = sorted({tax['id'] for taxes in tax_lists for tax in taxes})
    for tax_id in ids:
        places = [(l, t) for l, taxes in enumerate(tax_lists) for t, tax in enumerate(taxes) if tax['id'] == tax_id]
        for (l, t), amount in zip(places, fitted([raws[l][1][t] for l, t in places], step)):
            done[l][t] = amount
    held = held or not any(amount and not tax['included']
                           for (_, amounts), taxes in zip(raws, tax_lists) for amount, tax in zip(amounts, taxes))
    if held:
        totals = fitted([untaxed + sum(amounts) for untaxed, amounts in raws], step)
        untaxed = [total - sum(amounts) for total, amounts in zip(totals, done)]
    else:
        untaxed = fitted([untaxed for untaxed, _ in raws], step)
    return list(zip(untaxed, done))


def in_order(chosen):
    single = []
    for tax in sorted(chosen, key=lambda tax: (tax['sequence'], tax['id'])):
        members = tax.get('members')
        single += sorted(members, key=lambda tax: (tax['sequence'], tax['id'])) if members else [tax]
    return single


def shown(lines, tax_lists):
    result = []
    for (untaxed, amounts), taxes in zip(lines, tax_lists):
        shares = []
        for i, tax in enumerate(taxes):
            base = untaxed + sum(amounts[j] for j in range(i) if counts(taxes, j, i))
            shares.append([tax['id'], text(base), text(amounts[i])])
        result.append([text(untaxed), shares])
    return result


def random_tax(rng, tax_id):
    kind = rng.choice(['percent'] * 6 + ['division', 'division', 'fixed'])
    if kind == 'fixed':
        rate = F(rng.randrange(-100, 400), 100)
    else:
        rate = F(rng.choice([5, 7, 8, 10, 10, 15, 20, 21, 23, F(33, 10), F(55, 10), F(-33, 10), F(19375, 1000)]))
    return dict(id=tax_id, sequence=rng.randrange(3), kind=kind, rate=rate, included=rng.random() < 0.4,
                affects=rng.random() < 0.4, affected=rng.random() < 0.7)


def random_number(rng, digits, limit):
    scale = 10**rng.randrange(digits + 1)
    return F(rng.randrange(limit * scale), scale)


def tax_case(rng):
    step = F(rng.choice(['0.01', '0.01', '0.01', '1', '1', '0.05', '0.001']))
    pool = [random_tax(rng, i) for i in range(1, 6)]
    if rng.random() < 0.3:
        flag = rng.random() < 0.5
        for tax in pool:
            tax['included'] = flag
    members = [random_tax(rng, i) for i in (6, 7)]
    pool.append(dict(id=8, sequence=rng.randrange(3), members=members))
    same = rng.random() < 0.3
    chosen = rng.sample(pool, rng.choice([0, 1, 1, 2, 2, 3]))
    lines = []
    for _ in range(rng.choice([1, 2, 3, 4, 8])):
        taxes = chosen if same or rng.random() < 0.3 else rng.sample(pool, rng.choice([0, 1, 1, 2, 2, 3]))
        price = random_number(rng, 4, rng.choice([10, 1000, 100000])) * rng.choice([1, 1, 1, 1, -1])
        quantity = random_number(rng, 3, rng.choice([3, 100])) * rng.choice([1, 1, 1, 1, -1])
        discount = rng.choice([F(0), F(0), F(10), F(1250, 100), random_number(rng, 4, 100)])
        lines.append((price, quantity, discount, taxes))
    by_line = rng.random() < 0.4
    tax_lists = [in_order(line[3]) for line in lines]
    raws = [raw_line(taxes, line[:3], step if by_line else None) for taxes, line in zip(tax_lists, lines)]
    if None in raws:
        return tax_case(rng)
    done = settled(raws, tax_lists, step)
    untaxed = sum(line[0] for line in done)
    tax = sum(sum(line[1]) for line in done)
    case = dict(
        by_line=by_line, step=text(step),
        pool=[plain_tax(tax) for tax in pool],
        lines=[[text(x) for x in line[:3]] + [[tax['id'] for tax in line[3]]] for line in lines],
        untaxed=text(untaxed), tax=text(tax), total=text(untaxed + tax), result=shown(done, tax_lists))
    if untaxed + tax:
        part = rounded((untaxed + tax) * F(rng.randrange(1, 101), 100), step)
        case['part'] = text(part)
        case['split'] = split(done, tax_lists, untaxed + tax, part, step)
    return case


def split(done, tax_lists, total, part, step):
    sets = {}
    for line, taxes in zip(done, tax_lists):
        sets.setdefault(tuple(tax['id'] for tax in taxes), []).append((line, taxes))
    keys = sorted(sets)
    raws = []
    for key in keys:
        group = [line for line, _ in sets[key]]
        amounts = [sum(line[1][i] for line in group) * part / total for i in range(len(key))]
        raws.append((sum(line[0] for line in group) * part / total, amounts))
    lists = [sets[key][0][1] for key in keys]
    return shown(settled(raws, lists, step, held=True), lists)


def plain_tax(tax):
    if 'members' in tax:
        return dict(tax, members=[plain_tax(member) for member in tax['members']])
    return dict(tax, rate=text(tax['rate']))


# Price lists

CATEGORIES = [3, 2, 1]
UNITS = {1: (1, 1), 2: (12, 1), 3: (1, 7)}


def random_rule(rng, rule_id, bases):
    rule = dict(id=rule_id, scope=rng.choice(['variant', 'product', 'category', 'category', 'all']),
                min=random_number(rng, 1, 30) * rng.choice([0, 1]), unit=rng.choice([0, 0, 0, 1, 2]),
                start=rng.choice([0, 0, 0, 10, 15, 16]), end=rng.choice([0, 0, 0, 14, 15, 20]))
    rule['of'] = rng.choice({'variant': [11, 11, 12], 'product': [10, 10, 9], 'category': [1, 2, 3, 4],
                             'all': [0]}[rule['scope']])
    if rng.random() < 0.3:
        return dict(rule, fixed=random_number(rng, 3, 500))
    low = random_number(rng, 2, 20)
    return dict(rule, base=rng.choice(['list', 'cost'] + bases * 3), discount=F(rng.randrange(-300, 600), 10),
                round=rng.choice([F(0), F(0), F('0.01'), F('0.05'), F(1), F(10)]),
                surcharge=F(rng.randrange(-200, 200), 100) * rng.choice([0, 1]),
                low=rng.choice([None, None, low]),
                high=rng.choice([None, None, low + random_number(rng, 2, 50)]))


def price_case(rng):
    lists = {}
    for list_id in (1, 2, 3):
        rate = rng.choice([F(1), F('1.3388'), F('0.0725'), F('1385.5')])
        rules = [random_rule(rng, list_id * 100 + i, sorted(lists)) for i in range(rng.randrange(6))]
        lists[list_id] = (rate, rules)
    item = dict(list=random_number(rng, 4, 1000), extra=random_number(rng, 2, 10) * rng.choice([0, 1]),
                cost=random_number(rng, 4, 800), unit=rng.choice([1, 2, 3]))
    order = dict(quantity=random_number(rng, 2, 60) * rng.choice([1, 1, 1, -1]), unit=rng.choice([1, 2, 3]))
    price, full, rule = list_price(lists, 3, item, order)
    full = max(full, price)
    percent = rounded((full - price) / full * 100, F(1, 100)) if full > price else F(0)
    for rate, rules in lists.values():
        rules[:] = [{k: text(v) if isinstance(v, F) else v for k, v in rule.items()} for rule in rules]
        rng.shuffle(rules)
    return dict(lists=[[i, text(rate), rules] for i, (rate, rules) in lists.items()],
                item={k: text(v) if isinstance(v, F) else v for k, v in item.items()},
                order={k: text(v) if isinstance(v, F) else v for k, v in order.items()},
                price=text(price), full=text(full), rule=rule, percent=text(percent))


def list_price(lists, list_id, item, order):
    rate, rules = lists[list_id]
    size = lambda unit: F(*UNITS[unit])
    per = size(order['unit']) / size(item['unit'])

    def applies(rule):
        targets = dict(variant=[11], product=[10], category=CATEGORIES, all=[0])[rule['scope']]
        quantity = order['quantity'] * (1 if rule['unit'] else per)
        return (rule['of'] in targets and (not rule['start'] or rule['start'] <= 15)
                and (not rule['end'] or rule['end'] >= 15)
                and rule['unit'] in (0, order['unit']) and (not rule['min'] or quantity >= rule['min']))

    def rank(rule):
        depth = CATEGORIES.index(rule['of']) if rule['scope'] == 'category' else 0
        return ['variant', 'product', 'category', 'all'].index(rule['scope']), -rule['min'], depth, -rule['id']

    fitting = sorted(filter(applies, rules), key=rank)
    if not fitting:
        price = item['list'] * per * rate
        return price, price, None
    rule = fitting[0]
    if 'fixed' in rule:
        extra = 0 if rule['scope'] == 'variant' else item['extra'] * per * rate
        price = rule['fixed'] * per + extra
        return price, price, rule['id']
    if rule['base'] in lists:
        base, full, _ = list_price(lists, rule['base'], item, order)
        base, full = (x * rate / lists[rule['base']][0] for x in (base, full))
    else:
        base = full = item[rule['base']] * per * rate
    price = base * (100 - rule['discount']) / 100
    if rule['round']:
        price = rounded(price, rule['round'])
    price += rule['surcharge'] * per
    if rule['low'] is not None:
        price = max(price, base + rule['low'] * per)
    if rule['high'] is not None:
        price = min(price, base + rule['high'] * per)
    plain = (rule['discount'] > 0 and rule['base'] != 'cost' and not rule['round'] and not rule['surcharge']
             and rule['low'] is None and rule['high'] is None)
    return price, full if plain else price, rule['id']


# Costs

def cost_case(rng):
    step = F(rng.choice(['0.01', '1']))
    quantity = value = F(0)
    cost = rounded(random_number(rng, 4, 50), TINY)
    case = dict(step=text(step), cost=text(cost), moves=[])
    for _ in range(12):
        size = random_number(rng, 2, 40) + F(1, 100)
        if rng.random() < 0.5:
            paid = rounded(size * random_number(rng, 3, 90), step)
            before = value + paid
            if quantity > 0:
                value = before
                cost = value / (quantity + size)
            else:
                value = rounded((quantity + size) * paid / size, step)
                cost = paid / size
            quantity += size
            cost = rounded(cost, TINY)
            move = ['in', text(size), text(paid), text(before - value)]
        else:
            if quantity > 0 and rng.random() < 0.2:
                size = quantity
            before = value
            if size < quantity:
                value = before - rounded(before * size / quantity, step)
            else:
                value = rounded((quantity - size) * cost, step)
            quantity -= size
            move = ['out', text(size), text(before - value)]
        case['moves'].append(move + [[text(quantity), text(value), text(cost)]])
    return case


def main():
    given = [int(x) for x in sys.argv[1:]]
    taxes, prices, costs, seed = given + [150, 120, 20, 20261224][len(given):]
    rng = random.Random(seed)
    for name, make, count in (('tax', tax_case, taxes), ('price', price_case, prices), ('cost', cost_case, costs)):
        for _ in range(count):
            print(json.dumps({'kind': name, **make(rng)}, separators=(',', ':')))


main()
