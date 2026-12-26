#!/usr/bin/env python3
"""The crates of a Cargo workspace, as Rattle's tools need them.

usage: python3 -I crates.py WORKSPACE [CRATE]...
Prints `NAME ROOT DEPENDENCY...` for each of these crates (default: all of the workspace) and each crate below them,
dependencies first. Those below may be in another workspace, as the platform is for an extension.
"""
import collections, json, os, subprocess, sys

Crate = collections.namedtuple('Crate', 'name root dependencies')
ROOTS = ['lib.rt', 'lib.rs', 'main.rt', 'main.rs']


class WorkspaceError(Exception):
    pass


def read(workspace):
    """Every member and what they depend on, by name. Cargo reads the manifests, since this machine's Python has no TOML
    parser."""
    command = ['cargo', 'metadata', '--format-version', '1', '--offline']
    result = subprocess.run(command, cwd=workspace, capture_output=True, text=True)
    if result.returncode:
        raise WorkspaceError(result.stderr.strip())
    found = json.loads(result.stdout)
    members = set(found['workspace_members'])
    return {package['name']: dict(package, is_member=package['id'] in members) for package in found['packages']}


def members(packages):
    return [name for name, package in packages.items() if package['is_member']]


def crate_of(package):
    name, source = package['name'], os.path.join(os.path.dirname(package['manifest_path']), 'src')
    roots = [path for path in (os.path.join(source, root) for root in ROOTS) if os.path.exists(path)]
    if len(roots) != 1:
        found = ', '.join(map(os.path.basename, roots)) or 'none'
        raise WorkspaceError('%s: a Rattle crate has one root in src/ (%s), found: %s' % (name, ', '.join(ROOTS), found))
    dependencies = [it for it in package['dependencies'] if it['kind'] is None]
    for it in dependencies:
        if not it.get('path') or it['rename']:
            raise WorkspaceError('%s: the dependency %s is not a plain path dependency' % (name, it['name']))
    return Crate(name, roots[0], sorted(it['name'] for it in dependencies))


def in_order(packages, wanted):
    """These crates and all below them, each after its dependencies. The order is the same for the same request."""
    done, open_, order = set(), [], []

    def visit(name):
        if name in done:
            return
        if name in open_:
            raise WorkspaceError('the crates depend on each other in a circle: ' + ' -> '.join(open_ + [name]))
        if name not in packages:
            raise WorkspaceError('no crate named %s, only: %s' % (name, ', '.join(sorted(packages))))
        open_.append(name)
        crate = crate_of(packages[name])
        for dependency in crate.dependencies:
            visit(dependency)
        open_.pop()
        done.add(name)
        order.append(crate)

    for name in sorted(wanted or members(packages)):
        visit(name)
    return order


if __name__ == '__main__':
    if len(sys.argv) < 2:
        sys.exit(__doc__.strip())
    try:
        for crate in in_order(read(sys.argv[1]), sys.argv[2:]):
            print(crate.name, crate.root, *crate.dependencies)
    except WorkspaceError as error:
        sys.exit('error: %s' % error)
