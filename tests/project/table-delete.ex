defmodule DropTable do
  def run do
    table = :ets.new(:rows, [:set])
    true = :ets.insert(table, {:key, 9})
    IO.inspect({:anonymous, drop(table), :ets.info(table, :size), drop(table)})

    for mode <- [:private, :protected, :public] do
      :items = :ets.new(:items, [:named_table, mode])
      true = :ets.insert(:items, {:key, 1})
      parent = self()
      spawn(fn -> send(parent, {:deleted, drop(:items)}) end)
      result = receive do {:deleted, value} -> value end
      IO.inspect({mode, result, :ets.info(:items, :size), drop(:items)})
    end
  end

  defp drop(table) do
    :ets.delete(table)
  rescue
    e in ArgumentError -> Exception.message(e)
  end
end
