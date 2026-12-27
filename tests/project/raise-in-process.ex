defmodule RaiseInProcess do
  def run, do: IO.inspect(:ok)

  # This entry is a program whose only text is the message of the
  # raise, which the exit reason needs. Any output would bring in others.
  def silent do
    pid = spawn(fn -> raise "boom" end)
    ended(pid)
  end

  defp ended(pid) do
    if Process.alive?(pid) do
      receive do
        :never -> :ok
      after
        1 -> ended(pid)
      end
    else
      :ok
    end
  end
end
