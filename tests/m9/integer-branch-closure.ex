defmodule IntegerBranchClosureProbe do
  # Both closures have the same line, arity, captures, and body.
  def choose(tag), do: case(tag, do: (-7 -> fn -> raise("failure") end; 23 -> fn -> raise("failure") end))
  def main do
    [mode] = System.argv()
    tag = if mode == "negative", do: -7, else: 23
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
