defmodule NativeBinaryBranchClosure do
  defmacrop dispatch(tag) do
    quote do
      case unquote(tag) do
        "left" -> fn -> raise("failure") end
        "café" -> fn -> raise("failure") end
      end
    end
  end

  defmacrop dispatch_captured(flag, message) do
    quote do
      if unquote(flag) do
        fn -> if unquote(message) == "live", do: IO.puts(unquote(message)), else: raise(unquote(message)) end
      else
        fn -> if unquote(message) == "live", do: IO.puts(unquote(message)), else: raise(unquote(message)) end
      end
    end
  end

  def direct(tag), do: case(tag, do: ("left" -> fn -> raise("failure") end; "café" -> fn -> raise("failure") end))
  def reversed(tag), do: case(tag, do: ("café" -> fn -> raise("failure") end; "left" -> fn -> raise("failure") end))
  def shared_prefix(tag), do: case(tag, do: ("left" -> fn -> raise("failure") end; "leaf" -> fn -> raise("failure") end))
  def expanded(tag), do: dispatch(tag)
  def captured(flag, message), do: dispatch_captured(flag, message)

  def main do
    [style, tag] = System.argv()

    callback =
      case style do
        "direct" -> direct(tag)
        "reversed" -> reversed(tag)
        "expanded" -> expanded(tag)
        "shared_prefix" -> shared_prefix(tag)
        "captured" -> captured(tag == "true", "failure")
        "live" -> captured(tag == "true", "live")
      end

    arity = if style == "captured", do: 1, else: 0
    {pid, reference} = spawn_monitor(callback)

    receive do
      {:DOWN, ^reference, :process, ^pid,
       {%RuntimeError{message: "failure"}, [{__MODULE__, name, ^arity, [file: _, line: line, error_info: _]}]}}
      when is_integer(line) ->
        IO.puts(name)
        IO.puts(line)

      {:DOWN, ^reference, :process, ^pid, :normal} ->
        IO.puts("normal")
    after
      1000 -> raise "expected failure frame"
    end
  end
end
