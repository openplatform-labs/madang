#!/usr/bin/env python3
"""Compiles this workspace with the real Rattle compiler on x86-64 Linux, without proofs. Needs python 3.11 or later.

  rattle.py build WORKSPACE RATTLE_DIR PROGRAM OUTPUT [OPTION]...   compile a program; OPTION is for `rattle build`, like -O3
  rattle.py tests WORKSPACE OUT                                     turn the cargo tests into plain programs in OUT
  rattle.py run OUT RATTLE_DIR                                      compile and run them, each test in its own process

The crates of WORKSPACE are in crates/. They may depend on crates of another workspace by path, as an extension does on the
platform. Only the tests of WORKSPACE itself are run.
RATTLE_DIR is the rattle folder of a bootstrapped checkout. A panic ends a Rattle process, so a test passes if its
process exits with 0. Rattle guarantees nothing for a build without proofs.
"""
import concurrent.futures, json, pathlib, re, shutil, subprocess, sys, tomllib

LIBRARY = {
    "core": [], "os": ["core"], "access": ["core", "os"], "heap": ["core", "access", "os"], "global": ["core"],
    "alloc": ["core", "global"], "std": ["core", "access", "alloc", "global", "heap", "os"],
}
TEST = re.compile(r"((?:[ \t]*#\[[^\]]*\]\s*)*)[ \t]*#\[test\]\s*((?:#\[[^\]]*\]\s*)*)(?:pub\s+)?fn\s+(\w+)\s*\(\s*\)\s*(->[^{]*)?\{")

SHARED = re.compile(r'#\[path = "([^"]+)"\]\s*(?:pub )?mod (\w+);')


def paths_below(folder):
    """Where the crates are that this one depends on, by name."""
    manifest = tomllib.loads((folder / "Cargo.toml").read_text())
    found = {**manifest.get("dependencies", {}), **manifest.get("dev-dependencies", {})}
    return {name: (folder / it["path"]).resolve() for name, it in found.items()}


def folders_of(workspace):
    """The folder of each crate in `workspace`, and of those that they need from elsewhere."""
    found, waiting = {}, [(path.parent.name, path.parent.resolve()) for path in sorted((workspace / "crates").glob("*/Cargo.toml"))]
    while waiting:
        name, folder = waiting.pop(0)
        if found.setdefault(name, folder) != folder:
            sys.exit(f"two crates are called {name}: {found[name]} and {folder}")
        waiting += [it for it in paths_below(folder).items() if found.get(it[0]) != it[1]]
    return found


def dependencies(folders, crate):
    return list(paths_below(folders[crate]))


def closure(folders, crates, seen):
    for crate in crates:
        if crate not in seen:
            closure(folders, dependencies(folders, crate), seen)
            seen.append(crate)
    return seen


def crates_below(folders, crate, itself=True, copies=None):
    """The crates that a program needs, dependencies first. `copies` is the folder with a copy of each, if those are meant."""
    needed = closure(folders, [*([crate] if itself else []), *dependencies(folders, crate)], [])
    found = []
    for name in needed:
        kind = "rt" if (folders[name] / "src/lib.rt").exists() else "rs"
        place = f"crates/{name}" if copies else folders[name]
        found.append({"name": name, "root": f"{place}/src/lib.{kind}", "dependencies": dependencies(folders, name)})
    return found


def convert(path, module, tests, originals, copies, is_root=False):
    """Makes each test an ordinary public function, and notes how to call it."""
    def replace(found):
        marks, name, result = found[1] + found[2], found[3], found[4] or ""
        body = found.string[found.end():].split("\n}", 1)[0]
        if "ignore" not in marks and "catch_unwind" not in body and '.rs")' not in body:
            # Left out: tests that survive a panic, which ends a Rattle process, and tests that read their own source.
            tests.append({"path": "::".join([*module, name]), "fallible": "Res" in result, "panics": "should_panic" in marks})
        return f"pub fn {name}() {result}{{"

    text = TEST.sub(replace, path.read_text()).replace("#[cfg(test)]\n", "")
    below = path.parent if is_root or path.name == "mod.rs" else path.with_suffix("")
    for outside, child in SHARED.findall(text):  # a file of another crate's tests, as it was before
        _, crate, *rest = (path.parent / outside).resolve().relative_to(copies).parts
        shutil.copy(originals[crate].joinpath(*rest), below / f"{child}.rs")
    text = SHARED.sub(r"mod \2;", text)
    text = re.sub(r"^(\s*)mod (\w+);", r"\1pub mod \2;", text, flags=re.M)
    text = text.replace('env!("CARGO_TARGET_TMPDIR")', '"/tmp"')
    for outside in set(re.findall(r'include_str!\("(\.\./\.\./[^"]+)"\)', text)):  # Rattle reads only below the root's folder
        name = "included_" + pathlib.Path(outside).name
        shutil.copy(path.parent / outside, path.parent / name)
        text = text.replace(f'"{outside}"', f'"{name}"')
    path.write_text(text)
    for child in re.findall(r"^\s*pub mod (\w+);", text, flags=re.M):
        for file in (below / f"{child}.rs", below / child / "mod.rs"):
            if file.exists():
                convert(file, [*module, child], tests, originals, copies)


def generate(workspace, out):
    if out.exists():
        shutil.rmtree(out)
    for folder in ("web/src", "web/shop", "shop"):  # Some tests read the catalogs and the screens.
        if (workspace / folder).exists():
            shutil.copytree(workspace / folder, out / folder, dirs_exist_ok=True)
    if (workspace / "packages").exists():  # And some a module that is a file.
        shutil.copytree(workspace / "packages", out / "packages")
    manifest, folders = [], folders_of(workspace)
    for name, folder in folders.items():
        shutil.copytree(folder, out / "crates" / name, ignore=shutil.ignore_patterns("target"))
    for folder in sorted(path.parent for path in (workspace / "crates").glob("*/Cargo.toml")):
        tests_dir = out / "crates" / folder.name / "tests"
        has_library = bool(list((folder / "src").glob("lib.r?")))
        targets = [t for t in sorted(tests_dir.glob("*")) if t.suffix == ".rs" or (t / "main.rs").exists()] if tests_dir.exists() else []
        for target in targets:
            root = target if target.is_file() else target / "main.rs"
            tests = []
            convert(root, [], tests, folders, out, is_root=True)
            if not tests:
                continue
            arms = "".join(
                f'        "{t["path"]}" => ' + (f'if {t["path"]}().is_err() {{ std::process::exit(1) }}' if t["fallible"] else f'{t["path"]}()') + ",\n"
                for t in tests)
            with root.open("a") as file:
                file.write(f'\nfn main() {{\n    let name = std::env::args().nth(1).unwrap_or_default();\n    match name.as_str() {{\n{arms}        _ => std::process::exit(2),\n    }}\n}}\n')
            manifest.append({
                "name": f"t_{folder.name}_{target.stem}", "root": str(root.relative_to(out)), "tests": tests,
                "crates": crates_below(folders, folder.name, itself=has_library, copies=out),
            })
    (out / "manifest.json").write_text(json.dumps(manifest, indent=1))
    print(f"{len(manifest)} programs, {sum(len(m['tests']) for m in manifest)} tests")


def build(folder, rattle, program, output, options=()):
    """`folder` is what the roots are relative to, if they are."""
    folder = pathlib.Path(folder)
    inputs = [f"{n}={rattle}/library/{n}/src/lib.rt" + "".join("," + d for d in deps) for n, deps in LIBRARY.items()]
    inputs += [f"{c['name']}={folder / c['root']},core,std" + "".join("," + d for d in c["dependencies"]) for c in program["crates"]]
    inputs.append(f"{program['name']}={folder / program['root']},core,std" + "".join("," + c["name"] for c in program["crates"]))
    command = [f"{rattle}/build/rattle", "build", "--unproved", "--crate-name", program["name"], "--output", str(output),
               "--library-crates", ",".join(LIBRARY), *options, *inputs]
    return subprocess.run(command, cwd=rattle, capture_output=True, text=True)


def run_one(out, program, test):
    folder = out / "crates" / program["root"].split("/")[1]
    try:
        done = subprocess.run([out / "bin" / program["name"], test["path"]], cwd=folder, capture_output=True, text=True, errors="replace", timeout=120)
        return (done.returncode != 0) == test["panics"], f"exit {done.returncode}: {(done.stderr or done.stdout)[-400:]}"
    except subprocess.TimeoutExpired:
        return False, "no end after 120 s"


def run(out, rattle):
    (out / "bin").mkdir(exist_ok=True)
    failed = 0
    for program in json.loads((out / "manifest.json").read_text()):
        built = build(out, rattle, program, out / "bin" / program["name"])
        if built.returncode != 0:
            failed += len(program["tests"])
            print(f"{program['name']}: DOES NOT COMPILE\n{(built.stderr + built.stdout)[:1800]}")
            continue
        with concurrent.futures.ThreadPoolExecutor(6) as pool:
            results = list(pool.map(lambda t: (t, *run_one(out, program, t)), program["tests"]))
        bad = [(t, why) for t, ok, why in results if not ok]
        failed += len(bad)
        print(f"{program['name']}: {len(results) - len(bad)}/{len(results)} passed")
        for test, why in bad:
            print(f"  FAILED {test['path']}: {why}")
    print("all passed" if not failed else f"{failed} FAILED")
    return 1 if failed else 0


def build_program(workspace, rattle, name, output, options):
    output.parent.mkdir(parents=True, exist_ok=True)
    program = {"name": name, "root": f"crates/{name}/src/main.rs", "crates": crates_below(folders_of(workspace), name, itself=False)}
    built = build(workspace, rattle, program, output, options)
    print((built.stderr + built.stdout).strip()[:20000])
    return built.returncode


def main(arguments):
    paths = [pathlib.Path(it).resolve() for it in arguments[1:3]]
    if arguments[:1] == ["build"] and len(arguments) >= 5:
        return build_program(*paths, arguments[3], pathlib.Path(arguments[4]).resolve(), arguments[5:])
    if arguments[:1] == ["tests"] and len(arguments) == 3:
        return generate(*paths)
    if arguments[:1] == ["run"] and len(arguments) == 3:
        return run(*paths)
    return __doc__


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
