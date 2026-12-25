"""The files of one of our crates, and where in them a reported item is."""
import collections, os, re
import dialect

# `module` is its path from the crate's root, and `path` is for the reader.
File = collections.namedtuple('File', 'module path text')


class Unreadable(Exception):
    pass


def read(crate, workspace):
    """The root and each file below it with the same extension, whether or not a `mod` names it."""
    root, extension = os.path.split(crate.root), crate.root[-3:]
    files = {}
    for folder, _, names in sorted(os.walk(root[0])):
        for name in sorted(names):
            path = os.path.join(folder, name)
            if not name.endswith(extension):
                continue
            module = tuple(os.path.relpath(path, root[0])[:-3].split(os.sep))
            if path == crate.root:
                module = ()
            elif extension == '.rs' and module[-1] == 'mod':
                module = module[:-1]
            shown = os.path.relpath(path, workspace)
            if module in files:
                raise Unreadable('%s and %s are the same module' % (files[module].path, shown))
            with open(path, encoding='utf-8') as file:
                files[module] = File(module, shown, file.read())
    return list(files.values())


RUST = '#![dialect(Rust)] '  # a `.rs` root puts its crate in the dialect, which its modules inherit


def compiled_text(file):
    if not file.path.endswith('.rs'):
        return file.text
    return (RUST if not file.module else '') + dialect.rewrite(file.text)


_DECLARES = r'\b(?:fn|struct|enum|trait|type|const|static|mod|macro_rules!)\s+%s\b'


def locate(files, place):
    """The file of `crate::module::item`, with its line if the name is declared once there. An impl has no name but `_`."""
    if re.search(r':\d+$', place[0]):  # it is a line already
        return ''
    words = place[0].split('::')[1:]
    by_module = {file.module: file for file in files}
    length = next((n for n in range(len(words), -1, -1) if tuple(words[:n]) in by_module), None)
    if length is None:
        return ''
    file, names = by_module[tuple(words[:length])], [it for it in words[length:] if it != '_']
    if len(place) > 1:
        pattern = r'\buse\b[^;]*\b%s\b' % re.escape(place[-1])
    elif names:
        pattern = _DECLARES % re.escape(names[-1])
    else:
        return file.path
    found = [file.text.count('\n', 0, it.start()) + 1 for it in re.finditer(pattern, file.text)]
    return '%s:%d' % (file.path, found[0]) if len(found) == 1 else file.path
