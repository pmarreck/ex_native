defmodule MixedBranchClosureProbe do
  # Each pair has the same line, arity, captures, and body.
  def choose(tag), do: case(tag, do: (:"23" -> fn -> raise("failure") end; 23 -> fn -> raise("failure") end))
  def choose_reverse(tag), do: case(tag, do: (23 -> fn -> raise("failure") end; :"23" -> fn -> raise("failure") end))

  def main do
    [order, mode] = System.argv()
    tag = if mode == "atom", do: :"23", else: 23

    {pid, ref} =
      if order == "reverse" do
        spawn_monitor(choose_reverse(tag))
      else
        spawn_monitor(choose(tag))
      end

    receive do
      {:DOWN, ^ref, :process, ^pid,
       {%RuntimeError{}, [{__MODULE__, name, 0, [file: _, line: line, error_info: _]}]}}
      when is_integer(line) ->
        IO.puts(name)
        IO.puts(line)
    after
      1000 -> raise "expected failure frame"
    end
  end
end
