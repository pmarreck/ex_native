defmodule OptionReader do
  def read(value), do: {:read, value}
end

defmodule EmptyOptions do
  def main do
    opts = Enum.into(options(), defaults())
    reader = opts.reader
    IO.inspect(reader.read(opts.keys))
    IO.inspect(Enum.into([], %{keys: :atoms, other: :b}))
    updated = Enum.into([keys: :atoms], %{keys: :strings, other: :a})
    IO.inspect({updated.keys, updated.other})
    duplicate = Enum.into([keys: :atoms, keys: :strings], %{keys: :custom})
    IO.inspect(duplicate.keys)
  end

  defp options do
    IO.puts("options")
    []
  end

  defp defaults do
    IO.puts("defaults")
    %{reader: OptionReader, keys: :strings}
  end
end
