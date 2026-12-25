"""proof_mutants.py LEDGER_CORE OUT: writes broken variants of ledger_core, each of which rattle-prove.sh has to refuse."""
import pathlib
import shutil
import sys

MUTANTS = {  # name: (what the source has, what the variant has)
    'next_skips': ('last.checked_add(1)','last.checked_add(2)'),
    'next_saturates': ('last.checked_add(1)','Some(last.saturating_add(1))'),
    'balance_wrong_side': ('credit = credit.checked_add(line.1)?','credit = credit.checked_add(line.0)?'),
    'balance_wraps': ('debit = debit.checked_add(line.0)?','debit = debit.wrapping_add(line.0)'),
    'half_down': ('if rest >= per.saturating_sub(rest)','if rest > per.saturating_sub(rest)'),
    'no_zero_check': ('    if per == 0 {\n        return None;\n    }\n    let whole = amount / per;','    let whole = amount / per;'),
    'alloc_floor': ('.div_ceil(whole)',' / whole + 1'),
    'alloc_keeps_given': ('        given = due;\n',''),
    'alloc_no_zero_check': ('    if whole == 0 {\n        return None;\n    }\n',''),
    'move_done_reopens': ('(Open, Won | Lost)','(Done, Draft) | (Open, Won | Lost)'),
    'move_sale_posts': ('(Draft, Posted) | (Posted, Draft) => matches!(document, Entry)','(Draft, Posted) | (Posted, Draft) => matches!(document, Entry | Sale)'),
    'move_stays': ('(Open, Won | Lost)','(Open, Open | Won | Lost)'),
    'false_contract': ('Some next ↦ next ≡ last + 1','Some next ↦ next ≡ last + 2'),
}

source, out = map(pathlib.Path, sys.argv[1:])
for name, (old, new) in MUTANTS.items():
    folder = out / name / 'ledger_core'
    shutil.copytree(source, folder)
    root = folder / 'src/lib.rt'
    text = root.read_text()
    assert text.count(old) == 1, name
    root.write_text(text.replace(old, new))
