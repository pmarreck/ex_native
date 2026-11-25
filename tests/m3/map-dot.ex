defmodule NativeDotRecord do
  defstruct text: "", status: :ok
end

defmodule NativeMapDot do
  def main do
    [mode, value] = System.argv()
    IO.inspect(read(mode, value))
  end

  def rescued do
    [mode, value] = System.argv()

    try do
      IO.inspect(read(mode, value))
    rescue
      exception in KeyError ->
        IO.inspect(exception, custom_options: [sort_maps: true])
        IO.puts(Exception.message(exception))

      exception in BadMapError ->
        IO.inspect(exception)
        IO.puts(Exception.message(exception))
    end
  end

  def caught do
    [mode, value] = System.argv()

    try do
      IO.inspect(read(mode, value))
    catch
      :error, reason -> IO.inspect(reason, custom_options: [sort_maps: true])
    end
  end

  def monitored do
    [mode, value] = System.argv()
    {pid, reference} = spawn_monitor(fn -> IO.inspect(read(mode, value)) end)

    receive do
      {:DOWN, ^reference, :process, ^pid, :normal} ->
        IO.puts("normal")

      {:DOWN, ^reference, :process, ^pid,
       {reason, [{__MODULE__, :read, 2, [file: _file, line: line]} | _]}}
      when is_integer(line) ->
        IO.inspect(reason, custom_options: [sort_maps: true])
        IO.puts(line)
    after
      2000 -> raise "missing field access monitor notification"
    end
  end

  def guarded do
    [mode, value] = System.argv()
    IO.puts(guarded_field(record(mode, value)))
  end

  defp guarded_field(record) when record.text == "café", do: :matched
  defp guarded_field(_), do: :unmatched

  defp read("update", value) do
    IO.puts("receiver")
    key = if value == "present", do: :text, else: :other
    map = Map.put(%{}, key, value)
    _ = %{map | text: value}
    value
  end

  defp read(mode, value) do
    IO.puts("receiver")
    record(mode, value).text
  end

  defp record(mode, value) do
    case mode do
      "map" ->
        %{text: value, status: :ok}

      "integer" ->
        %{text: 123, status: :ok}

      "struct" ->
        %NativeDotRecord{text: value}

      "absent" ->
        %{status: :missing}

      "empty" ->
        %{}

      "invalid" ->
        {:invalid, value}

      other ->
        key = if other == "runtime", do: :text, else: :other
        Map.put(%{}, key, value)
    end
  end
end
