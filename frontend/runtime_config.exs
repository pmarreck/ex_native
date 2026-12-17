Code.require_file("parser.exs", __DIR__)

defmodule ExNative.Frontend.RuntimeConfig do
  @moduledoc false
  alias ExNative.Frontend.OriginalMacroEvidence
  alias ExNative.Frontend.Parser
  # Builds a module that evaluates config/runtime.exs natively before the
  # entry runs, as `mix run` does before running a project.
  #
  # Mix reads the script with Config.Reader.read!/2 (Config.__eval__!/3)
  # under the build's environment and target with imports disabled. Each
  # `config` call deep-merges its keys into the configuration accumulated so
  # far (Config.__merge__/2), and Mix then deep-merges each key's result
  # into the application's current environment (Mix.Tasks.Loadconfig's
  # hydrate_apps/1). Both merges work key by key: a key's new value replaces
  # the old one unless both are keyword lists, which merge recursively.
  #
  # Native programs read the application environment by literal application
  # and key, so the generated module keeps one accumulator per literal key:
  # each `config` call becomes a deep merge into the process dictionary
  # cells of its keys, and load/0 merges every accumulated key into the
  # application environment. Keeping keys apart keeps each value's type to
  # what the script stores under that key; one accumulated keyword list
  # would hold the union of every value. The script still runs with Config
  # imported, so config_env/0 and config_target/0 work.
  #
  # A config call must name its application and keys literally and appear
  # where its value is unused; anything else is reported as unsupported.

  @module ExNative.RuntimeConfig

  def module, do: @module

  # Return the compiled loader and the stock macro events attributed to its definitions.
  def build(path, applications) do
    source = File.read!(path)
    body = Parser.string_to_quoted!(source, [file: path, columns: true], :application)

    with {:ok, body, keys} <- rewrite(body) do
      keys = keys |> Enum.uniq() |> Enum.filter(fn {app, _key} -> app in applications end)
      quoted = loader(body, keys, Mix.env(), Mix.target())
      {[{@module, binary}], trace} =
        OriginalMacroEvidence.capture(fn -> Code.compile_quoted(quoted, path) end)

      origins =
        trace
        |> OriginalMacroEvidence.definitions(@module, binary, quoted, path)
        |> OriginalMacroEvidence.by_function(@module)

      {:ok, binary, origins}
    end
  rescue
    # Source errors apply even when the entry never reads configuration.
    error in Parser.MissingElse -> reraise error, __STACKTRACE__
    error -> {:error, Exception.message(error)}
  end

  defp loader(body, keys, env, target) do
    hydrations =
      for {app, key} <- keys do
        quote do
          case Process.delete({unquote(@module), unquote(app), unquote(key)}) do
            nil ->
              :ok

            {value} ->
              current = Application.get_env(unquote(app), unquote(key))
              Application.put_env(unquote(app), unquote(key), deep_merge(unquote(key), current, value),
                persistent: true)
          end
        end
      end

    quote do
      defmodule unquote(@module) do
        @moduledoc false

        def load do
          Process.put({Config, :opts}, {unquote(env), unquote(target)})
          Process.put({Config, :imports}, :disabled)
          result = script()
          Process.delete({Config, :opts})
          Process.delete({Config, :imports})

          # Config uses the script's value only when no config call ran.
          configured = Process.delete({unquote(@module), :configured})

          case :erlang.andalso(configured == nil, :erlang.andalso(is_list(result), result != [])) do
            true ->
              :erlang.error(RuntimeError.exception(
                "config/runtime.exs returned its configuration as a value, which native programs cannot apply; use config calls instead"
              ))

            false -> :ok
          end

          unquote_splicing(hydrations)
          :ok
        end

        defp script do
          unquote(body)
        end

        # Config.__merge__/2 merges an application's keys with this.
        defp deep_merge(_key, value1, value2) do
          case :erlang.andalso(Keyword.keyword?(value1), Keyword.keyword?(value2)) do
            true -> Keyword.merge(value1, value2, &deep_merge/3)
            false -> value2
          end
        end
      end
    end
  end

  # Rewrites config calls in statement positions and collects their keys.
  defp rewrite(body) do
    {body, keys} = statement(body, [])

    case find_config(body) do
      nil -> {:ok, body, keys}
      meta -> unsupported(meta, "a config call whose value is used")
    end
  catch
    {:unsupported, reason} -> {:error, reason}
  end

  defp statement({:__block__, meta, items}, keys) do
    {items, keys} = Enum.map_reduce(items, keys, &statement/2)
    {{:__block__, meta, items}, keys}
  end

  defp statement({kind, meta, [condition, branches]}, keys)
       when kind in [:if, :unless] and is_list(branches) do
    {branches, keys} =
      Enum.map_reduce(branches, keys, fn {name, branch}, keys ->
        {branch, keys} = statement(branch, keys)
        {{name, branch}, keys}
      end)

    {{kind, meta, [condition, branches]}, keys}
  end

  defp statement({kind, meta, [subject, [do: clauses]]}, keys) when kind == :case do
    {clauses, keys} = clauses(clauses, keys)
    {{kind, meta, [subject, [do: clauses]]}, keys}
  end

  defp statement({:cond, meta, [[do: clauses]]}, keys) do
    {clauses, keys} = clauses(clauses, keys)
    {{:cond, meta, [[do: clauses]]}, keys}
  end

  defp statement(node, keys) do
    case config_call(node) do
      nil -> {node, keys}
      {meta, args} -> config(args, meta, keys)
    end
  end

  defp clauses(clauses, keys) do
    Enum.map_reduce(clauses, keys, fn {:->, meta, [patterns, body]}, keys ->
      {body, keys} = statement(body, keys)
      {{:->, meta, [patterns, body]}, keys}
    end)
  end

  defp config_call({:config, meta, args}) when is_list(args) and length(args) in [2, 3],
    do: {meta, args}

  defp config_call({{:., _, [{:__aliases__, _, [:Config]}, :config]}, meta, args})
       when is_list(args) and length(args) in [2, 3],
       do: {meta, args}

  defp config_call(_node), do: nil

  defp find_config(body) do
    {_, found} =
      Macro.prewalk(body, nil, fn
        node, nil ->
          case config_call(node) do
            {meta, _args} -> {node, meta}
            nil -> {node, nil}
          end

        node, found ->
          {node, found}
      end)

    found
  end

  # config(app, key, value) and config(app, key: value, ...) merge each key's
  # value into its accumulator. Values are evaluated first, in order, as the
  # call's arguments are.
  defp config([app, key, value], meta, keys) when is_atom(app) do
    case literal_key(key) do
      {:ok, key} -> {merges(app, [{key, value}]), [{app, key} | keys]}
      :error -> unsupported(meta, "a config/3 call whose key is not a literal atom or alias")
    end
  end

  defp config([app, opts], meta, keys) when is_atom(app) and is_list(opts) do
    names = for {key, _value} <- opts, do: key

    cond do
      not Enum.all?(opts, &match?({key, _} when is_atom(key), &1)) ->
        unsupported(meta, "a config/2 call whose options are not a literal keyword list")

      length(Enum.uniq(names)) != length(names) ->
        unsupported(meta, "a config/2 call with a repeated key")

      true ->
        {merges(app, opts), Enum.map(names, &{app, &1}) ++ keys}
    end
  end

  defp config(_args, meta, _keys),
    do: unsupported(meta, "a config call whose application is not a literal atom")

  defp merges(app, pairs) do
    values = Enum.map(pairs, fn {key, value} -> {key, value, Macro.unique_var(:runtime_value, __MODULE__)} end)
    bindings = for {_key, value, var} <- values, do: quote(do: unquote(var) = unquote(value))

    merges =
      for {key, _value, var} <- values do
        cell = quote(do: {unquote(@module), unquote(app), unquote(key)})

        quote do
          case Process.get(unquote(cell)) do
            nil -> Process.put(unquote(cell), {unquote(var)})
            {previous} -> Process.put(unquote(cell), {deep_merge(unquote(key), previous, unquote(var))})
          end
        end
      end

    flag = quote(do: Process.put({unquote(@module), :configured}, true))
    {:__block__, [], bindings ++ merges ++ [flag, :ok]}
  end

  defp literal_key(key) when is_atom(key), do: {:ok, key}

  defp literal_key({:__aliases__, _, parts}) do
    if Enum.all?(parts, &is_atom/1) and hd(parts) != :__MODULE__,
      do: {:ok, Module.concat(parts)},
      else: :error
  end

  defp literal_key(_key), do: :error

  defp unsupported(meta, what),
    do: throw({:unsupported, "line #{Keyword.get(meta, :line, "?")} has #{what}"})
end
