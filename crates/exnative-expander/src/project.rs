//! Modules available to other files of one compile. Only locally
//! expanded payloads enter this table. A source never sees its own
//! modules until it defines them.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use exnative_syntax::term::Term;

use crate::definitions::{Contract, Expansion, expand_in};
use crate::library::Library;
use crate::state::{Env, Exports, ExtraHost, Loader};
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
    host: Option<ExtraHost>,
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

/// Statically collect module/protocol names declared in a source file so a
/// blocked file does not prevent `Code.ensure_loaded?` from answering `false`
/// for unrelated absent optional dependencies on the final pass.
fn collect_declared_modules(
    term: &Term,
    prefix: Option<&str>,
    out: &mut BTreeSet<String>,
    incomplete: &mut bool,
) {
    let Some((Term::Atom(name), _, args)) = crate::meta::triple(term) else {
        return;
    };
    let args = crate::meta::list(args).unwrap_or_default();
    match name.as_str() {
        "__block__" => {
            for item in args {
                collect_declared_modules(item, prefix, out, incomplete);
            }
        }
        "if" | "unless" => {
            if let Some([_, opts]) = args.get(..2) {
                for key in ["do", "else"] {
                    if let Some(branch) = crate::meta::get(opts, key) {
                        collect_declared_modules(branch, prefix, out, incomplete);
                    }
                }
            }
        }
        "for" => {
            if let Some(opts) = args.last()
                && let Some(branch) = crate::meta::get(opts, "do")
            {
                collect_declared_modules(branch, prefix, out, incomplete);
            }
        }
        "defmodule" | "defprotocol" => {
            let Some([alias, opts]) = args.get(..2) else {
                return;
            };
            let full = if let Some(atom) = crate::meta::atom(alias) {
                Some(atom.to_owned())
            } else if let Some((Term::Atom(tag), _, parts)) = crate::meta::triple(alias)
                && tag == "__aliases__"
                && let Some(segments) = crate::meta::list(parts)
            {
                let mut names = Vec::with_capacity(segments.len());
                let mut ok = true;
                for seg in segments {
                    if let Some(a) = crate::meta::atom(seg) {
                        names.push(a);
                    } else {
                        ok = false;
                        break;
                    }
                }
                if ok && !names.is_empty() {
                    let joined = names.join(".");
                    Some(match prefix {
                        Some(p) => format!("{p}.{joined}"),
                        None => format!("Elixir.{joined}"),
                    })
                } else {
                    None
                }
            } else {
                None
            };
            match full {
                Some(module_name) => {
                    out.insert(module_name.clone());
                    if let Some(body) = crate::meta::get(opts, "do") {
                        collect_declared_modules(body, Some(&module_name), out, incomplete);
                    }
                }
                None => *incomplete = true,
            }
        }
        _ => {}
    }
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
        Self::prepare_with_host(library, sources, loader, settings, None)
    }

    /// Give macros the same project resources in discovery and final expansion.
    pub fn prepare_with_host(
        library: &Library,
        sources: &[Source<'_>],
        loader: Loader,
        settings: crate::settings::Settings,
        host: Option<ExtraHost>,
    ) -> Expanded<Self> {
        let settings = Rc::new(settings);
        let initial = settings.snapshot();
        let mut project = Self {
            discovering: true,
            settings: Some(settings.clone()),
            host,
            ..Self::default()
        };
        let mut waiting: Vec<_> = sources.iter().collect();
        let mut has_protocol = false;
        let mut changed = BTreeSet::new();
        while !waiting.is_empty() {
            let mut blocked = Vec::new();
            let mut queries = Queries::default();
            let before = waiting.len();
            let mut published_new = false;
            for source in waiting {
                let Ok(Expansion::Modules { modules, .. }) =
                    project.expand(library, source, loader.clone())
                else {
                    collect_declared_modules(
                        source.forms,
                        None,
                        &mut queries.pending,
                        &mut queries.incomplete,
                    );
                    blocked.push(source);
                    continue;
                };
                has_protocol |= modules.iter().any(|m| m.is_protocol());
                let any_failed = modules
                    .iter()
                    .any(|m| m.payload.is_err() || m.exports.is_none());
                if any_failed {
                    for module in modules {
                        let implemented = module.implements().map(str::to_owned);
                        if let (Ok(payload), Some(exports)) = (module.payload, module.exports) {
                            if let Some(other) = project.modules.get(&module.name)
                                && other.file != source.file
                            {
                                return unsupported(format!(
                                    "duplicate project module {}",
                                    module.name
                                ));
                            }
                            if let Some(protocol) = implemented {
                                changed.insert(protocol);
                            }
                            published_new |= !project.modules.contains_key(&module.name);
                            project.modules.insert(
                                module.name,
                                Module {
                                    file: source.file.to_owned(),
                                    exports,
                                    protocol: module.protocol,
                                    payload: Rc::new(payload),
                                },
                            );
                        } else {
                            queries.pending.insert(module.name);
                        }
                    }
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
            if blocked.len() == before && !published_new {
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
        // Final expansion runs the module bodies again from the initial config.
        settings.restore(initial);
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
        env.host = self.host.clone();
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
        let before = self.settings.as_ref().map(|s| (s, s.snapshot()));
        let result = expand_in(source.forms, env);
        if let Some((settings, snapshot)) = before
            && !matches!(&result, Ok(Expansion::Modules { modules, .. })
                if modules.iter().all(|m| m.payload.is_ok() && m.exports.is_some()))
        {
            settings.restore(snapshot);
        }
        result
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
            env.host = self.host.clone();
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

#[cfg(test)]
mod tests {
    use super::*;
    use exnative_eval::Value;
    use exnative_syntax::parse::{Options, string_to_quoted};

    #[test]
    fn compile_time_cache_is_local_to_one_project_and_one_pass() {
        let forms = string_to_quoted(
            r#"
            defmodule Cache do
              :error = Application.fetch_env(:view, :engines)
              :ok = Application.put_env(:view, :engines, %{heex: :live})
              {:ok, %{heex: :live}} = Application.fetch_env(:view, :engines)
              def engine, do: :live
            end
            "#,
            "cache.ex",
            Options::default(),
        )
        .unwrap();
        let source = Source {
            forms: &forms,
            file: "cache.ex",
            relative: "cache.ex",
        };
        let loader = Loader(Rc::new(|_| None));
        let library = Library::default();
        for _ in 0..2 {
            let project = Project::prepare(
                &library,
                std::slice::from_ref(&source),
                loader.clone(),
                Default::default(),
            )
            .unwrap();
            assert!(project.modules.contains_key("Elixir.Cache"));
            let settings = project.settings.as_ref().unwrap();
            let read = || {
                settings
                    .lookup("fetch_env", &[Value::atom("view"), Value::atom("engines")])
                    .unwrap()
                    .unwrap()
                    .to_term()
            };
            assert_eq!(read(), Some(Term::atom("error")));
            let Expansion::Modules { modules, .. } =
                project.expand(&library, &source, loader.clone()).unwrap()
            else {
                panic!("expected Cache");
            };
            assert!(modules[0].payload.is_ok(), "{:?}", modules[0].payload);
            let cached = read();
            assert!(matches!(cached, Some(Term::Tuple(_))));
            assert!(settings.entries().unwrap().is_empty());

            // A later source can see the cache. If one of its modules
            // cannot finish, the next attempt must see the original value.
            let blocked = string_to_quoted(
                r#"
                defmodule Override do
                  %{heex: :live} = Application.fetch_env!(:view, :engines)
                  :ok = Application.put_env(:view, :engines, nil)
                  nil = Application.get_env(:view, :engines, :absent)
                end
                defmodule Waiting do
                  @engine Unavailable.engine()
                  def engine, do: @engine
                end
                "#,
                "blocked.ex",
                Options::default(),
            )
            .unwrap();
            let blocked = Source {
                forms: &blocked,
                file: "blocked.ex",
                relative: "blocked.ex",
            };
            let Expansion::Modules { modules, .. } =
                project.expand(&library, &blocked, loader.clone()).unwrap()
            else {
                panic!("expected Override and Waiting");
            };
            assert!(modules[0].payload.is_ok(), "{:?}", modules[0].payload);
            assert!(modules[1].payload.is_err());
            assert_eq!(read(), cached);
        }
    }

    #[test]
    fn nested_struct_published_before_enclosing_module_breaks_cross_file_cycle() {
        let query_src = r#"
defmodule CycleQuery do
  defmodule Expr do
    defstruct [:value]
  end

  defmacro build(v), do: CycleBuilder.make(v)

  def sample, do: build(42)
end
"#;
        let builder_src = r#"
defmodule CycleBuilder do
  def make(v) do
    quote do
      %CycleQuery.Expr{value: unquote(v)}
    end
  end
end
"#;
        let query_forms = string_to_quoted(query_src, "query.ex", Options::default()).unwrap();
        let builder_forms =
            string_to_quoted(builder_src, "builder.ex", Options::default()).unwrap();
        let sources = [
            Source {
                forms: &query_forms,
                file: "query.ex",
                relative: "query.ex",
            },
            Source {
                forms: &builder_forms,
                file: "builder.ex",
                relative: "builder.ex",
            },
        ];
        let loader = Loader(Rc::new(|_| None));
        let library = Library::default();
        let project = Project::prepare(
            &library,
            &sources,
            loader.clone(),
            crate::settings::Settings::default(),
        )
        .unwrap();
        for source in &sources {
            let Expansion::Modules { modules, .. } =
                project.expand(&library, source, loader.clone()).unwrap()
            else {
                panic!("expected modules for {}", source.file);
            };
            for module in modules {
                assert!(
                    module.payload.is_ok(),
                    "{} failed: {:?}",
                    module.name,
                    module.payload
                );
            }
        }
    }
}
