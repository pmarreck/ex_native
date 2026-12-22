# Generates a Mix project that calls the Erlang translation oracle's cases
# through ExNative's normal project path, so the same OTP and fixture
# modules can be compiled natively and compared with BEAM.
#
# Usage: elixir native_oracle.exs FIXTURE_DIR PROJECT_DIR [MANIFEST]
#
# The oracle in oracle.exs runs translated modules on BEAM, which shows the
# translation is faithful but not that the native backend compiles it. Here
# each Erlang function gets an entry, NativeOracle.<module>__<name>__<arity>/0,
# that inspects the result of every oracle call to it that returns normally
# on BEAM. Calls that raise, and results whose printed form is not
# reproducible across runs, such as PIDs, references, and functions, are
# left out. With a manifest, a file of entry names, main/0 runs those
# entries in order; without one, main/0 runs every entry.
[fixtures, project | rest] = System.argv()
Code.require_file("cases.exs", fixtures)

defmodule NativeOracle.Generator do
  @fixture_modules [:translation_basics, :translation_effects]

  def run(fixtures, project, manifest) do
    File.mkdir_p!(Path.join(project, "lib"))
    File.mkdir_p!(Path.join(project, "src"))

    for module <- @fixture_modules do
      File.cp!(Path.join(fixtures, "#{module}.erl"), Path.join([project, "src", "#{module}.erl"]))
    end

    File.cp!(Path.join(fixtures, "case_funs.ex"), Path.join([project, "lib", "case_funs.ex"]))

    true = Code.prepend_path(compile_fixtures(fixtures, project))

    File.write!(Path.join(project, "mix.exs"), """
    defmodule NativeOracle.MixProject do
      use Mix.Project

      def project, do: [app: :native_oracle, version: "0.1.0", erlc_paths: ["src"]]
    end
    """)

    entries = entries(ErlangTranslationCases.calls())
    names = Enum.map(entries, &elem(&1, 0))
    selected = if manifest, do: read_manifest(manifest, names), else: names
    File.write!(Path.join([project, "lib", "native_oracle.ex"]), source(entries, selected))
    File.write!(Path.join(project, "entries.txt"), Enum.map_join(names, "", &"#{&1}\n"))
    IO.puts("native oracle: #{length(names)} entries, #{Enum.sum(Enum.map(entries, &length(elem(&1, 1))))} calls, #{length(selected)} in main")
  end

  # BEAM copies of the fixtures decide which calls return, kept apart from
  # the ebin Mix builds.
  defp compile_fixtures(fixtures, project) do
    ebin = Path.join(project, "oracle_ebin")
    File.mkdir_p!(ebin)

    for module <- @fixture_modules do
      {:ok, _} = :compile.file(String.to_charlist(Path.join(fixtures, "#{module}.erl")), [:debug_info, outdir: String.to_charlist(ebin)])
    end

    ebin
  end

  # One entry per function, holding the calls that return a reproducible
  # value on BEAM, in the oracle's order.
  def entries(modules) do
    for {module, calls} <- modules,
        {name, args} <- calls,
        returns_reproducibly?(module, name, args),
        reduce: %{} do
      acc -> Map.update(acc, {module, name, length(args)}, [args], &[args | &1])
    end
    |> Enum.sort()
    |> Enum.map(fn {{module, name, arity}, calls} -> {entry_name(module, name, arity), {module, name}, Enum.reverse(calls)} end)
    |> Enum.map(fn {entry, target, calls} -> {entry, Enum.map(calls, &{target, &1})} end)
  end

  def entry_name(module, name, arity), do: "#{module}__#{name}__#{arity}"

  defp returns_reproducibly?(module, name, args) do
    task =
      Task.async(fn ->
        try do
          {:ok, apply(module, name, args)}
        catch
          _class, _reason -> :raised
        end
      end)

    case Task.yield(task, 10_000) || Task.shutdown(task, :brutal_kill) do
      {:ok, {:ok, value}} -> reproducible?(value)
      _ -> false
    end
  end

  defp reproducible?(value) when is_pid(value) or is_reference(value) or is_port(value) or is_function(value), do: false
  defp reproducible?(value) when is_list(value), do: list_reproducible?(value)
  defp reproducible?(value) when is_tuple(value), do: value |> Tuple.to_list() |> Enum.all?(&reproducible?/1)
  defp reproducible?(value) when is_map(value), do: Enum.all?(value, fn {k, v} -> reproducible?(k) and reproducible?(v) end)
  defp reproducible?(_value), do: true

  defp list_reproducible?([head | tail]), do: reproducible?(head) and list_reproducible?(tail)
  defp list_reproducible?([]), do: true
  defp list_reproducible?(tail), do: reproducible?(tail)

  defp read_manifest(path, names) do
    known = MapSet.new(names)

    for line <- File.read!(path) |> String.split("\n"),
        entry = String.trim(line),
        entry != "" and not String.starts_with?(entry, "#") do
      MapSet.member?(known, entry) || raise "manifest entry #{entry} is not an oracle function with returning calls"
      entry
    end
  end

  defp source(entries, selected) do
    functions =
      for {entry, calls} <- entries do
        body =
          Enum.map_join(calls, "\n", fn {{module, name}, args} ->
            arguments = Enum.map_join(args, ", ", &(&1 |> Macro.escape() |> Macro.to_string()))
            options =
              if entry in ["proplists__to_map__1", "translation_effects__map_ops__2", "uri_string__parse__1"],
                do: ", custom_options: [sort_maps: true]",
                else: ""
            "    IO.inspect(#{call(module, name, arguments)}#{options})"
          end)

        "  def #{entry} do\n#{body}\n  end\n"
      end

    main = Enum.map_join(selected, "\n", &"    #{&1}()")

    """
    # Erlang translation cases for the native and reference compilers.
    defmodule NativeOracle do
      def main do
    #{main}
        :ok
      end

    #{Enum.join(functions, "\n")}end
    """
  end

  # get_keys has no ordering contract. Keep every element including duplicates.
  defp call(:proplists, :get_keys, arguments), do: ":lists.sort(:proplists.get_keys(#{arguments}))"
  # Set enumeration order depends on VM atom allocation. Sorting retains duplicates.
  defp call(:sets, :to_list, arguments), do: ":lists.sort(:sets.to_list(#{arguments}))"

  # Compare every key and value without relying on a VM's atom creation order.
  defp call(:sets, name, arguments)
       when name in [:add_element, :del_element, :filter, :from_list, :intersection, :subtract, :union] do
    ":lists.sort(:maps.to_list(:sets.#{name}(#{arguments})))"
  end


  # Elixir treats module.unquote(...) as unquoting even when the name is quoted.
  defp call(module, name, arguments) when name in [:unquote, :unquote_splicing],
    do: "apply(#{inspect(module)}, #{inspect(name)}, [#{arguments}])"

  defp call(module, name, arguments) do
    text = Atom.to_string(name)
    name = if Regex.match?(~r/\A[a-z_][a-zA-Z0-9_]*[?!]?\z/, text), do: text, else: inspect(text)
    "#{inspect(module)}.#{name}(#{arguments})"
  end
end

NativeOracle.Generator.run(fixtures, project, List.first(rest))
