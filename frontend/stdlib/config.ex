Code.require_file("../kernel_conditionals.exs", __DIR__)

defmodule ExNative.Std.Config do
  @moduledoc false
  import Kernel, except: [if: 2, and: 2]
  import ExNative.Frontend.KernelConditionals, only: [if: 2, and: 2]
  # ExNative's own Config (decision 0010), written from Elixir's documented
  # behavior and observed results, and verified against Elixir's Config on
  # BEAM. The frontend exports it as Config. Configuration files run with
  # their state in the process dictionary, under the keys Elixir's
  # Config.Reader and ExNative's runtime loader set: {Config, :opts} holds
  # the environment and target, {Config, :config} the configuration so far,
  # and {Config, :imports} the imported files, or :disabled.
  #
  # config_env/0, config_target/0 and import_config/1 are macros that Elixir's
  # compiler expands into calls to __env__!/0, __target__!/0 and
  # __import__!/1, which are therefore part of the API. __eval__!/2,3, which
  # only Elixir's Config.Reader calls, is not (docs/plan_context/own-stdlib.md).

  @no_context "could not set configuration via Config. This usually means you are trying to execute a " <>
                "configuration file directly, instead of reading it with Config.Reader"

  @imports_disabled "import_config/1 is not enabled for this configuration file. Some configuration files do " <>
                      "not allow importing other files as they are often copied to external systems"

  def config(root_key, opts) when is_atom(root_key) and is_list(opts) do
    if not Keyword.keyword?(opts) do
      raise ArgumentError, "config/2 expected a keyword list, got: #{inspect(opts)}"
    end

    put_config(__merge__(get_config!(), [{root_key, opts}]))
  end

  def config(root_key, key, opts) when is_atom(root_key) and is_atom(key), do: config(root_key, [{key, opts}])

  def read_config(app) when is_atom(app), do: get_config!()[app]

  def __env__!, do: elem(get_opts!(), 0)

  def __target__!, do: elem(get_opts!(), 1)

  # Each application's keys merge into the configuration so far. A key's new
  # value replaces the old one unless both are keyword lists, which merge the
  # same way.
  def __merge__(config1, config2) when is_list(config1) and is_list(config2) do
    Keyword.merge(config1, config2, fn _app, app1, app2 -> Keyword.merge(app1, app2, &deep_merge/3) end)
  end

  defp deep_merge(_key, value1, value2) do
    if Keyword.keyword?(value1) and Keyword.keyword?(value2),
      do: Keyword.merge(value1, value2, &deep_merge/3),
      else: value2
  end

  # The file is read before anything else is checked, and evaluated with its
  # own name, so import_config/1 inside it resolves paths from its directory.
  # The configuration itself is not checked here: a config call in the file
  # raises if there is none.
  def __import__!(file) when is_binary(file) do
    contents = File.read!(file)

    case Process.get({Config, :imports}) do
      nil ->
        raise @no_context

      :disabled ->
        raise @imports_disabled

      imports ->
        if :lists.member(file, imports) do
          raise ArgumentError, "attempting to load configuration #{Path.relative_to_cwd(file)} recursively"
        end

        Process.put({Config, :imports}, [file | imports])
        Code.eval_string(contents, [], file: file)
    end
  end

  defp get_config! do
    case Process.get({Config, :config}) do
      nil -> raise @no_context
      config -> config
    end
  end

  defp put_config(config), do: Process.put({Config, :config}, config)

  defp get_opts! do
    case Process.get({Config, :opts}) do
      nil -> raise @no_context
      opts -> opts
    end
  end
end
