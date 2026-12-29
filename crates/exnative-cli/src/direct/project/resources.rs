//! Application resource fields for the literal subset accepted by manifest.rs.
//! Module names become available only after expanding the project sources.
use super::{ApplicationSpec, Lowering, Span, Term, expression};
use crate::wire::Expr;
use std::collections::BTreeMap;

fn charlist(text: &str) -> Term {
    Term::list(text.chars().map(|ch| Term::int(ch as i64)).collect())
}

fn atoms(names: &[String]) -> Term {
    Term::list(names.iter().map(|name| Term::atom(name)).collect())
}

fn field(app: &str, key: &str, term: &Term, span: &Span) -> Result<Expr, String> {
    expression(
        term,
        format!("application_specs.{app}.{key}"),
        span,
        &mut Lowering::default(),
    )
}

pub(super) fn metadata(
    app: &str,
    version: &str,
    dependencies: &[String],
    optional: &[String],
    included: &[String],
    callback: &Option<(String, Term)>,
    span: &Span,
) -> Result<BTreeMap<String, Expr>, String> {
    let start = match callback {
        Some((name, argument)) => Term::Tuple(vec![Term::atom(name), argument.clone()]),
        None => Term::list(vec![]),
    };
    [
        ("description", charlist(app)),
        ("id", Term::list(vec![])),
        ("vsn", charlist(version)),
        ("maxP", Term::atom("infinity")),
        ("maxT", Term::atom("infinity")),
        ("registered", Term::list(vec![])),
        ("included_applications", atoms(included)),
        ("optional_applications", atoms(optional)),
        ("applications", atoms(dependencies)),
        ("mod", start),
        ("start_phases", Term::atom("undefined")),
    ]
    .into_iter()
    .map(|(key, value)| Ok((key.to_owned(), field(app, key, &value, span)?)))
    .collect()
}

pub(super) fn modules(spec: &mut ApplicationSpec, file: String) -> Result<(), String> {
    spec.modules.sort();
    let span = Span {
        file,
        line: 1,
        column: 1,
        end_line: None,
        end_column: None,
    };
    let value = field(&spec.app, "modules", &atoms(&spec.modules), &span)?;
    spec.metadata.insert("modules".to_owned(), value);
    Ok(())
}

// Follow required and included applications to a fixed point. A resource
// found on disk always owns its name. Merely knowing a module's name
// from the release inventory does not supply an application callback.
pub(super) fn add_bundled(graph: &mut super::Graph, file: &str) -> Result<(), String> {
    let mut known = graph
        .paths
        .keys()
        .cloned()
        .collect::<std::collections::BTreeSet<_>>();
    let mut index = 0;
    while index < graph.specs.len() {
        let spec = &graph.specs[index];
        let requested = spec
            .dependencies
            .iter()
            .chain(&spec.included)
            .filter(|app| known.insert((*app).clone()))
            .cloned()
            .collect::<Vec<_>>();
        for name in requested {
            if name == "logger" {
                graph.specs.push(logger(&mut graph.defaults, file.into())?);
            } else if let Some(row) = include_str!("release-resources.tsv")
                .lines()
                .find(|row| row.split_once('\t').is_some_and(|(app, _)| app == name))
            {
                graph.specs.push(resource(row, file, &mut graph.defaults)?);
            }
        }
        index += 1;
    }
    Ok(())
}

fn resource(
    row: &str,
    file: &str,
    env: &mut Vec<super::ApplicationEnv>,
) -> Result<ApplicationSpec, String> {
    let fields: [&str; 6] = row
        .split('\t')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| "invalid bundled application resource")?;
    let [app, version, description, deps, registered, names] = fields;
    let span = Span {
        file: file.into(),
        line: 1,
        column: 1,
        end_line: None,
        end_column: None,
    };
    let atoms_in = |names: &str| {
        names
            .split_terminator(',')
            .map(str::to_owned)
            .collect::<Vec<_>>()
    };
    let dependencies = atoms_in(deps);
    let modules = atoms_in(names);
    let callback = match app {
        "runtime_tools" => Some("runtime_tools"),
        "ssl" => Some("ssl_app"),
        _ => None,
    }
    .map(|module| (module.to_owned(), Term::list(vec![])));
    let mut metadata = metadata(app, version, &dependencies, &[], &[], &callback, &span)?;
    for (key, term) in [
        ("description", charlist(description)),
        ("registered", atoms(&atoms_in(registered))),
        ("modules", atoms(&modules)),
    ] {
        metadata.insert(key.into(), field(app, key, &term, &span)?);
    }
    let start = if let Some((module, argument)) = callback {
        Some(crate::wire::ApplicationStart {
            module,
            argument: field(app, "argument", &argument, &span)?,
        })
    } else {
        None
    };
    let defaults = if app == "crypto" {
        resource_defaults(
            app,
            &span,
            env,
            [
                ("fips_mode", Term::atom("false")),
                ("rand_cache_size", Term::int(896)),
            ],
        )?
    } else {
        BTreeMap::new()
    };
    Ok(ApplicationSpec {
        app: app.into(),
        dependencies,
        modules,
        included: vec![],
        start,
        metadata,
        defaults,
        persisted: BTreeMap::new(),
    })
}

fn resource_defaults(
    app: &str,
    span: &Span,
    env: &mut Vec<super::ApplicationEnv>,
    values: impl IntoIterator<Item = (&'static str, Term)>,
) -> Result<BTreeMap<String, Expr>, String> {
    let mut defaults = BTreeMap::new();
    for (key, value) in values {
        defaults.insert(
            key.to_owned(),
            field(app, &format!("defaults.{key}"), &value, span)?,
        );
        env.push(super::ApplicationEnv {
            app: app.into(),
            key: key.into(),
            value: expression(
                &value,
                format!("application_env.{app}.{key}"),
                span,
                &mut Lowering::default(),
            )?,
        });
    }
    Ok(defaults)
}

// The public Logger resource describes module ownership. The linked code
// comes from ExNative’s own library and the native helper registry.
pub(super) fn logger(
    env: &mut Vec<super::ApplicationEnv>,
    file: String,
) -> Result<ApplicationSpec, String> {
    use crate::wire::ApplicationStart;
    let span = Span {
        file,
        line: 1,
        column: 1,
        end_line: None,
        end_column: None,
    };
    let dependencies = ["kernel", "stdlib", "elixir"].map(str::to_owned).to_vec();
    let modules = [
        "Logger",
        "Logger.App",
        "Logger.Backends.Config",
        "Logger.Backends.Console",
        "Logger.Backends.Handler",
        "Logger.Backends.Internal",
        "Logger.Backends.Supervisor",
        "Logger.Backends.Watcher",
        "Logger.Formatter",
        "Logger.Translator",
        "Logger.Utils",
    ]
    .map(|module| format!("Elixir.{module}"))
    .to_vec();
    let start = ApplicationStart {
        module: "Logger.App".to_owned(),
        argument: field("logger", "argument", &Term::list(vec![]), &span)?,
    };
    let mut properties = metadata(
        "logger",
        crate::ELIXIR_VERSION,
        &dependencies,
        &[],
        &[],
        &Some(("Elixir.Logger.App".to_owned(), Term::list(vec![]))),
        &span,
    )?;
    for (key, term) in [
        (
            "registered",
            Term::list(vec![
                Term::atom("Elixir.Logger"),
                Term::atom("Elixir.Logger.Supervisor"),
            ]),
        ),
        ("modules", atoms(&modules)),
    ] {
        properties.insert(key.into(), field("logger", key, &term, &span)?);
    }
    let defaults = resource_defaults("logger", &span, env, logger_defaults())?;
    Ok(ApplicationSpec {
        app: "logger".to_owned(),
        dependencies,
        modules,
        included: vec![],
        start: Some(start),
        metadata: properties,
        defaults,
        persisted: BTreeMap::new(),
    })
}

/// Logger application defaults shared by standalone entries and the Mix resource.
pub(super) fn logger_defaults() -> impl IntoIterator<Item = (&'static str, Term)> {
    [
        ("utc_log", Term::atom("false")),
        ("truncate", Term::int(8096)),
        (
            "translators",
            Term::list(vec![Term::Tuple(vec![
                Term::atom("Elixir.Logger.Translator"),
                Term::atom("translate"),
            ])]),
        ),
        ("handle_otp_reports", Term::atom("true")),
        ("handle_sasl_reports", Term::atom("false")),
        ("always_evaluate_messages", Term::atom("false")),
        ("compile_time_purge_matching", Term::list(vec![])),
        ("compile_time_application", Term::atom("nil")),
        ("translator_inspect_opts", Term::list(vec![])),
        ("start_options", Term::list(vec![])),
        ("sync_threshold", Term::int(20)),
        ("discard_threshold", Term::int(500)),
        ("discard_threshold_periodic_check", Term::int(30000)),
        ("metadata", Term::list(vec![])),
    ]
}

/// Mirror the loaded kernel, stdlib and elixir resources. No controller
/// should start any of these applications on behalf of the program.
pub(super) fn core(project: &mut crate::wire::Project, span: &Span) -> Result<(), String> {
    let names = |text: &str| text.split(',').map(str::to_owned).collect::<Vec<_>>();
    for row in include_str!(env!("EXN_CORE_APPLICATIONS")).lines() {
        let mut fields = row.split('\t');
        let (Some(app), Some(version), Some(registered), Some(modules), None) = (
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
            fields.next(),
        ) else {
            return Err("invalid core application resource".into());
        };
        if project.application_specs.iter().any(|s| s.app == app) {
            continue;
        }
        let mut modules = names(modules);
        let (description, dependencies, callback) = match app {
            "kernel" => ("ERTS  CXC 138 10", vec![], true),
            "stdlib" => ("ERTS  CXC 138 10", vec!["kernel"], false),
            "elixir" => {
                modules.extend(
                    exnative_expander::modules_table::MODULES
                        .iter()
                        .map(|(name, _, _)| (*name).to_owned()),
                );
                // generate_app.escript sorts filenames before stripping the
                // extension. For example Agent.Server precedes Agent.beam.
                modules.sort_by_cached_key(|name| format!("{name}.beam"));
                ("elixir", vec!["kernel", "stdlib", "compiler"], true)
            }
            _ => return Err(format!("unknown core application {app}")),
        };
        let dependencies = dependencies
            .into_iter()
            .map(str::to_owned)
            .collect::<Vec<_>>();
        let callback = callback.then(|| (app.to_owned(), Term::list(vec![])));
        let mut metadata = metadata(app, version, &dependencies, &[], &[], &callback, span)?;
        for (key, value) in [
            ("description", charlist(description)),
            ("registered", atoms(&names(registered))),
            ("modules", atoms(&modules)),
        ] {
            metadata.insert(key.into(), field(app, key, &value, span)?);
        }
        if !project.applications.iter().any(|name| name == app) {
            project.applications.push(app.into());
        }
        project.application_specs.push(ApplicationSpec {
            app: app.into(),
            dependencies,
            included: vec![],
            start: None,
            modules,
            metadata,
            defaults: BTreeMap::new(),
            persisted: BTreeMap::new(),
        });
    }
    Ok(())
}
