defmodule NativeMapUpdateFrame do
  def main do
    [mode, word | show] = System.argv()
    {pid, ref} = spawn_monitor(__MODULE__, :update, [mode, word])

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {{:badmap, {:invalid, ^word}},
        [{Map, :update, [{:invalid, ^word}, :key, "seed", callback], [file: file, line: line]}]}}
      when is_function(callback) and is_integer(line) and is_list(file) ->
        IO.puts(inspect(callback))
        # The frame is in the Map that the program uses: Elixir's lib/map.ex
        # on BEAM, and ExNative's own frontend/stdlib/map.ex natively. Both
        # name a relative path, and their lines differ. With a third
        # argument, the file itself prints, for check.sh to assert each.
        if show == ["file"] do
          IO.puts(file)
        else
          IO.puts(:lists.suffix(~c"/map.ex", file) and hd(file) != ?/)
        end

        IO.puts(line > 0)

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
