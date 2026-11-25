defmodule NativeMapUpdateFrame do
  def main do
    [mode, word] = System.argv()
    {pid, ref} = spawn_monitor(__MODULE__, :update, [mode, word])

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {{:badmap, {:invalid, ^word}},
        [{Map, :update, [{:invalid, ^word}, :key, "seed", callback], [file: file, line: line]}]}}
      when is_function(callback) and is_integer(line) and is_list(file) ->
        IO.puts(inspect(callback))
        IO.puts(file)
        IO.puts(line)

      {:DOWN, ^ref, :process, ^pid, :normal} ->
        IO.puts("normal")
    after
      1000 -> raise "missing Map.update exit arguments"
    end
  end

  def update(mode, word) do
    value = if mode == "map", do: %{key: word}, else: {:invalid, word}
    Map.update(value, :key, "seed", &__MODULE__.print/1)
  end

  def print(value) do
    IO.puts(value)
    value
  end
end
