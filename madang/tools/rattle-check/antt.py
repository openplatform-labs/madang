"""Runs AnTT on the project `Build` in $RATTLE_CHECK_HOME/work, each step in a process of its own.

A module of that project holds one value. A later step imports the modules that it needs.
This is a port of the parts of upstream's bootstrap/modules.sh and reference/stage0/stage0.sh that a check uses.
"""
import contextlib, fcntl, itertools, os, re, subprocess, threading, time

_here = os.path.dirname(os.path.abspath(__file__))
with open(os.path.join(_here, 'default-home')) as _file:  # relative to the workspace
    HOME = os.path.abspath(os.environ.get('RATTLE_CHECK_HOME') or os.path.join(_here, '../..', _file.read().strip()))
ANTT = HOME + '/target/release/antt'
REFERENCE = HOME + '/repo/rattle/reference'
CACHE = HOME + '/antt-cache'
WORK = HOME + '/work'
MODULES = WORK + '/src'

MOST_MEMORY_KIB = 7 * 2**20  # for one process
LEAST_FREE_DISK = 3 * 2**30  # macOS adds swap files, and stops working when the disk is full

VERBOSE = False
stopping = threading.Event()  # set by a signal: every process ends and none starts
_lock = threading.Lock()
_steps = itertools.count()


class Stop(Exception):
    """AnTT gave no answer. This says nothing about the source that was to be checked."""


class Halt(Stop):
    """No other step would give one either."""


def imports():
    with open(REFERENCE + '/stage0/imports', encoding='utf-8') as file:
        return file.read()


def run(label, arguments, threads=2):
    """The output of one AnTT process, which may use only so much memory and disk."""
    if stopping.is_set():
        raise Halt('stopped by a signal')
    command = [ANTT] + arguments + ['-j', str(threads)]
    environment = dict(os.environ, LC_ALL='C', ANTT_CACHE_DIR=CACHE)
    process = subprocess.Popen(command, cwd=WORK, env=environment, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
    outputs = []
    reader = threading.Thread(target=lambda: outputs.extend(process.communicate()))
    reader.start()
    started, most, failure = time.time(), 0, None
    while reader.is_alive():
        most = max(most, _memory_kib(process.pid))
        if stopping.is_set():
            failure = Halt('stopped by a signal')
        elif most > MOST_MEMORY_KIB:
            failure = Stop('took more than %d GiB of memory' % (MOST_MEMORY_KIB >> 20))
        elif free_disk() < LEAST_FREE_DISK:
            failure = Halt('less than %d GiB of disk is free' % (LEAST_FREE_DISK >> 30))
        if failure:
            process.kill()
            break
        reader.join(0.25)
    reader.join()
    if VERBOSE:
        print('    %5.1f s %4.1f GB  %s' % (time.time() - started, most / 2**20, label), flush=True)
    if failure:
        raise failure
    if process.returncode:
        raise Stop('antt exited with %d: %s' % (process.returncode, outputs[1].decode(errors='replace').strip()[-1500:]))
    return outputs[0].decode('utf-8')


def _memory_kib(pid):
    shown = subprocess.run(['ps', '-o', 'rss=', '-p', str(pid)], capture_output=True, text=True).stdout.strip()
    return int(shown) if shown else 0


def free_disk():
    status = os.statvfs(HOME)
    return status.f_bavail * status.f_frsize


def evaluate(label, type_, term, modules=(), header=''):
    """The normal form of a term that may name the values of these modules, and what the header imports."""
    name = 'Step_%016x' % (os.getpid() << 32 | next(_steps))
    define(name, type_, '(%s)' % term, modules, header)
    try:
        return run(label, ['nf', '--whole', '--step-limit', '400000000000', '--memory-limit', '256GiB', 'src/%s.antt' % name, 'value'])
    finally:
        forget([name])


def define(name, type_, term, modules=(), header=''):
    """Makes a term the value of a module."""
    text = imports() + header + ''.join('from Build.%s use value as %s\n' % (it, it) for it in modules)
    install(name, text + 'abbrev pub value : %s\nvalue = %s\n' % (type_, term.replace('\n', '')))


def install(name, text):
    write('%s/%s.antt' % (MODULES, name), text)
    with _listed_modules() as names:
        if name not in names:
            names.append(name)


def is_defined(name):
    """Marks the module as used, so that `forget_old` keeps it."""
    try:
        os.utime('%s/%s.antt' % (MODULES, name))
        return True
    except FileNotFoundError:
        return False


def forget(names):
    with _listed_modules() as listed:
        listed[:] = [it for it in listed if it not in names]
    for name in names:
        for path in ('%s/%s.antt' % (MODULES, name), '%s/Build.%s.oantt' % (CACHE, name)):
            with contextlib.suppress(FileNotFoundError):
                os.remove(path)


def forget_old(seconds):
    """Drops what checks have kept but not used for this long. The library's modules have no hash in their names."""
    kept = re.compile(r'\w+_[0-9a-f]{16}\.(antt|json)$')
    forget([name[:-len('.antt')] for name in os.listdir(MODULES) if kept.match(name) and _is_old(MODULES, name, seconds)])
    for name in os.listdir(WORK):
        if kept.match(name) and _is_old(WORK, name, seconds):
            with contextlib.suppress(FileNotFoundError):
                os.remove(os.path.join(WORK, name))


def _is_old(folder, name, seconds):
    try:
        return time.time() - os.stat(os.path.join(folder, name)).st_mtime > seconds
    except FileNotFoundError:  # another check has just removed its own step
        return False


@contextlib.contextmanager
def _listed_modules():
    """The names in the project's header, which are written back. Several checks may share the project."""
    path = MODULES + '/Lib.antt'
    with _lock, open(WORK + '/lock', 'w') as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        with open(path, encoding='utf-8') as file:
            names = [line.split()[-1] for line in file if line.strip()]
        before = list(names)
        yield names
        if names != before:
            write(path, ''.join('pub mod %s\n' % it for it in names))


def write(path, text):
    """Another process sees all of the file or none of it."""
    new = '%s.%d.%d.new' % (path, os.getpid(), threading.get_ident())
    with open(new, 'w', encoding='utf-8') as file:
        file.write(text)
    os.replace(new, path)


# Terms.

def list_of(terms):
    return ''.join('%s ∷ ' % it for it in terms) + '[]'


def texts(words):
    return list_of('text "%s"' % it for it in words)


def bytes_of(source):
    if not source:
        return '[]'
    rows = (source[at:at + 64] for at in range(0, len(source), 64))
    return 'joined [ ' + ' '.join('[ %s ],' % ', '.join(map(str, row)) for row in rows) + ' ]'


_LEVELS = re.compile(r' \{s = [^{}]*\}')
_SPELLED = dict({str(code): chr(code) for code in range(32, 127)}, **{'10': '\\n', '34': '\\"', '92': '\\\\'})


def readable(value):
    """A printed value as a term that AnTT reads fast: no levels, and `104 ∷ 105 ∷` as `text "hi" ++`."""
    out, run_, held, last = [], [], None, ''

    def flush():
        if run_:
            out.append('text "%s" ++ ' % ''.join(run_))
            run_.clear()

    for word in _LEVELS.sub('', value).split(' '):
        if held is not None:
            if word == '∷':
                run_.append(_SPELLED[held])
                held, last = None, word
                continue
            flush()
            out.append(held + ' ')
            held = None
        bare = word.lstrip('(')
        opens = len(bare) != len(word)
        if bare in _SPELLED and (opens or last in ('∷', '=')):
            if opens:
                flush()
                out.append(word[:len(word) - len(bare)])
            held = bare
        else:
            flush()
            out.append(word + ' ')
        last = word
    flush()
    if held is not None:
        out.append(held)
    return ''.join(out)
