# Runs OTP's own lists_SUITE against ExNative's lists on BEAM. The suite's
# test cases are plain functions that crash on failure and need no Common
# Test machinery, so each runs directly, in a fresh process, with its calls
# to lists, and its references to lists functions, pointed at our module.
#
# Left out, each with its reason: the cases for the reverse merges, which
# Erlang's documentation hides and ExNative leaves out (decision 4), and the
# cases that check Erlang's documentation and error formatting rather than
# behavior. Other cases' calls to the reverse merges stay with OTP's lists.
#
# Usage: elixir otp_lists.exs FRONTEND_DIR LISTS_SUITE_ERL [--control|--original]
#
# --original runs the suite against OTP's lists, which must pass it whole;
# --control runs it against a deliberately changed copy of ours, which must
# fail some case.
[frontend, suite | flags] = System.argv()
mode =
  case flags do
    [] -> :ours
    ["--control"] -> :control
    ["--original"] -> :original
  end

# Native code raises badarg reported with argument lines; the suite checks
# the badarg, which is what this stand-in raises.
defmodule :exnative_bif do
  def argument_error(_details), do: :erlang.error(:badarg)
end

defmodule OtpListsSuite do
  @left_out %{
    rmerge: "reverse merges are hidden by Erlang's documentation and left out",
    rumerge: "reverse merges are hidden by Erlang's documentation and left out",
    rkeymerge: "reverse merges are hidden by Erlang's documentation and left out",
    rukeymerge: "reverse merges are hidden by Erlang's documentation and left out",
    doctests: "checks Erlang's documentation examples through shell_docs",
    error_info: "checks the error descriptions BEAM's own lists BIFs attach"
  }

  def left_out, do: @left_out

  def load_ours(frontend, control?) do
    path = Path.join([frontend, "stdlib", "erlang", "lists.ex"])
    source = File.read!(path)

    source =
      if control? do
        from = "do: :erlang.element(n, entry) == key"
        true = String.contains?(source, from)
        String.replace(source, from, "do: :erlang.element(n, entry) === key", global: false)
      else
        source
      end

    [{module, _binary}] = Code.compile_string(source, path)
    module
  end

  # The suite under another name, with every call to lists made to target.
  def load_suite(path, target) do
    {:ok, forms} = :epp.parse_file(String.to_charlist(path), [])
    forms = Enum.map(forms, &retarget(&1, target))
    {:ok, module, binary} = :compile.forms(forms, [:binary, :return_errors, :nowarn_export_all])
    {:module, ^module} = :code.load_binary(module, ~c"lists_SUITE", binary)
    module
  end

  defp retarget({:attribute, line, :module, :lists_SUITE}, _target), do: {:attribute, line, :module, :exnative_lists_SUITE}
  # Calls to the hidden reverse merges stay with OTP's lists, which defines
  # them, so a case that uses one still tests every other call against ours.
  @hidden [:rmerge, :rmerge3, :rumerge, :rumerge3, :rkeymerge, :rukeymerge]

  defp retarget({:remote, _line, {:atom, _l, :lists}, {:atom, _lf, name}} = call, _target) when name in @hidden, do: call
  defp retarget({:remote, line, {:atom, l, :lists}, function}, target), do: {:remote, line, {:atom, l, target}, retarget(function, target)}

  defp retarget({:fun, line, {:function, {:atom, l, :lists}, name, arity}}, target),
    do: {:fun, line, {:function, {:atom, l, target}, name, arity}}

  defp retarget(tuple, target) when is_tuple(tuple), do: tuple |> Tuple.to_list() |> Enum.map(&retarget(&1, target)) |> List.to_tuple()
  defp retarget(list, target) when is_list(list), do: Enum.map(list, &retarget(&1, target))
  defp retarget(other, _target), do: other

  def cases(suite) do
    for {_group, _options, cases} <- suite.groups(), name <- cases, do: name
  end

  # Each case runs in a fresh process; the guard reports a case that never
  # returns instead of hanging the check, under the suite's own time limit.
  def run(suite, name) do
    {pid, ref} =
      spawn_monitor(fn ->
        result =
          try do
            apply(suite, name, [[]])
            :passed
          catch
            kind, reason -> {:failed, {kind, reason}}
          end

        exit({:result, result})
      end)

    receive do
      {:DOWN, ^ref, :process, ^pid, {:result, result}} -> result
      {:DOWN, ^ref, :process, ^pid, reason} -> {:failed, {:died, reason}}
    after
      240_000 ->
        Process.exit(pid, :kill)
        {:failed, :timetrap}
    end
  end
end

target =
  case mode do
    :original -> :lists
    :ours -> OtpListsSuite.load_ours(frontend, false)
    :control -> OtpListsSuite.load_ours(frontend, true)
  end

suite = OtpListsSuite.load_suite(suite, target)
left_out = OtpListsSuite.left_out()
cases = OtpListsSuite.cases(suite)
missing = Map.keys(left_out) -- cases
if missing != [], do: raise("left-out cases no longer in the suite: #{inspect(missing)}")

results =
  for name <- cases, not Map.has_key?(left_out, name) do
    {name, OtpListsSuite.run(suite, name)}
  end

failed = for {name, {:failed, reason}} <- results, do: {name, reason}

for {name, reason} <- failed do
  IO.puts("  #{name}: #{inspect(reason, limit: 12, printable_limit: 200)}")
end

for {name, reason} <- Enum.sort(left_out), do: IO.puts("  left out #{name}: #{reason}")
IO.puts("otp lists_SUITE: #{length(results)} cases, #{length(results) - length(failed)} passed, #{length(failed)} failed")
