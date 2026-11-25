defmodule NativeMapKey do
  def rescue_key do
    [mode, word] = System.argv()
    try do
      _ = update(mode, word)
      IO.puts("updated")
    rescue
      exception in KeyError ->
        IO.puts(inspect(exception))
        IO.puts(Exception.message(exception))
    end
  end

  def monitor_key do
    [mode, word] = System.argv()
    {pid, ref} = spawn_monitor(__MODULE__, :update, [mode, word])

    receive do
      {:DOWN, ^ref, :process, ^pid, {{:badkey, key}, [{__MODULE__, :update, 2, [file: _, line: line]}]}} when is_integer(line) ->
        IO.puts(inspect(key))
        IO.puts(line)
      {:DOWN, ^ref, :process, ^pid, :normal} ->
        IO.puts("updated")
    after
      3000 ->
        raise("missing the map update exit")
    end
  end

  def update("binary", word) do
    map = %{"present" => 1}
    %{map | word => 2}
  end

  def update("tuple", word) do
    map = %{{:entry, "present"} => 1}
    %{map | {:entry, word} => 2}
  end
end
