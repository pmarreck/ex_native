# Profile the frontend's project frame generation and summarize the frame.
#
# Usage: elixir -r FRONTEND/capture.exs ... -r FRONTEND/exchange.exs \
#          frontend-profile.exs FRONTEND PROJECT FRAME OUTPUT_DIR
#
# Writes call-time.txt (functions with the most own time) and frame-sizes.txt
# (encoded bytes by module and by function).
[frontend, project, frame, out] = System.argv()
Code.require_file("project.exs", frontend)
File.mkdir_p!(out)

{microseconds, result} =
  :timer.tc(fn ->
    :tprof.profile(fn -> ExNative.Frontend.Exchange.write(project, frame) end, %{type: :call_time, report: :return})
  end)

entries =
  case result do
    {_return, {:call_time, entries}} -> entries
    {_return, entries} when is_list(entries) -> entries
  end

rows =
  entries
  |> Enum.flat_map(fn {module, function, arity, calls} ->
    for {_pid, count, time} <- List.wrap(calls), do: {{module, function, arity}, count, time}
  end)
  |> Enum.group_by(&elem(&1, 0), fn {_, count, time} -> {count, time} end)
  |> Enum.map(fn {mfa, values} ->
    {mfa, values |> Enum.map(&elem(&1, 0)) |> Enum.sum(), values |> Enum.map(&elem(&1, 1)) |> Enum.sum()}
  end)
  |> Enum.sort_by(&elem(&1, 2), :desc)

total = rows |> Enum.map(&elem(&1, 2)) |> Enum.sum()
call_lines =
  for {{m, f, a}, count, time} <- Enum.take(rows, 60) do
    :io_lib.format("~10.3f s ~6.2f% ~12B  ~ts", [time / 1_000_000, 100 * time / max(total, 1), count, Exception.format_mfa(m, f, a)])
  end
File.write!(Path.join(out, "call-time.txt"), [
  "profiled wall seconds: #{microseconds / 1_000_000}\n",
  "measured own seconds: #{total / 1_000_000}\n" | Enum.map(call_lines, &[&1, "\n"])
])

<<"EXNF", 2::16, files_size::32, _files::binary-size(files_size), _size::32, payload::binary>> = File.read!(frame)
%{"functions" => functions} = JSON.decode!(payload)
sized = Enum.map(functions, fn function -> {function["module"], function["name"], function["arity"], byte_size(JSON.encode!(function))} end)
by_module =
  sized
  |> Enum.group_by(&elem(&1, 0), &elem(&1, 3))
  |> Enum.map(fn {module, sizes} -> {module, length(sizes), Enum.sum(sizes)} end)
  |> Enum.sort_by(&elem(&1, 2), :desc)
module_lines = for {module, count, bytes} <- Enum.take(by_module, 40), do: "#{bytes}\t#{count}\t#{module}\n"
function_lines =
  for {module, name, arity, bytes} <- sized |> Enum.sort_by(&elem(&1, 3), :desc) |> Enum.take(40),
      do: "#{bytes}\t#{module}.#{name}/#{arity}\n"
File.write!(Path.join(out, "frame-sizes.txt"), [
  "functions: #{length(sized)}\nencoded bytes: #{sized |> Enum.map(&elem(&1, 3)) |> Enum.sum()}\n\n",
  "bytes\tfunctions\tmodule\n", module_lines, "\nbytes\tfunction\n", function_lines
])
IO.puts("profiled #{length(sized)} functions in #{microseconds / 1_000_000} s")
