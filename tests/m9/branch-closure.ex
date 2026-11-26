defmodule BranchClosureProbe do
  # Both closures have the same line, arity, captures, and body.
  def choose(tag), do: case(tag, do: (:left -> fn -> raise("failure") end; :right -> fn -> raise("failure") end))
  def main do
    [mode] = System.argv()
    tag = if mode == "left", do: :left, else: :right
    {pid, ref} = spawn_monitor(choose(tag))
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
