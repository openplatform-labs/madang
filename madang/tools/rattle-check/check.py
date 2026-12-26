#!/usr/bin/env python3
"""usage: rattle-check.sh [-v] [--workspace DIR] [CRATE]...

Checks these crates of a Cargo workspace (default: all of this one) with Rattle's reference front end: syntax, imports,
names, types, impls, exhaustive matches and lowering to MIR. The crates that they depend on are read first, in order.
  -v        show the time and memory of each step
  JOBS=n    how many processes run at once (default 4, each usually below 1 GB, but a long function has taken 4)
  STRICT=1  also report what the reference leaves undecided although stage 0 accepts it
Exit status: 0 nothing refused, 1 problems or no answer, 2 wrong usage or no toolchain (see README.md).
NOT checked: moves, borrows, mutability, lifetimes, linear leaks, contracts and proofs. Nothing is compiled.
"""
import collections, concurrent.futures, hashlib, json, os, re, signal, sys, time
HERE = os.path.dirname(os.path.realpath(__file__))  # it may be called through the link of an extension
sys.path[:0] = [HERE, os.path.dirname(HERE)]
import antt, crates, lexer, library, sources

JOBS = max(1, int(os.environ.get('JOBS', '4')))
IS_STRICT = bool(os.environ.get('STRICT'))
MOST_ITEMS = 60  # in one process. Fewer cost more time to load, and more leave the last processes unequal
KEPT_SECONDS = 6 * 3600
LIBRARY = ['Crate_' + name for name, _ in library.CRATES]

# `place` has an item's path, then for an import `use` and what it names.
Problem = collections.namedtuple('Problem', 'place stage why')


class Refused(Exception):
    """The crate can't be named, so nothing that depends on it can be checked."""

    def __init__(self, problems):
        super().__init__()
        self.problems = problems


def digest(*parts):
    return hashlib.sha256(repr(parts).encode()).hexdigest()[:16]


def read_file(path):
    with open(path, encoding='utf-8') as file:
        return file.read()


class Checker:
    """The crates that have been named so far. Ids go up from crate to crate, so each is named on top of all before it."""

    def __init__(self, pool):
        self.pool = pool
        self.modules = list(LIBRARY)
        text = read_file(HERE + '/Check.antt')
        self.reports = 'Check_' + digest(text)  # its module has a new name after an edit
        if not antt.is_defined(self.reports):
            antt.install(self.reports, text)
        own = [read_file(os.path.join(HERE, it)) for it in sorted(os.listdir(HERE)) if it.endswith('.py')]
        self.version = digest(text, own)

    def evaluate(self, label, type_, function, term, modules):
        header = 'use Build.%s as Q\n' % self.reports
        return antt.evaluate(label, type_, 'Q.%s %s' % (function, term), modules, header)

    def problems(self, label, stage, function, term, modules):
        return problems_in(self.evaluate(label, 'List Q.Problem', function, term, modules), stage)

    def parse(self, file):
        """The module that holds the parsed file."""
        source = sources.compiled_text(file).encode()
        name = 'Syntax_' + digest(self.version, file.module, source)
        if antt.is_defined(name):
            return name
        value = antt.evaluate(file.path, 'Parsed', 'parse_pieces [ (%s, %s), ]' % (antt.texts(file.module), antt.bytes_of(source)))
        if not value.startswith('record {failures = []'):
            raise Refused(self.syntax_problems(file))
        antt.define(name, 'Parsed', antt.readable(value))
        return name

    def syntax_problems(self, file):
        found = self.problems(file.path, 'syntax', 'syntax_problems', items_term([file]), [])
        shown = [Problem(it.place, it.stage, it.why + ' (in the item that starts there)') for it in found]
        return shown or [Problem([file.path], 'syntax', 'a syntax error between items')]

    def name(self, crate, files, syntax):
        """Resolves the imports, names and headers of the next crate, and returns the term that it did that with."""
        modules, itself = syntax + self.modules, library.crate_term(library.items_of(self.modules), crate.name, ['std'] + crate.dependencies)
        term = '%s %s' % (itself, library.files_term(syntax))
        module = 'Named_' + digest(self.version, crate.name, crate.dependencies, modules)
        if not antt.is_defined(module):
            value = self.evaluate(crate.name + ' items', 'Named', 'named', term, modules)
            if not value.startswith('record {failures = []'):
                found = self.name_problems(crate, term, modules)
                raise Refused([it for problem in found for it in self.with_place(crate, files, itself, problem)])
            antt.define(module, 'Named', antt.readable(value))
        self.modules.append(module)
        return term, modules

    def with_place(self, crate, files, itself, problem):
        """The reference doesn't say which item a macro or a derive refuses."""
        if problem.place:
            return [problem]
        found = self.problems(crate.name + ' one by one', 'names', 'item_problems', '%s %s' % (itself, items_term(files)), self.modules)
        return [it for it in found if it.why == problem.why] or [Problem([crate.name], 'names', problem.why)]

    def name_problems(self, crate, term, modules):
        return self.problems(crate.name + ' names', 'names', 'name_problems', term, modules)

    def start(self, crate, term, modules):
        """Checks the crate that was named last. Returns the futures of its problems."""
        items, (first, end) = library.items_of(self.modules), id_range(self.modules[-1])
        size = max(1, min(MOST_ITEMS, (end - first + JOBS - 1) // JOBS))
        futures = [self.pool.submit(self.name_problems, crate, term, modules)]
        for at in range(first, end, size):
            futures.append(self.pool.submit(self.body_problems, crate, items, list(self.modules), at, min(at + size, end)))
        return futures

    def body_problems(self, crate, items, modules, start, end):
        function = 'body_problems' if IS_STRICT else 'lenient_body_problems'
        try:
            return self.problems('%s bodies %d' % (crate.name, end - start), 'body', function, '%s %d %d' % (items, start, end), modules)
        except antt.Halt:
            raise
        except antt.Stop as stop:
            if end - start == 1:
                path = words_in(antt.evaluate('path', 'List (List ℕ)', 'paths_of %s [ %d ]' % (items, start), modules))
                return [Problem(path, 'tool', 'could not tell: %s' % stop)]
        middle = (start + end) // 2
        return self.body_problems(crate, items, modules, start, middle) + self.body_problems(crate, items, modules, middle, end)


def items_term(files):
    """Each top-level item of these files with its place."""
    pieces = []
    for file in files:
        is_rust = file.path.endswith('.rs')
        for line, item in lexer.items(sources.compiled_text(file)):
            text = item if item.startswith('#!') or not is_rust else sources.RUST + item
            pieces.append('([ text "%s:%d" ], %s),' % (file.path, line, antt.bytes_of(text.encode())))
    return '[ %s ]' % ' '.join(pieces)


def words_in(value):
    """The texts in a printed value, each a list of character codes."""
    texts = re.findall(r'((?:\d+ ∷ )+)\[\]', value)
    return [''.join(chr(int(code)) for code in re.findall(r'\d+', it)) for it in texts]


def problems_in(value, stage):
    found = re.findall(r'([^"]*)"((?:[^"\\]|\\.)*)"', value)
    return [Problem(words_in(place), stage, why) for place, why in found]


def id_range(module):
    text = read_file('%s/%s.antt' % (antt.MODULES, module))
    outside_texts = re.sub(r'"(?:[^"\\]|\\.)*"', '""', text)  # A crate's own source may have the same words.
    first, end = map(int, re.search(r'count = (\d+).*?indexes = .*?count = (\d+)', outside_texts, re.S).groups())
    if end < first:
        raise ValueError('the bodies of %s have the range %d..%d' % (module, first, end))
    return first, end


def known_faults():
    lines = read_file(HERE + '/known-faults').splitlines()
    return {line.strip() for line in lines if line.strip() and not line.startswith('#')}


class Report:
    """What was found of one crate. A crate that nobody asked for is shown only if it is refused."""

    def __init__(self, crate, files=(), problems=(), futures=(), kept=None, note=''):
        self.crate, self.files, self.problems, self.futures, self.kept, self.note = crate, files, list(problems), futures, kept, note

    def show(self, known, used):
        """Prints the report, and says whether the crate passed."""
        for future in self.futures:
            self.problems += future.result()
        if self.futures and not any(it.stage == 'tool' for it in self.problems):
            antt.write(self.kept, json.dumps(self.problems))
        count = 0
        for place, stage, why in self.problems:
            text = '%s: %s: %s' % (' '.join(place), stage, why)
            where = sources.locate(self.files, place)
            is_known = stage == 'body' and text in known  # after another refusal, what depends on the crate can't be checked
            used.update([text] if is_known else [])
            count += not is_known
            print('%s%s%s' % (where + ': ' if where else '', text, ' [known fault of the reference, ignored]' if is_known else ''))
        result = self.note or ('%d problem(s)' % count if count else 'ok')
        print('%s: %s' % (self.crate.name, result), flush=True)
        return result == 'ok'


def check(workspace, wanted):
    packages = crates.read(workspace)
    order = crates.in_order(packages, wanted)
    wanted = set(wanted or crates.members(packages))
    with concurrent.futures.ThreadPoolExecutor(max(1, JOBS - 1)) as pool:  # and one more process that names crates
        checker, reports, refused = Checker(pool), [], set()
        files = {crate.name: sources.read(crate, workspace) for crate in order}
        parsed = {crate.name: [pool.submit(checker.parse, file) for file in files[crate.name]] for crate in order}
        for crate in order:
            named = len(checker.modules)
            report = report_on(checker, crate, files[crate.name], parsed[crate.name], refused, crate.name in wanted)
            if crate.root.endswith('main.rs'):
                # Nothing is named on top of a program. Two of them would both define what the compiler adds to each.
                del checker.modules[named:]
            if report:
                reports.append(report)
        known, used = known_faults(), set()
        passed = [report.show(known, used) for report in reports]
    own = tuple(name + ':' for name in wanted) + tuple(name + '::' for name in wanted)
    for text in sorted(it for it in known - used if it.startswith(own)):
        print('known-faults: no longer seen, remove it: %s' % text)
    return all(passed)


def report_on(checker, crate, files, parsed, refused, is_wanted):
    below = [it for it in crate.dependencies if it in refused]
    if below:
        refused.add(crate.name)
        return Report(crate, note='not checked, since it depends on %s' % ', '.join(below)) if is_wanted else None
    try:
        syntax, problems = [], []
        for future in parsed:
            try:
                syntax.append(future.result())
            except Refused as it:
                problems += it.problems
        if problems:
            raise Refused(problems)
        term, modules = checker.name(crate, files, sorted(syntax))
    except Refused as it:
        refused.add(crate.name)
        return Report(crate, files, it.problems)
    if not is_wanted:
        return None
    kept = '%s/Result_%s.json' % (antt.WORK, digest(checker.modules[-1], IS_STRICT))
    if os.path.exists(kept):
        os.utime(kept)
        return Report(crate, files, [Problem(*it) for it in json.loads(read_file(kept))])
    return Report(crate, files, futures=checker.start(crate, term, modules), kept=kept)


def main(words):
    workspace = os.path.dirname(os.path.dirname(HERE))
    names = []
    while words:
        word = words.pop(0)
        if word == '-v':
            antt.VERBOSE = True
        elif word == '--workspace' and words:
            workspace = os.path.abspath(words.pop(0))
        elif word in ('-h', '--help'):
            print(__doc__.strip())
            return 0
        elif word.startswith('-'):
            print(__doc__.strip(), file=sys.stderr)
            return 2
        else:
            names.append(word)
    if not os.path.exists(antt.ANTT) or not os.path.exists('%s/%s.antt' % (antt.MODULES, LIBRARY[-1])):
        print('error: no toolchain in %s; run tools/rattle-check/setup.sh' % antt.HOME, file=sys.stderr)
        return 2
    for number in (signal.SIGINT, signal.SIGTERM):
        signal.signal(number, lambda *_: antt.stopping.set())
    started = time.time()
    try:
        is_ok = check(workspace, names)
        antt.forget_old(KEPT_SECONDS)
    except (crates.WorkspaceError, sources.Unreadable) as error:
        print('error: %s' % error, file=sys.stderr)
        return 2
    except antt.Stop as stop:
        print('error: could not tell: %s' % stop, file=sys.stderr)
        return 1
    print('rattle-check: %s in %.0f s' % ('nothing refused' if is_ok else 'NOT passed', time.time() - started))
    return 0 if is_ok else 1


if __name__ == '__main__':
    sys.exit(main(sys.argv[1:]))
