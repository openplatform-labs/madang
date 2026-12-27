//! From the files to the models and the screens of the program.
//!
//! The rules can only be checked against models, and the models need their rules. So the models are declared twice: first
//! without rules, to check against, and then with what the check has made of them.

mod names;
mod parts;
mod screens;

use crate::fault::{Fault, Faults, lines};
use crate::read::{Package, reaches, read};
use mbase::{Error, Res};
use mkernel::script::Judge;
use mkernel::{Builder, Registry};
use mui::{Channels, Module, Screens};
use std::collections::BTreeSet;

/// The program that the files are added to.
pub struct Base<'m> {
    pub modules: &'m [Module],
    /// Their names, as `needs` gives them.
    pub names: &'m [&'m str],
}

/// Why a module can't be switched off.
pub const REACTS: &str = "다른 문서가 바뀌면 따라 적는 규칙이 있어 중지할 수 없습니다. 중지한 동안의 변화가 이 모듈의 문서에서 빠집니다.";

pub type Found<T> = Result<T, Vec<Fault>>;

/// `packages` have been read without a fault, and stand behind those that they need. All that is wrong with the models,
/// or then with the screens, comes back at once.
pub fn declare(base: &Base<'_>, packages: &[Package]) -> Found<(Registry, Channels)> {
    let nothing = |_: &mut Builder| Ok(());
    let plain = whole(mui::declare_models(base.modules, nothing))?;
    names::check(base, &plain, packages)?;
    let sketch = whole(mui::declare_models(base.modules, |b: &mut Builder| {
        for package in packages {
            parts::sketch(package, b)?;
        }
        Ok(())
    }))?;
    let mut faults = Vec::new();
    for package in packages.iter().filter(|it| it.is_off && it.reacts()) {
        let mut own = Faults::of(&package.head);
        own.add(package.head.line, REACTS);
        faults.extend(own.list);
    }
    let registry = mui::declare_models(base.modules, |b: &mut Builder| {
        b.judge(judge(base));
        for package in packages {
            let mut own = Faults::of(&package.head);
            parts::declare(package, &sketch, b, &mut own)?;
            faults.extend(own.list);
        }
        Ok(())
    });
    if !faults.is_empty() {
        return Err(faults);
    }
    let registry = whole(registry)?;
    let channels = mui::declare_screens(base.modules, &registry, |s: &mut Screens| {
        for package in packages {
            let mut own = Faults::of(&package.head);
            screens::declare(package, &registry, s, &mut own);
            faults.extend(own.list);
        }
    });
    if !faults.is_empty() {
        return Err(faults);
    }
    Ok((registry, whole(channels)?))
}

/// Declares the files once more, on nothing, to see whether that would work.
fn judge(base: &Base<'_>) -> Judge {
    let modules = base.modules.to_vec();
    let names: Vec<String> = base.names.iter().map(|name| name.to_string()).collect();
    Box::new(move |files: &[(String, bool)]| {
        let names: Vec<&str> = names.iter().map(|name| name.as_str()).collect();
        let base = Base {
            modules: &modules,
            names: &names,
        };
        let texts: Vec<String> = files.iter().map(|(text, _)| text.clone()).collect();
        let tried = read_all(&texts).and_then(|packages| {
            let mut packages = packages;
            for (package, (_, is_off)) in packages.iter_mut().zip(files) {
                package.is_off = *is_off;
            }
            declare(&base, &sort(&base, packages)?)
        });
        tried
            .map(|_| ())
            .map_err(|faults| Error::Invalid(lines(&faults)))
    })
}

/// What only the program itself has noticed. It names the place, but not the line.
fn whole<T>(result: Res<T>) -> Found<T> {
    result.map_err(|error| {
        let text = error.to_string();
        let lines = text.lines().map(|line: &str| Fault {
            module: String::new(),
            rule: String::new(),
            file: String::new(),
            line: 0,
            text: line.to_string(),
        });
        lines.collect()
    })
}

/// Puts each package behind those that it needs.
pub fn sort(base: &Base<'_>, packages: Vec<Package>) -> Found<Vec<Package>> {
    let mut faults = Vec::new();
    let mut known: BTreeSet<String> = BTreeSet::new();
    for package in &packages {
        let mut own = Faults::of(&package.head);
        if !known.insert(package.head.name.clone()) {
            own.add(package.head.line, "같은 이름의 모듈이 둘입니다.");
        }
        for (name, lowest) in &package.head.needs {
            if let Some(text) = missing(base, &packages, name, lowest) {
                own.add(package.head.line, &text);
            }
        }
        faults.extend(own.list);
    }
    if !faults.is_empty() {
        return Err(faults);
    }
    let mut left = packages;
    let mut sorted: Vec<Package> = Vec::new();
    while !left.is_empty() {
        let is_ready = |package: &Package| {
            let mut files = package
                .head
                .needs
                .iter()
                .filter(|(_, lowest)| !lowest.is_empty());
            files.all(|(name, _)| sorted.iter().any(|done| full_name(done) == *name))
        };
        let Some(place) = left.iter().position(is_ready) else {
            for package in &left {
                let mut own = Faults::of(&package.head);
                own.add(package.head.line, "서로를 필요로 하는 모듈이 있습니다.");
                faults.extend(own.list);
            }
            return Err(faults);
        };
        let next = left.remove(place);
        sorted.push(next);
    }
    Ok(sorted)
}

fn full_name(package: &Package) -> String {
    format!("{}/{}", package.head.maker, package.head.name)
}

fn missing(base: &Base<'_>, packages: &[Package], name: &str, lowest: &str) -> Option<String> {
    if lowest.is_empty() {
        let is_there = base.names.contains(&name);
        return (!is_there).then(|| format!("{name}: 이 마당에 없는 모듈입니다."));
    }
    match packages.iter().find(|package| full_name(package) == name) {
        Some(found) if reaches(&found.head.version, lowest) => None,
        Some(found) => Some(format!(
            "{name} {lowest}이(가) 필요하지만 {}이(가) 있습니다.",
            found.head.version
        )),
        None => Some(format!("{name}이(가) 없습니다.")),
    }
}

/// From the texts of the files to the program.
pub fn load(base: &Base<'_>, texts: &[String]) -> Found<(Registry, Channels)> {
    declare(base, &sort(base, read_all(texts)?)?)
}

/// Whether the names in them exist is checked only if all of them can be read, since one line that nobody understands
/// would make many others look wrong.
pub fn read_all(texts: &[String]) -> Found<Vec<Package>> {
    let (mut packages, mut found) = (Vec::new(), Vec::new());
    for text in texts {
        let mut faults = Faults::default();
        packages.push(read(text, &mut faults));
        found.extend(faults.list);
    }
    if found.is_empty() {
        Ok(packages)
    } else {
        Err(found)
    }
}
