defmodule FileStreamContract do
  def main do
    lazy = File.stream!("created_later")
    IO.inspect({lazy.path, lazy.line_or_bytes, lazy.raw})

    halted_missing_read(lazy)
    missing_read(lazy)
    :ok = File.write("created_later", "first\r\nsecond\nlast")
    {:halted, :initial_halt} = initial_halt(lazy)
    IO.inspect({Enum.take(lazy, 1), Enum.to_list(lazy), Enum.count(lazy)})
    IO.inspect({Enum.member?(lazy, "last"), Enum.slice(lazy, 1, 2)})

    :ok = File.write("binary", <<239, 187, 191, "0123456789">>)
    binary = File.stream!("binary", 3, [:trim_bom, read_offset: 2])
    IO.inspect({binary.raw, binary.line_or_bytes, Enum.to_list(binary), Enum.count(binary)})
    IO.inspect(Enum.to_list(File.stream!("binary", 4)))

    :ok = File.write("unicode", "\uFEFFé\n∀\nend")
    unicode = File.stream!([?u, ?n, ?i, ?c, ?o, ?d, ?e], [:utf8, :trim_bom])
    IO.inspect({unicode.raw, Enum.to_list(unicode), Enum.count(unicode)})
    IO.inspect(Enum.to_list(File.stream!("unicode", 2, [:utf8, :trim_bom])))

    {:suspended, "first\n", continue} =
      Enumerable.reduce(lazy, {:cont, nil}, fn line, _ -> {:suspend, line} end)

    {:halted, stopped} = continue.({:halt, :stopped})
    IO.inspect({:halted, stopped})
    {:suspended, "first\n", continue} =
      Enumerable.reduce(lazy, {:cont, nil}, fn line, _ -> {:suspend, line} end)

    {:suspended, "second\n", continue} = continue.({:cont, nil})
    {:halted, stopped} = continue.({:halt, :resumed_then_stopped})
    IO.inspect({:halted, stopped})

    copy = Enum.into(["start", "\n"], File.stream!("copy"))
    IO.inspect({copy.path, File.read!("copy")})
    more = Enum.into(["continued"], File.stream!("copy", [:append]))
    IO.inspect({more.path, File.read!("copy")})
    raw_charlist = Enum.into([[?a, [?b]], [?c]], File.stream!("charlist_write", [:charlist]))
    IO.inspect({raw_charlist.raw, File.read!("charlist_write")})
    cooked = Enum.into(["é", "∀"], File.stream!("utf8_write", [:utf8]))
    IO.inspect({cooked.raw, File.read!("utf8_write")})

    {:ok, collect} = Collectable.into(File.stream!("halted"))
    :ok = collect.(:ok, {:cont, "partial"})
    :ok = collect.(:ok, :halt)
    IO.inspect(File.read!("halted"))

    invalid_offset(-1)
    invalid_offset(:invalid)
    missing_write()
    IO.puts("completed")
  end

  defp initial_halt(stream) do
    Enumerable.reduce(stream, {:halt, :initial_halt}, fn _item, acc -> {:cont, acc} end)
  end

  defp halted_missing_read(stream) do
    initial_halt(stream)
  rescue
    error in File.Error -> IO.inspect({:initial_halt_open, error.reason, error.path, error.action})
  end

  defp missing_read(stream) do
    Enum.to_list(stream)
  rescue
    error in File.Error -> show_file_error(error)
  end

  defp missing_write do
    Enum.into(["data"], File.stream!("absent/child"))
  rescue
    error in File.Error -> show_file_error(error)
  end

  defp invalid_offset(offset) do
    File.stream!("binary", 2, [read_offset: offset])
  rescue
    error in ArgumentError -> IO.inspect(Exception.message(error))
  end

  defp show_file_error(error) do
    IO.inspect({error.reason, error.path, error.action, Exception.message(error)})
  end
end
