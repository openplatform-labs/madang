"""Rewrites the parts of a `.rs` file that the compiler accepts and its reference front end doesn't know.

In the Rust dialect the compiler takes locks, threads, maps and sets from `std::lang::rust`, whose API differs: `lock` and
`join` give a `Result` there. Its lists are the modules `native` and `names` in upstream's library/std/src/lang/rust.rt.
The comparison traits are replaced too, but the reference uses the lawful ones, which mean the same to it.

`&Path` is a type of its own, `RefPath<'_>`: see `#[ref_form]` in library/std/src/path.rt. So is `&OsStr`.

The reference also lacks some built-in macros (library/core/src/macros.rt), of which only the type matters here.
"""
import lexer

_COLLECTIONS = {'BTreeMap', 'BTreeSet', 'BinaryHeap', 'HashMap', 'HashSet', 'btree_map'}
_UNSIZED = {'Path': ['std', 'path', 'Path'], 'OsStr': ['std', 'ffi', 'OsStr']}
_SAME_MACRO = {'debug_assert': 'assert', 'debug_assert_eq': 'assert_eq', 'debug_assert_ne': 'assert_ne'}
_TEXT_MACROS = {'concat', 'env', 'include_str'}


def rewrite(source):
    """What the reference is to read. Each item stays on its line."""
    tokens, out, at = lexer.tokens(source), [], 0
    unsized = set()  # the names that this file has imported
    while at < len(tokens):
        kind, word = tokens[at]
        end = at + 1
        is_macro = kind == 'name' and tokens[end:end + 1] == [('mark', '!')]
        if (kind, word) == ('name', 'use'):
            end = next((it for it in range(at, len(tokens)) if tokens[it] == ('mark', ';')), len(tokens))
            out.append(_import(tokens[at:end], unsized))
        elif (kind, word) == ('name', 'std'):
            path, end = _path(tokens, at)
            out.append('::'.join(_meaning(path)))
        elif word in unsized and [it for _, it in tokens[end:end + 2]] == [':', ':']:
            out.append(_reference_to(word))
        elif word == '&' and _borrowed(tokens, end)[0] in unsized:
            name, lifetime, end = _borrowed(tokens, end)
            out.append("%s<%s>" % (_reference_to(name), lifetime))
        elif is_macro and word in _TEXT_MACROS and tokens[end + 1:] and tokens[end + 1][1] in ('(', '[', '{'):
            end = lexer.group_end(tokens, end + 1)
            out.append('""' + '\n' * _lines(tokens[at:end]))
        else:
            out.append(_SAME_MACRO.get(word, word) if is_macro else word)
        at = end
    return ''.join(out)


def _lines(tokens):
    return sum(it.count('\n') for _, it in tokens)


def _meaning(path):
    names = [it.split(' as ')[0] for it in path]
    if names[:2] in (['std', 'sync'], ['std', 'thread']):
        return ['std', 'lang', 'rust'] + path[1:]
    if names[:2] == ['std', 'collections'] and len(path) > 2 and names[2] in _COLLECTIONS:
        return ['std', 'lang', 'rust', 'names'] + path[2:]
    return path


def _path(tokens, at):
    """The names of a path that starts here, and where it ends."""
    names = [tokens[at][1]]
    at += 1
    while [it for _, it in tokens[at:at + 2]] == [':', ':'] and tokens[at + 2:] and tokens[at + 2][0] == 'name':
        names.append(tokens[at + 2][1])
        at += 3
    return names, at


def _reference_to(name):
    *module, name = _UNSIZED[name]
    return '::'.join(module + ['Ref' + name])


def _borrowed(tokens, at):
    """The name that follows a `&`, its lifetime, and where it ends."""
    words, lifetime = [], "'_"
    while at < len(tokens) and (not words or words[-1] in (' ', lifetime)):
        kind, word = tokens[at]
        at += 1
        lifetime = word if kind == 'lifetime' else lifetime
        words.append(' ' if kind == 'space' else word)
    return words[-1] if words else '', lifetime, at


def _import(tokens, unsized):
    text = ''.join(it for _, it in tokens)
    words = [it for kind, it in tokens[1:] if kind not in ('space', 'comment')]
    if words[:1] != ['std'] or words.count('{') != words.count('}'):
        return text
    paths = _leaves(words, [])[0]
    unsized.update(name for name, path in _UNSIZED.items() if path in paths)
    meant = [_meaning(path) for path in paths]
    if meant == paths:
        return text
    return 'use {%s}%s' % (', '.join('::'.join(it) for it in meant), '\n' * _lines(tokens))


def _leaves(words, above):
    """Each path that a tree of imports names, and the words after the tree. A path's last name may be `a as b` or `*`."""
    path = list(above)
    while words and words[0] not in (',', '}'):
        word, words = words[0], words[1:]
        if word == '{':
            found = []
            while words[0] != '}':
                more, words = _leaves(words, path)
                found += more
                words = words[1:] if words[0] == ',' else words
            return found, words[1:]
        if word == 'as':
            path[-1] += ' as ' + words[0]
            words = words[1:]
        elif word != ':':
            path.append(word)
    if path[-1:] == ['self'] and len(path) > 1:  # `a::{self}` is `a`
        path.pop()
    elif path[-1].startswith('self as '):
        path[-2:] = [path[-2] + path[-1][len('self'):]]
    return [path], words
