defmodule ExplicitChild do
  def boot(label) do
    IO.inspect({:boot, label == ExplicitChild})
    :ignore
  end
end

defmodule ForwardedStart do
  def run do
    Process.flag(:trap_exit, true)
    {:ok, root} = launch(ExplicitChild, :boot, ExplicitChild)
    Process.exit(root, :shutdown)
    receive do
      {:EXIT, ^root, :shutdown} -> IO.puts("done")
    end
  end

  defp launch(data, method, target) do
    children = [%{id: ExplicitChild, start: {target, method, [data]}}]
    Supervisor.start_link(children, strategy: :one_for_one)
  end
end
