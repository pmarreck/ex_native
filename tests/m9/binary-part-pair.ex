defmodule NativeActorBinaryPartPair do
  def slice(input, position, length) do
    IO.puts(:erlang.binary_part(input, {position, length}))
  end

  def wrapped(input, position, length) do
    result = slice(input, position, length)
    {result, input}
  end

  def main do
    [route, start, width, input] = System.argv()
    position = String.to_integer(start)
    length = String.to_integer(width)

    {pid, ref} =
      if route == "direct" do
        spawn_monitor(__MODULE__, :slice, [input, position, length])
      else
        spawn_monitor(__MODULE__, :wrapped, [input, position, length])
      end

    receive do
      {:DOWN, ^ref, :process, ^pid, :normal} ->
        IO.puts("normal")

      {:DOWN, ^ref, :process, ^pid,
       {:badarg,
        [
          {:erlang, :binary_part, [^input, {^position, ^length}], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, :slice, 3, [file: _, line: origin]}
          | callers
        ]}} when is_integer(origin) ->
        IO.puts(origin)

        case callers do
          [] -> IO.puts("no caller")

          [{__MODULE__, :wrapped, 3, [file: _, line: caller]}] when is_integer(caller) ->
            IO.puts(caller)
        end

      {:DOWN, ^ref, :process, ^pid, _reason} ->
        IO.puts("unexpected exit reason")
    after
      1000 -> raise "expected binary_part process termination"
    end
  end
end
