# Calls for checking ExNative's Config against Elixir's (differential.exs).
# Config keeps its state in the process dictionary, so each call runs after
# a setup that writes one combination of options, configuration and imports,
# and the configuration and imports it leaves behind are compared too. The
# files that __import__!/1 evaluates are written to a fresh directory.
defmodule StdlibCalls.Config do
  @opts [nil, {:dev, :host}, {:prod, :rpi}, :weird]
  @configs [nil, [], [app: [k: 1]], [app: [k: [a: 1]], other: [x: 2]], [app: [k: [1]]], :weird]

  def calls do
    dir = Path.join(System.tmp_dir!(), "exnative-config-calls-#{System.unique_integer([:positive])}")
    File.mkdir_p!(Path.join(dir, "sub"))
    files = write_files(dir)
    imports = [nil, [], :disabled, [files.leaf]]

    states =
      for opts <- @opts, config <- @configs, imported <- imports, do: {opts, config, imported}

    values = [1, :v, [a: 2], [b: [c: 3]], [1], [{"s", 1}], %{m: 1}, [], [a: 1, a: 2]]
    roots = [:app, :other, :new, "app", nil]

    config2 =
      for root <- roots, opts <- values ++ [[k: [b: 2]], [k: :replaced], [k: [a: 9]], [z: 1, k: [a: 1]]],
          do: {:config, [root, opts]}

    config3 =
      for root <- roots, key <- [:k, :z, "k"], value <- values, do: {:config, [root, key, value]}

    reads = for app <- [:app, :other, :missing, "app"], do: {:read_config, [app]}
    env = [{:__env__!, []}, {:__target__!, []}]
    imports_calls = for name <- Map.values(files) ++ [Path.join(dir, "missing.exs"), "leaf.exs", :x], do: {:__import__!, [name]}

    stateful =
      for {name, args} <- config2 ++ config3 ++ reads ++ env ++ imports_calls, state <- states,
          do: {name, args, %{setup: setup(state), observe: &observe/0}}

    merges =
      for a <- merge_values(), b <- merge_values(), do: {:__merge__, [[k: a], [k: b]]}

    odd_merges = [
      {:__merge__, [:x, []]},
      {:__merge__, [[], :x]},
      {:__merge__, [[1], [k: 1]]},
      {:__merge__, [[k: 1], [1]]},
      {:__merge__, [[k: [a: 1], k: [b: 2]], [k: [c: 3]]]},
      {:__merge__, [[k: [a: [b: [c: 1]]]], [k: [a: [b: [d: 2]]]]]}
    ]

    stateful ++ merges ++ odd_merges
  end

  defp merge_values, do: [[x: 1], [], [1], %{y: 2}, :atom, [y: 2], [{"s", 1}], [x: 1, x: 2], [x: [y: 1]], [x: [z: 2]]]

  defp write_files(dir) do
    files = %{
      leaf: {"leaf.exs", "import Config\nconfig :app, n: 2, leaf: true\n"},
      nested: {"nested.exs", "import Config\nconfig :app, n: 1\nimport_config \"leaf.exs\"\nconfig :app, n: 3\n"},
      itself: {"self.exs", "import Config\nimport_config \"self.exs\"\n"},
      plain: {"plain.exs", "import Config\n:ok\n"},
      env: {"env.exs", "import Config\nconfig :app, env: config_env(), target: config_target()\n"},
      boom: {"boom.exs", "raise \"boom\"\n"},
      relative: {"sub/rel.exs", "import Config\nimport_config \"../leaf.exs\"\n"}
    }

    for {key, {name, contents}} <- files, into: %{} do
      path = Path.join(dir, name)
      File.write!(path, contents)
      {key, path}
    end
  end

  defp setup({opts, config, imports}) do
    fn ->
      for {key, value} <- [opts: opts, config: config, imports: imports], value != nil,
          do: Process.put({Config, key}, value)
    end
  end

  defp observe, do: {Process.get({Config, :config}), Process.get({Config, :imports})}
end
