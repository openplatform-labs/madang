"""Removes what a front-end check of other crates doesn't need from the library: comments, contracts and bodies.

Signatures, types, macros, `const fn`s and functions that return `impl ..` stay, as their callers depend on them.
Without this, resolving `std`'s names takes 17 GB (upstream's reference/stage0/README.md).
"""
import re
import lexer

# The words that start a contract's clause, as in upstream's compiler/syntax/specs/Lookahead.antt.
_CLAUSES = {'requires', 'ensures', 'always', 'canceled', 'panics_only_if', 'spec', 'total_if'}
_CLOSED_BY = {'(': ')', '[': ']', '{': '}'}


def strip(source):
    items = [it for it in lexer.tokens(source) if it[0] != 'comment']
    out, at = [], 0
    while at < len(items):
        kind, text = items[at]
        end = _macro_end(items, at)
        if end:
            out += [it for _, it in items[at:end]]
            at = end
        elif kind == 'name' and text == 'fn' and _kind_after(items, at + 1) == 'name':
            head, body, at = _function(items, at)
            out += head
            if body is not None:
                keeps = _is_const(out[:-len(head)]) or _returns_impl(head)
                out += body if keeps else ['{ loop {} }']
        else:
            out.append(text)
            at += 1
    return re.sub(r'\n\s*\n+', '\n', ''.join(out))


def _next(items, at):
    while at < len(items) and items[at][0] == 'space':
        at += 1
    return at


def _kind_after(items, at):
    at = _next(items, at)
    return items[at][0] if at < len(items) else None


def _macro_end(items, at):
    """Where the macro call or `macro_rules!` ends whose `!` is at `at`."""
    if items[at] != ('mark', '!') or at == 0 or items[at - 1][0] != 'name':
        return None
    at = _next(items, at + 1)
    if at < len(items) and items[at][0] == 'name':
        at = _next(items, at + 1)
    return lexer.group_end(items, at) if at < len(items) and items[at][1] in _CLOSED_BY else None


def _is_const(before):
    for word in reversed([it for it in before if it.strip()][-6:]):
        if word == 'const':
            return True
        if word not in ('unsafe', 'extern', 'async', 'final') and not word.startswith('"'):
            return False
    return False


def _function(items, at):
    """The words of a function without its contract, those of its body if it has one, and where it ends."""
    head = []
    while True:
        kind, text = items[at]
        if kind == 'mark' and text in '([':
            end = lexer.group_end(items, at)
            head += [it for _, it in items[at:end]]
        elif kind == 'mark' and text == ';':
            return head + [text], None, at + 1
        elif kind == 'mark' and text == '{':
            end = lexer.group_end(items, at)
            group = [it for _, it in items[at:end]]
            clause = _clause_start(head)
            if clause is not None:
                del head[clause:]
            elif _is_argument(head):
                head += group
            else:
                return head, group, end
        else:
            head.append(text)
            end = at + 1
        at = end


def _is_argument(head):
    """Whether a `{` after these words starts a const generic argument."""
    last = next(it for it in reversed(head) if it.strip())
    return last == '<' or last == ',' and 'where' not in head


def _clause_start(head):
    """Where a clause starts, if a `{` after these words opens it. Else it opens the body."""
    places = [index for index, it in enumerate(head) if it.strip()]
    words = [head[index] for index in places]
    if len(words) > 2 and words[-1] == ':' and words[-3] == 'ghost':
        return places[-3]
    if len(words) > 1 and words[-2] == 'for' and words[-1].startswith('"'):
        return places[-2]
    for back in (1, 2, 3):
        named = words[len(words) - back + 1:] if back > 1 else []
        if len(words) >= back and words[-back] in _CLAUSES and all(re.match(r'\*$|\w+$', it) for it in named):
            return places[-back]
    return None


def _returns_impl(head):
    words = [it for it in head if it.strip()]
    for index, word in enumerate(words):
        if word == '>' and index and words[index - 1] == '-':
            result = words[index:]
            return 'impl' in result[:result.index('where')] if 'where' in result else 'impl' in result
    return False
