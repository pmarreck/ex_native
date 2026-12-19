defmodule PidDirectory do
  def whereis_name({pid, :known}), do: pid
  def whereis_name({_, :missing}), do: :undefined
  def whereis_name({_, :invalid}), do: :oops
end

defmodule ViaClient do
  defp find(directory, key), do: GenServer.whereis({:via, directory, key})

  def run do
    IO.inspect(GenServer.whereis({:via, PidDirectory, {self(), :known}}) == self())
    IO.inspect(find(PidDirectory, {self(), :missing}))
    IO.inspect(PidDirectory)
    try do
      IO.inspect(find(PidDirectory, {self(), :invalid}))
    rescue
      error in CaseClauseError -> IO.inspect({:caught, error.term})
    end
  end
end
