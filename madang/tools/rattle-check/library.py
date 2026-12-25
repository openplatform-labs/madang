#!/usr/bin/env python3
"""usage: library.py [JOBS]

Prepares $RATTLE_CHECK_HOME/work: the AnTT project, and a module `Crate_NAME` for each crate of Rattle's library.
It needs the built antt and upstream's sources, which setup.sh gets. A crate that is already there is kept.
"""
import concurrent.futures, hashlib, json, os, re, shutil, sys, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import antt, strip

RATTLE = antt.HOME + '/repo/rattle'
MODEL = antt.HOME + '/repo/x86-model/'
SLIM = antt.HOME + '/slim'

# Each with the crates that it names besides `core`, as in upstream's reference/stage0/README.md.
CRATES = [
    ('core', []),
    ('os', []),
    ('access', ['os']),
    ('heap', ['os']),
    ('global', []),
    ('alloc', ['global']),
    ('std', ['os', 'access', 'heap', 'global', 'alloc']),
]
NO_ITEMS = ('(no_items (record { max_type_depth = DEFAULT_TYPE_DEPTH })'
            ' (record { search_depth = DEFAULT_SEARCH_DEPTH; max_macro_depth = DEFAULT_MACRO_DEPTH }))')
MOST_BATCH_BYTES = 30000
ITEMS_IN_PART = 600
LARGE_CRATE_BYTES = 400000


def write_call_table():
    """Upstream's `write_call_table` (bootstrap/steps.sh), which needs GNU tools."""
    out, children = RATTLE + '/build/call-table/src', {}
    with open(RATTLE + '/logic/linux/table/model.lock') as lock:
        rows = [line.split() for line in lock]
    for expected, path in rows:
        with open(MODEL + path, 'rb') as file:
            body = _without_license(file.read())
        if hashlib.sha256(body).hexdigest() != expected:
            sys.exit('%s differs from model.lock' % path)
        module = path.split('/', 3)[3]
        os.makedirs(os.path.dirname('%s/%s' % (out, module)), exist_ok=True)
        antt.write('%s/%s' % (out, module), re.sub(r'\bX86(User)?\.([A-Z])', r'RattleCallTable.\2', body.decode()))
        parent = out
        for part in module[:-len('.antt')].split('/'):
            children.setdefault(parent, []).append(part)
            parent += '/' + part
    for parent, parts in children.items():
        if not os.path.exists(parent + '.antt'):
            antt.write(parent + '/Lib.antt', ''.join('pub mod %s\n' % it for it in dict.fromkeys(parts)))
    print('call table: %d files match model.lock' % len(rows), flush=True)


def _without_license(source):
    lines = source.split(b'\n')
    if not lines[0].startswith(b'-- Copyright '):
        return source
    end = 0
    for index, line in enumerate(lines):
        if not re.match(rb'--( [^\r]*)?$', line):
            break
        if re.match(rb'-- (SPDX-License-Identifier: |Modified by )', line):
            end = index + 1
    return b'\n'.join(lines[end:])


def write_project():
    """The reference's mounts, with a backend that has only `Source`, which is all that stage 0's names need of it."""
    mini = antt.HOME + '/mini'
    shutil.rmtree(mini, ignore_errors=True)
    shutil.copytree(os.path.join(os.path.dirname(os.path.abspath(__file__)), 'mini'), mini)
    os.symlink('../../repo/rattle/bootstrap/backend/src/Source.antt', mini + '/src/Source.antt')

    # Stage 0's own project has to name the same backend, as antt follows its mounts too.
    stage0 = antt.REFERENCE + '/stage0/antt-project.json'
    with open(stage0) as file:
        project = json.load(file)
    project['mounts']['RattleMini'] = os.path.relpath(mini, os.path.dirname(stage0))
    antt.write(stage0, json.dumps(project, indent=2))

    with open(antt.REFERENCE + '/antt-project.json') as file:
        project = json.load(file)
    mounts = {name: os.path.normpath(os.path.join(antt.REFERENCE, folder)) for name, folder in project['mounts'].items()}
    mounts.update(RattleReference=antt.REFERENCE, RattleStage0=antt.REFERENCE + '/stage0', RattleMini=mini)
    project.update(name='Build', mounts=mounts)
    os.makedirs(antt.MODULES, exist_ok=True)
    antt.write(antt.WORK + '/antt-project.json', json.dumps(project, indent=1))
    if not os.path.exists(antt.MODULES + '/Lib.antt'):
        antt.write(antt.MODULES + '/Lib.antt', '')


def write_slim(name):
    """Returns the crate's files as (module path, source)."""
    root, out, files = '%s/library/%s/src' % (RATTLE, name), '%s/%s/src' % (SLIM, name), []
    for folder, _, names in os.walk(root):
        for file in names:
            if file.endswith('.rt'):
                files.append(os.path.relpath(os.path.join(folder, file), root))
    sources = []
    for file in sorted(files):
        with open(os.path.join(root, file), encoding='utf-8') as source:
            text = strip.strip(source.read())
        os.makedirs(os.path.dirname(os.path.join(out, file)), exist_ok=True)
        antt.write(os.path.join(out, file), text)
        sources.append(([] if file == 'lib.rt' else file[:-len('.rt')].split('/'), text.encode()))
    return sources


def batches_of(sources):
    """Pieces of files, in lists of similar size. A huge line is cut between constants."""
    batches, size = [[]], 0
    for module, source in sources:
        for piece in _pieces(source):
            if size >= MOST_BATCH_BYTES:
                batches.append([])
                size = 0
            batches[-1].append((module, piece))
            size += len(piece)
    return batches


def _pieces(source):
    piece = b''
    for line in source.splitlines(True):
        while len(line) > 40000 and b'; pub const ' in line:
            cut = line.index(b'; pub const ') + 1
            yield piece + line[:cut]
            piece, line = b'', line[cut + 1:]
        piece += line
    yield piece


def keep(name, type_, term, modules=()):
    """Evaluates a term once and makes its value a module. Returns the start of the value."""
    value = antt.evaluate(name, type_, term, modules)
    refused = re.match(r'record \{failures = [^\[][^;]*', value)
    if refused:
        raise antt.Stop('%s: %s' % (name, refused.group()))
    antt.define(name, type_, antt.readable(value))
    return value[:200]


def name_crate(name, dependencies, earlier, jobs):
    sources = write_slim(name)

    def parse(index, batch):
        module = 'Syntax%d_%s' % (100 + index, name)
        pieces = ' '.join('(%s, %s),' % (antt.texts(path), antt.bytes_of(piece)) for path, piece in batch)
        keep(module, 'Parsed', 'parse_pieces [ %s ]' % pieces)
        return module

    with concurrent.futures.ThreadPoolExecutor(jobs) as pool:
        syntax = list(pool.map(parse, *zip(*enumerate(batches_of(sources)))))
    before = ['Crate_' + it for it in earlier]
    items = items_of(before) if before else NO_ITEMS
    crate = '%s %s' % (crate_term(items, name, dependencies), files_term(syntax))

    # Expanding all of a crate's own macros in one process takes too much memory.
    parts = []
    has_unread = any(b'macro_rules!' in source for _, source in sources)
    while has_unread:
        part = 'Part%d_%s' % (len(parts) + 1, name)
        start = keep(part, 'Part', 'read_part %d %s (%s)' % (ITEMS_IN_PART, crate, antt.list_of(parts)), syntax + parts + before)
        parts.append(part)
        has_unread = not start.startswith('record {failures = []; unread = none')
    if sum(len(source) for _, source in sources) < LARGE_CRATE_BYTES:
        keep('Crate_' + name, 'Named', 'name_crate %s (%s)' % (crate, antt.list_of(parts)), syntax + parts + before)
    else:
        imported = 'Imported_' + name
        keep(imported, 'Named', 'import_crate %s (%s)' % (crate, antt.list_of(parts)), syntax + parts + before)
        keep('Crate_' + name, 'Named', 'finish_crate %s %s' % (items, imported), [imported] + before)
        parts.append(imported)
    antt.forget(syntax + parts)


def crate_term(items, name, dependencies):
    """The first two arguments of the functions of stage 0 that read a crate. The third is `files_term`."""
    return '%s (record { name = text "%s"; dependencies = %s; files = [] })' % (items, name, antt.texts(dependencies))


def files_term(syntax):
    return '(files_of (%s))' % antt.list_of(syntax)


def items_of(modules):
    """All items of these named crates, which have to be all that the last one was named after."""
    every = '(λ _. no_item)'
    for module in modules:
        every = '(then_named %s %s)' % (every, module)
    return '(items_of %s %s)' % (every, modules[-1])


def main():
    jobs = int(sys.argv[1]) if len(sys.argv) > 1 else 4
    write_call_table()
    write_project()
    names = [name for name, _ in CRATES]
    for index, (name, dependencies) in enumerate(CRATES):
        started = time.time()
        if antt.is_defined('Crate_' + name):
            print('%s: kept' % name, flush=True)
            continue
        name_crate(name, dependencies, names[:index], jobs)
        print('%s: named in %.0f s' % (name, time.time() - started), flush=True)


if __name__ == '__main__':
    try:
        main()
    except antt.Stop as stop:
        sys.exit('error: %s' % stop)
