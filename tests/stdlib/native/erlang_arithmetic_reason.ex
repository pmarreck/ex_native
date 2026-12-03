defmodule ErlangArithmeticReasonContract do
  def main do
    {worker, reference} = spawn_monitor(__MODULE__, :fail, [])
    receive do
      {:DOWN, ^reference, :process, ^worker, {:badarith, [{__MODULE__, :fail, 0, _} | _]}} ->
        IO.puts("badarith with source frame")
      {:DOWN, ^reference, :process, ^worker, _unexpected} ->
        IO.puts("unexpected actor exit reason")
    end
  end

  def fail, do: :erlang.error(:badarith)
end
