defmodule MainDirectory do
  def whereis_name(_), do: self()
end

defmodule SpareDirectory do
  def whereis_name(_), do: :undefined
end

defmodule BoundDirectory do
  defp selected(flag) do
    chosen = unless flag, do: SpareDirectory, else: MainDirectory
    chosen
  end

  defp address(flag) do
    {:via, if(flag, do: MainDirectory, else: SpareDirectory), MainDirectory}
  end

  defp decide(label) do
    cond do
      label == MainDirectory -> MainDirectory
      true -> SpareDirectory
    end
  end

  defp run(flag, label) do
    IO.inspect(GenServer.whereis({:via, selected(flag), SpareDirectory}) == self())
    IO.inspect(GenServer.whereis(address(flag)) == self())
    IO.inspect(GenServer.whereis({:via, decide(label), :key}) == self())
  end

  def run do
    run(true, MainDirectory)
    run(false, SpareDirectory)
  end
end
