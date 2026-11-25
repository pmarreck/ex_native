defmodule NativeMapKeyArgument do
  def main do
    [api, mode, word] = System.argv()
    value = if mode == "map", do: %{{:entry, "present"} => 1}, else: {:bad, word}
    key = {:entry, word}

    {pid, ref} =
      case api do
        "kernel" -> spawn_monitor(__MODULE__, :kernel_key, [value, key])
        "map" -> spawn_monitor(__MODULE__, :map_key, [value, key])
        "wrapped" -> spawn_monitor(__MODULE__, :wrapper, [value, key])
      end

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {{:badmap, {:bad, ^word}},
        [
          {:erlang, :is_map_key, [^key, {:bad, ^word}], [error_info: %{module: :erl_erts_errors}]},
          {__MODULE__, function, 2, [file: _, line: line]} | callers
        ]}} when is_integer(line) ->
        IO.puts(function)
        IO.puts(line)
        case callers do
          [] -> IO.puts("no caller")
          [{__MODULE__, :wrapper, 2, [file: _, line: caller]}] when is_integer(caller) -> IO.puts(caller)
        end

      {:DOWN, ^ref, :process, ^pid, :normal} ->
        IO.puts("normal")
    after
      1000 -> raise "missing typed map-key exit"
    end
  end

  def kernel_key(value, key), do: is_map_key(value, key)
  def map_key(value, key), do: Map.has_key?(value, key)
  def erlang_key(value, key), do: :erlang.is_map_key(key, value)

  def wrapper(value, key) do
    result = erlang_key(value, key)
    {result, key}
  end
end
