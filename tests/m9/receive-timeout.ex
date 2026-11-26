defmodule NativeActorReceiveTimeout do
  def main do
    [mode, argument] = System.argv()
    timeout = String.to_integer(argument)

    {pid, ref} =
      case mode do
        "wait" -> spawn_monitor(__MODULE__, :wait, [timeout])
        "selective" -> spawn_monitor(__MODULE__, :selective, [timeout])
        "wrapped" -> spawn_monitor(__MODULE__, :wrapped, [timeout])
        "primed" -> spawn_monitor(__MODULE__, :primed, [timeout])
        "called" -> spawn_monitor(__MODULE__, :with_call, [timeout])
        "called-wrapped" -> spawn_monitor(__MODULE__, :called_wrapper, [timeout])
        "called-primed" -> spawn_monitor(__MODULE__, :called_primed, [timeout])
        "tail-call" -> spawn_monitor(__MODULE__, :tail_call, [timeout])
        "multiple" -> spawn_monitor(__MODULE__, :multiple_arms, [timeout])
      end

    receive do
      {:DOWN, ^ref, :process, ^pid, {:timeout_value, frames}} ->
        IO.puts("timeout_value")
        Enum.each(frames, &print_frame/1)

      {:DOWN, ^ref, :process, ^pid, :normal} ->
        IO.puts(":normal")

      {:DOWN, ^ref, :process, ^pid, :error} ->
        IO.puts(":error")
    after
      3000 -> raise("missing timeout process exit")
    end
  end

  def wait(timeout) do
    receive do
    after
      timeout -> IO.puts("timed out")
    end
  end

  def selective(timeout) do
    receive do
      :ready -> "matched before timeout validation"
    after
      timeout -> "timed out"
    end
  end

  def wrapped(timeout) do
    result = selective(timeout)
    IO.puts(result)
  end

  def primed(timeout) do
    send(self(), :ready)
    wrapped(timeout)
  end

  def with_call(timeout) do
    receive do
      :ready ->
        IO.puts("called in message arm")
        :received
    after
      timeout -> :timed_out
    end
  end

  def called_wrapper(timeout) do
    result = with_call(timeout)
    IO.puts(result)
  end

  def called_primed(timeout) do
    send(self(), :ready)
    called_wrapper(timeout)
  end

  def tail_call(timeout) do
    receive do
      :ready -> IO.puts("tail call in message arm")
    after
      timeout -> :timed_out
    end
  end

  def multiple_arms(timeout) do
    receive do
      :ready ->
        IO.puts("called among multiple arms")
        :received

      :other -> IO.puts("tail call among multiple arms")
    after
      timeout -> :timed_out
    end
  end

  defp print_frame({__MODULE__, function, 1, [file: file, line: line]})
       when is_list(file) and is_integer(line) do
    IO.puts(function)
    IO.puts(List.to_string(file))
    IO.puts(line)
  end
end
