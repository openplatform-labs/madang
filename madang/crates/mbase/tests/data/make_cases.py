#!/usr/bin/env python3
"""Writes the expected results that tests/oracle.rs checks. It uses exact fractions and the standard calendar.

usage: python3 -I make_cases.py [DEC_COUNT [MONTH_COUNT [SEED]]] > oracle.txt
"""
import calendar, datetime, math, random, sys
from fractions import Fraction

SCALE, LIMIT, WIDEST = 10**6, 10**21, 2**127 - 1
MODES = {
    'HalfUp': lambda m: math.floor(m + Fraction(1, 2)),
    'HalfDown': lambda m: math.ceil(m - Fraction(1, 2)),
    'HalfEven': round,
    'Up': math.ceil,
    'Down': math.floor,
}

def rounded(value, mode='HalfUp'):
    size = MODES[mode](abs(value))
    return -size if value < 0 else size

def fixed(raw, digits):
    size = MODES['HalfUp'](Fraction(abs(raw), 10**(6 - digits)))
    sign = '-' if raw < 0 and size else ''
    whole, part = divmod(size, 10**digits)
    return sign, str(whole), f'.{part:0{digits}d}' if digits else ''

def text(raw):
    sign, whole, part = fixed(raw, 6)
    return sign + whole + part.rstrip('0').rstrip('.')

def result(raw):
    return text(raw) if abs(raw) < LIMIT else 'overflow'

def number(rng):
    kind = rng.randrange(6)
    if kind == 0:
        raw = rng.randrange(0, 2000) * 5 * 10**rng.randrange(0, 6)      # many ties
    elif kind == 1:
        raw = rng.randrange(0, 100000) * 10**4                          # two digits, like money
    elif kind == 2:
        raw = LIMIT - 1 - rng.randrange(0, 1000)
    else:
        raw = rng.randrange(0, 10**rng.randrange(1, 22))
    return -raw if rng.random() < 0.5 else raw

def dec_case(rng):
    a, b, c = number(rng), number(rng), number(rng)
    op = rng.choice(['add', 'sub', 'mul', 'div', 'mul_div', 'step', 'digits', 'fixed', 'grouped'])
    if op == 'add':
        return op, text(a), text(b), result(a + b)
    if op == 'sub':
        return op, text(a), text(b), result(a - b)
    if op == 'mul':
        return op, text(a), text(b), result(rounded(Fraction(a * b, SCALE)))
    if op == 'div':
        return op, text(a), text(b), result(rounded(Fraction(a * SCALE, b))) if b else 'invalid'
    if op == 'mul_div':
        wide = abs(a * b) > WIDEST
        return op, text(a), text(b), text(c), 'overflow' if wide else result(rounded(Fraction(a * b, c))) if c else 'invalid'
    if op == 'step':
        mode = rng.choice(list(MODES))
        step = rng.choice([1, 10**4, 5 * 10**4, 5 * 10**5, 10**6, 10**7, 3 * 10**5, abs(c)])
        if step % 2 == 0 and rng.random() < 0.5:                        # an exact tie
            half = (rng.randrange(-10**6, 10**6) * 2 + 1) * step // 2
            a = half if abs(half) < LIMIT else a
        return op, mode, text(a), text(step), result(rounded(Fraction(a, step), mode) * step) if step else 'invalid'
    digits = rng.randrange(7)
    if op == 'digits':
        step = 10**(6 - digits)
        return op, str(digits), text(a), result(rounded(Fraction(a, step)) * step)
    sign, whole, part = fixed(a, digits)
    if op == 'grouped':
        whole = f'{int(whole):,}'
    return op, str(digits), text(a), sign + whole + part

def month_case(rng):
    start = datetime.date.fromordinal(rng.randrange(1, datetime.date.max.toordinal() + 1))
    if rng.random() < 0.5:
        start = start.replace(day=calendar.monthrange(start.year, start.month)[1])
    months = rng.randrange(-40, 41) if rng.random() < 0.9 else rng.randrange(-130000, 130000)
    year, month = divmod(start.year * 12 + start.month - 1 + months, 12)
    if not 1 <= year <= 9999:
        return 'months', str(start), str(months), 'overflow'
    day = min(start.day, calendar.monthrange(year, month + 1)[1])
    return 'months', str(start), str(months), str(datetime.date(year, month + 1, day))

def day_case(rng):
    day = datetime.date.fromordinal(rng.randrange(1, datetime.date.max.toordinal() + 1))
    return 'day', str(day), str((day - datetime.date(1970, 1, 1)).days), str(day.isoweekday())

def main():
    counts = [int(x) for x in sys.argv[1:]] + [3000, 300, 20261224][len(sys.argv) - 1:]
    rng = random.Random(counts[2])
    for _ in range(counts[0]):
        print(*dec_case(rng))
    for _ in range(counts[1]):
        print(*month_case(rng))
        print(*day_case(rng))

main()
