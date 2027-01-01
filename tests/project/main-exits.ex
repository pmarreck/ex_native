defmodule MainExits do
  # Each function other than run/0 is a program whose main process exits. Only
  # the status tells how; an ordinary exit has no report.
  def run, do: IO.puts("the others run on their own")

  def normal, do: maybe(:normal)
  def shutdown, do: maybe(:shutdown)
  def status, do: maybe({:shutdown, 3})
  def zero, do: maybe({:shutdown, 0})
  def large, do: maybe({:shutdown, 259})
  def text, do: maybe({:shutdown, "text"})

  def caller do
    value = maybe({:shutdown, 4})
    IO.puts("not reached")
    value
  end

  def cleanup do
    try do
      IO.puts("before")
      maybe({:shutdown, 5})
    after
      IO.puts("cleanup")
    end
  end

  defp maybe(reason) do
    if System.argv() == [], do: exit(reason), else: reason
  end
end
