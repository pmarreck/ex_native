# Calls that always raise. The BEAM compiler drops the caller of one when it
# proves that the function never returns, which it does within a module, but
# not for a missing map field. The keys of the maps are known.
defmodule FailingCalls.Other do
  def fail(text), do: raise(ArgumentError, text)
  def dotted(map), do: map.missing

  def stopped(text) do
    IO.write("")
    exit(text)
  end
end

defmodule FailingCalls do
  alias FailingCalls.Other
  def data(n), do: %{id: n, name: "two"}

  def fail(text) do
    IO.write("")
    raise ArgumentError, text
  end

  def dotted(map) do
    value = map.missing
    {:ok, value}
  end

  def never(map) do
    {:other, value} = map
    {:ok, value}
  end

  def through(text), do: fail(text)
  def through_field(map), do: dotted(map)
  def wrap(value), do: {:wrapped, value}

  def either(1, map), do: dotted(map)
  def either(_, _), do: fail("either")

  def run do
    show(:local_raise, fn -> rest_local() end)
    show(:remote_raise, fn -> rest_remote() end)
    show(:remote_field, fn -> rest_remote_field() end)
    show(:remote_tail, fn -> tail_remote() end)
    show(:remote_exit, fn -> rest_exit() end)
    show(:local_field, fn -> rest_field() end)
    show(:never, fn -> rest_never() end)
    show(:through, fn -> rest_through() end)
    show(:through_field, fn -> rest_through_field() end)
    show(:argument, fn -> argument() end)
    show(:argument_field, fn -> argument_field() end)
    show(:effect, fn -> effect() end)
    show(:effect_field, fn -> effect_field() end)
    show(:either, fn -> rest_either() end)
    show(:last, fn -> last() end)
    show(:last_remote, fn -> last_remote() end)
  end

  def rest_local do
    value = fail("x")
    {:done, value}
  end

  def rest_remote do
    value = Other.fail("x")
    {:done, value}
  end

  def rest_remote_field do
    value = Other.dotted(data(1))
    {:done, value}
  end

  def tail_remote, do: Other.fail("x")

  def rest_exit do
    value = Other.stopped("x")
    {:done, value}
  end

  def rest_field do
    value = dotted(data(1))
    {:done, value}
  end

  def rest_never do
    value = never(data(1))
    {:done, value}
  end

  def rest_through do
    value = through("x")
    {:done, value}
  end

  def rest_through_field do
    value = through_field(data(1))
    {:done, value}
  end

  def argument, do: wrap(fail("x"))
  def argument_field, do: wrap(dotted(data(1)))

  def effect do
    fail("x")
    :done
  end

  def effect_field do
    dotted(data(1))
    :done
  end

  def rest_either do
    value = either(data(1).id, data(1))
    {:done, value}
  end

  def last do
    value = dotted(data(1))
  end

  def last_remote do
    {:ok, _} = Other.fail("x")
  end

  defp show(name, function) do
    function.()
  catch
    _, _ ->
      frames =
        for {module, function, arity, [file: _, line: line]} <- __STACKTRACE__,
            module in [FailingCalls, FailingCalls.Other],
            do: {function, arity, line}

      IO.inspect(
        {name,
         Enum.reject(frames, fn {name, _, _} ->
           name == :show or String.starts_with?(Atom.to_string(name), "-") or name == :run
         end)}
      )
  end
end
