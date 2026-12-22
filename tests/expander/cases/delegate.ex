defmodule DelegateWorker do
  def ping, do: :pong
  def pair(left, right), do: {left, right}
end

defmodule DelegateProbe do
  alias DelegateWorker, as: Worker
  defdelegate ping(), to: Worker
  defdelegate reordered(x, y), as: :pair, to: Worker, as: :ignored
  defdelegate collect(x, y \\ :default), to: Worker, as: :pair
  Kernel.defdelegate size(text), to: :erlang, as: :byte_size
  def run do
    IO.inspect({ping(), collect(3), collect(:first, 2), size("λ"), reordered(:alpha, :beta)})
  end
end
