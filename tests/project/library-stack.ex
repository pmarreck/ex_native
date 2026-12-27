defmodule LibraryStack do
  # Native code raises these errors itself. The stack has the frames of the
  # library as Elixir has them, with the lines of the pinned version.
  def handled do
    seen(fn -> {:ok, Enum.max(empty())} end)
    seen(fn -> {:ok, Enum.min(empty())} end)
    seen(fn -> {:ok, List.first!(empty())} end)
    seen(fn -> {:ok, List.last!(empty())} end)
    seen(fn -> {:ok, String.trim(text(), "")} end)
    seen(fn -> {:ok, String.trim_leading(text(), "")} end)
    seen(fn -> {:ok, String.trim_trailing(text(), "")} end)
    seen(fn -> {:ok, Integer.parse("12", 99 + none())} end)
    seen(fn -> {:ok, Range.new(1, 5, none())} end)
    # As a last call, the library function replaces its caller.
    seen(fn -> {:ok, last(empty())} end)
    seen(fn -> {:ok, inner(empty())} end)
    # The depth of a stack counts the frames of the library.
    seen(fn -> {:ok, depth_1(empty())} end)
    :ok
  end

  def watched do
    monitored(fn -> {:ok, inner(empty())} end)
    monitored(fn -> {:ok, last(empty())} end)
    monitored(fn -> last(empty()) end)
    monitored(fn -> {:ok, String.trim(text(), "")} end)
    monitored(fn -> {:ok, Integer.parse("12", 99 + none())} end)
    # A reraise keeps the stack, and the caller that raises again is not in it.
    monitored(fn -> {:ok, again(empty())} end)
    monitored(fn -> {:ok, raised(text())} end)
    monitored(fn -> {:ok, raised_again(text())} end)
  end

  def inner(list), do: Enum.max(list) + 1
  def last(list), do: Enum.max(list)

  def depth_1(list), do: depth_2(list) + 1
  def depth_2(list), do: depth_3(list) + 1
  def depth_3(list), do: depth_4(list) + 1
  def depth_4(list), do: depth_5(list) + 1
  def depth_5(list), do: depth_6(list) + 1
  def depth_6(list), do: depth_7(list) + 1
  def depth_7(list), do: depth_8(list) + 1
  def depth_8(list), do: byte_size(String.trim(text(), "")) + length(list)

  def again(list) do
    inner(list)
  rescue
    error in Enum.EmptyError -> reraise(error, __STACKTRACE__)
  end

  def raised(text), do: raise(text)

  def raised_again(text) do
    raised(text)
  rescue
    error in RuntimeError -> reraise(error, __STACKTRACE__)
  end

  defp seen(fun) do
    IO.inspect(fun.())
  rescue
    error in [Enum.EmptyError, ArgumentError] ->
      IO.puts(Exception.message(error))
      show(__STACKTRACE__)
  end

  defp monitored(fun) do
    {pid, reference} = spawn_monitor(fun)

    receive do
      {:DOWN, ^reference, :process, ^pid, {_, stack}} -> show(stack)
      {:DOWN, ^reference, :process, ^pid, _} -> IO.puts("no stack")
    end
  end

  # The frames below handled/0 belong to what started the program, and a
  # native stack ends at the function that catches.
  defp show([]), do: IO.puts("end")
  defp show([{LibraryStack, :handled, 0, _} | _]), do: IO.puts("end")

  defp show([{module, name, arity, location} | rest]) do
    IO.inspect({module, name, arity, Keyword.get(location, :line), length(location)})
    show(rest)
  end

  defp none, do: map_size(Map.new([]))
  defp empty, do: Map.keys(Map.new([]))
  defp text, do: if(none() == 0, do: "x", else: "1")
end
