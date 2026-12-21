//! Modules available to other files of one compile. Only locally
//! expanded payloads enter this table. A source never sees its own
//! modules until it defines them.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use exnative_syntax::term::Term;

use crate::definitions::{Contract, Expansion, expand_in};
use crate::library::Library;
use crate::state::{Env, Exports, Loader};
use crate::{Expanded, unsupported};

#[derive(Debug)]
struct Module {
    file: String,
    exports: Exports,
    payload: Rc<Term>,
    protocol: Option<Rc<Contract>>,
}

#[derive(Default, Debug)]
pub struct Project {
    discovering: bool,
    modules: BTreeMap<String, Module>,
    queries: Option<Rc<Queries>>,
    settings: Option<Rc<crate::settings::Settings>>,
}

/// Code.ensure_compiled may report a missing module only after
/// accounting for sources which have not finished expansion yet.
#[derive(Debug, Default)]
pub(crate) struct Queries {
    pending: BTreeSet<String>,
    incomplete: bool,
}

impl Queries {
    pub(crate) fn missing(&self, name: &str) -> bool {
        !self.incomplete && !self.pending.contains(name)
    }
}

pub struct Source<'a> {
    pub forms: &'a Term,
    pub file: &'a str,
    pub relative: &'a str,
}

impl Project {
    /// Resolve forward references without relying on the order in which
    /// the directory lists its files. Each round must finish at least
    /// one more source. Files that still require unavailable modules
    /// retain their ordinary unsupported diagnostics in the final pass.
    pub fn prepare(
        library: &Library,
        sources: &[Source<'_>],
        loader: Loader,
        settings: crate::settings::Settings,
    ) -> Expanded<Self> {
        let mut project = Self {
            discovering: true,
            settings: Some(Rc::new(settings)),
            ..Self::default()
        };
        let mut waiting: Vec<_> = sources.iter().collect();
        let mut has_protocol = false;
        let mut changed = BTreeSet::new();
        while !waiting.is_empty() {
            let mut blocked = Vec::new();
            let mut queries = Queries::default();
            let before = waiting.len();
            for source in waiting {
                let Ok(Expansion::Modules { modules, .. }) =
                    project.expand(library, source, loader.clone())
                else {
                    queries.incomplete = true;
                    blocked.push(source);
                    continue;
                };
                has_protocol |= modules.iter().any(|m| m.is_protocol());
                if modules
                    .iter()
                    .any(|m| m.payload.is_err() || m.exports.is_none())
                {
                    queries
                        .pending
                        .extend(modules.iter().map(|m| m.name.clone()));
                    blocked.push(source);
                    continue;
                }
                changed.extend(
                    modules
                        .iter()
                        .filter_map(|m| m.implements().map(str::to_owned)),
                );
                for module in modules {
                    let Some(exports) = module.exports else {
                        return unsupported("a module without exports");
                    };
                    if let Some(other) = project.modules.get(&module.name)
                        && other.file != source.file
                    {
                        return unsupported(format!("duplicate project module {}", module.name));
                    }
                    project.modules.insert(
                        module.name,
                        Module {
                            file: source.file.to_owned(),
                            exports,
                            protocol: module.protocol,
                            payload: Rc::new(module.payload?),
                        },
                    );
                }
                if !project.discovering {
                    project.relink(library, loader.clone(), std::mem::take(&mut changed))?;
                }
            }
            if blocked.len() == before {
                // A negative impl_for result or an Any fallback can become
                // stale in a transitive caller. Let defimpl files finish
                // before allowing attributes or macros to call dispatchers.
                if project.discovering && has_protocol {
                    project.relink(library, loader.clone(), std::mem::take(&mut changed))?;
                    project.discovering = false;
                    waiting = blocked;
                    continue;
                }
                // Allow one final pass with negative answers, then stop
                // if no more modules could be loaded.
                let finalized = project.queries.is_some();
                project.queries = Some(Rc::new(queries));
                if finalized {
                    break;
                }
            } else {
                project.queries = None;
            }
            waiting = blocked;
        }
        if project.queries.is_none() {
            project.queries = Some(Rc::default());
        }
        project.relink(library, loader, changed)?;
        project.discovering = false;
        Ok(project)
    }

    pub fn expand(
        &self,
        library: &Library,
        source: &Source<'_>,
        loader: Loader,
    ) -> Expanded<Expansion> {
        let mut env = Env::new(source.file);
        env.discovering = self.discovering;
        source.relative.clone_into(&mut env.relative_file);
        env.loader = Some(loader);
        env.library = library.clone();
        env.queries = self.queries.clone();
        env.settings = self.settings.clone();
        for (name, module) in &self.modules {
            if module.file != source.file {
                Rc::make_mut(&mut env.loaded).insert(name.clone(), Some(module.exports.clone()));
                if let Some(contract) = &module.protocol {
                    Rc::make_mut(&mut env.protocols).insert(name.clone(), contract.clone());
                    if self.discovering {
                        continue;
                    }
                }
                Rc::make_mut(&mut env.compiled).insert(name.clone(), module.payload.clone());
            }
        }
        expand_in(source.forms, env)
    }
}

impl Project {
    // A consumer can evaluate a protocol call in an attribute before
    // final expansion. Refresh only affected dispatchers, without
    // rerunning module bodies or their compile-time side effects.
    fn relink(
        &mut self,
        library: &Library,
        loader: Loader,
        changed: BTreeSet<String>,
    ) -> Expanded<()> {
        for name in changed {
            let Some(provider) = self.modules.get(&name) else {
                continue;
            };
            let Some(contract) = &provider.protocol else {
                continue;
            };
            let mut env = Env::new(&provider.file);
            env.library = library.clone();
            env.loader = Some(loader.clone());
            env.settings = self.settings.clone();
            let compiled = self
                .modules
                .iter()
                .map(|(k, m)| (k.clone(), m.payload.clone()))
                .collect();
            let linked = contract.build(env, &compiled)?;
            self.modules.get_mut(&name).unwrap().payload = Rc::new(linked.payload?);
        }
        Ok(())
    }
}
