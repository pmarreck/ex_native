defmodule NativeActorBinaryPartUnion do
  def main do
    [arity, route, kind, start, width, input] = System.argv()
    subject = if kind == "binary", do: input, else: {:invalid, input}
    position = String.to_integer(start)
    length = String.to_integer(width)

    {pid, ref} =
      case {arity, route} do
        {"two", "direct"} -> spawn_monitor(__MODULE__, :slice_two, [subject, position, length])
        {"two", "wrapped"} -> spawn_monitor(__MODULE__, :wrap_two, [subject, position, length])
        {"three", "direct"} -> spawn_monitor(__MODULE__, :slice_three, [subject, position, length])
        {"three", "wrapped"} -> spawn_monitor(__MODULE__, :wrap_three, [subject, position, length])
      end

    receive do
      {:DOWN, ^ref, :process, ^pid, :normal} ->
        IO.puts("normal")

      {:DOWN, ^ref, :process, ^pid,
       {:badarg,
        [
          {:erlang, :binary_part, [^subject, {^position, ^length}], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, :slice_two, 3, [file: _, line: origin]}
          | callers
        ]}} when is_integer(origin) ->
        report(:slice_two, origin, callers)

      {:DOWN, ^ref, :process, ^pid,
       {:badarg,
        [
          {:erlang, :binary_part, [^subject, ^position, ^length], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, :slice_three, 3, [file: _, line: origin]}
          | callers
        ]}} when is_integer(origin) ->
        report(:slice_three, origin, callers)

      {:DOWN, ^ref, :process, ^pid, _reason} ->
        IO.puts("unexpected exit reason")
    after
      1000 -> raise "expected binary_part process termination"
    end
  end

  def slice_two(input, position, length), do: IO.puts(:erlang.binary_part(input, {position, length}))
  def slice_three(input, position, length), do: IO.puts(binary_part(input, position, length))

  def wrap_two(input, position, length) do
    result = slice_two(input, position, length)
    {result, input}
  end

  def wrap_three(input, position, length) do
    result = slice_three(input, position, length)
    {result, input}
  end

  defp report(function, origin, callers) do
    IO.puts(function)
    IO.puts(origin)

    case callers do
      [] -> IO.puts("no caller")
      [{__MODULE__, caller, 3, [file: _, line: line]}] when is_integer(line) ->
        IO.puts(caller)
        IO.puts(line)
    end
  end
end
