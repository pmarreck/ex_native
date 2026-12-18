defmodule IdentityContract do
  @spec pair(pid(), reference()) :: {pid(), reference()}
  def pair(pid, ref), do: {pid, ref}

  @spec receive_pid(reference()) :: pid()
  def receive_pid(tag) do
    receive do
      {^tag, pid} when is_pid(pid) -> pid
      _ -> receive_pid(tag)
    end
  end

  def run do
    ref = make_ref()
    {pid, ^ref} = pair(self(), ref)
    send(pid, :skip)
    send(pid, {ref, pid})
    IO.inspect(receive_pid(ref) == self())
  end
end
