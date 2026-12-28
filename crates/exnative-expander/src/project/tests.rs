use super::*;
use exnative_eval::Value;
use exnative_syntax::parse::{Options, string_to_quoted};

#[test]
fn only_project_services_are_known_to_be_absent_during_expansion() {
    for (target, allowed) in [
        ("OptionalService", true),
        (":init", false),
        ("Logger", false),
        ("Other", false),
    ] {
        let text = format!(
            r#"
        defmodule OptionalService do
          defmacro running do
            :erlang.whereis({target})
          end
        end
        defmodule Consumer do
          require OptionalService
          :undefined = OptionalService.running()
          :undefined = :erlang.whereis({target})
        end
        "#
        );
        let file = "service.ex";
        let forms = string_to_quoted(&text, file, Options::default()).unwrap();
        let source = Source {
            forms: &forms,
            file,
            relative: file,
        };
        let lib = Library::default();
        let loader = Loader(Rc::new(|_| None));
        let project = Project::prepare(
            &lib,
            std::slice::from_ref(&source),
            loader.clone(),
            Default::default(),
        )
        .unwrap();
        let result = project.expand(&lib, &source, loader);
        let Expansion::Modules { mut modules, .. } = result.unwrap() else {
            panic!("expected modules")
        };
        assert_eq!(modules.len(), 2);
        let consumer = modules.pop().unwrap();
        assert_eq!(consumer.name, "Elixir.Consumer");
        modules.pop().unwrap().payload.unwrap();
        if allowed {
            consumer.payload.unwrap();
        } else {
            let reason = consumer.payload.unwrap_err();
            assert!(
                format!("{reason:?}").contains("whereis"),
                "{target}: {reason:?}"
            );
        }
    }
}

#[test]
fn dependency_macros_see_no_listener_before_application_startup() {
    let dep = "/app/deps/view/lib/listener.ex";
    let app = "/app/lib/page.ex";
    let listener = string_to_quoted(
        r#"
        defmodule View.Listener do
          defmacro inactive do
            :erlang.whereis(View.Listener) == :undefined
          end
        end
        "#,
        dep,
        Options::default(),
    )
    .unwrap();
    let page = string_to_quoted(
        r#"
        defmodule Page do
          require View.Listener
          true = View.Listener.inactive()
        end
        "#,
        app,
        Options::default(),
    )
    .unwrap();
    let sources = [
        Source {
            file: app,
            relative: "lib/page.ex",
            forms: &page,
        },
        Source {
            file: dep,
            relative: "lib/listener.ex",
            forms: &listener,
        },
    ];
    let lib = Library::default();
    let loader = Loader(Rc::new(|_| None));
    let settings = crate::settings::Settings::default().with_packages(vec![
        ("/app".into(), "app".into(), "1".into()),
        ("/app/deps/view".into(), "view".into(), "1".into()),
    ]);
    let project = Project::prepare(&lib, &sources, loader.clone(), settings).unwrap();
    assert!(project.modules.contains_key("Elixir.Page"));
    let Expansion::Modules { modules, .. } = project.expand(&lib, &sources[0], loader).unwrap()
    else {
        panic!("expected a project module")
    };
    assert_eq!(modules.len(), 1);
    assert!(modules[0].payload.is_ok(), "{:?}", modules[0].payload);
}

#[test]
fn dependency_reads_its_own_readme_during_expansion() {
    let file = "/app/deps/view/lib/docs.ex";
    let forms = string_to_quoted(
        r#"
        defmodule Docs do
          @external_resource "README.md"
          @moduledoc @external_resource |> File.read!() |> String.split("<!-- MDOC !-->") |> Enum.fetch!(1)
          "parent" = File.read!("/app/README.md")
        end
        "#,
        file,
        Options::default(),
    ).unwrap();
    let source = Source {
        forms: &forms,
        file,
        relative: "lib/docs.ex",
    };
    let settings = crate::settings::Settings::default().with_packages(vec![
        ("/app".into(), "app".into(), "1".into()),
        ("/app/deps/view".into(), "view".into(), "1".into()),
    ]);
    let loader = Loader(Rc::new(|name| match name {
        "/app/deps/view/README.md" => Some("intro<!-- MDOC !-->docs".into()),
        "/app/README.md" | "README.md" => Some("parent".into()),
        _ => None,
    }));
    let lib = Library::default();
    let project = Project::prepare(
        &lib,
        std::slice::from_ref(&source),
        loader.clone(),
        settings,
    )
    .unwrap();
    assert!(project.modules.contains_key("Elixir.Docs"));
    assert!(matches!(
        project.expand(&lib, &source, loader).unwrap(),
        Expansion::Modules { .. }
    ));
}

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
    let builder_forms = string_to_quoted(builder_src, "builder.ex", Options::default()).unwrap();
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
