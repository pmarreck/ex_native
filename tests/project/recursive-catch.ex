defmodule RecursiveCatch do
  # There is no ordinary return in the base clause. The handler supplies
  # the first value that can return through the pending recursive calls.
  defp descend(0, value), do: throw({:stopped, value})
  defp descend(depth, value) do
    try do
      descend(depth - 1, value)
    catch
      :throw, {:stopped, result} -> result + depth
    end
  end

  defp fail(0), do: :erlang.error({:failure, 19})
  defp fail(n) do
    try do
      fail(n - 1)
    catch
      :error, {:failure, v} -> v + n
    end
  end

  defp leave(0), do: exit({:left, 21})
  defp leave(n) do
    try do
      leave(n - 1)
    catch
      :exit, {:left, v} -> v + n
    end
  end

  # One specialization per payload. The normal return also crosses the
  # handler and must stay distinct from a caught value.
  defp bounce(0, payload), do: throw(payload)
  defp bounce(-1, _payload), do: :done
  defp bounce(n, payload), do: step(n - 1, payload)
  defp step(n, payload), do: relay(n, payload)

  defp relay(n, payload) do
    try do
      bounce(n, payload)
    catch
      :throw, value -> value
    end
  end

  defp wrap(0), do: throw(:base)
  defp wrap(n) do
    try do
      wrap(n - 1)
    catch
      :throw, v -> throw({:w, v})
    end
  end

  defp nest(0, :error), do: :erlang.error(:base)
  defp nest(0, :exit), do: exit(:base)
  defp nest(n, tag) do
    try do
      nest(n - 1, tag)
    catch
      :error, v -> :erlang.error({:error, v})
      :exit, v -> exit({:exit, v})
    end
  end

  defp observe(tag) do
    try do
      nest(3, tag)
    catch
      :error, v -> IO.inspect(v)
      :exit, v -> IO.inspect(v)
    end
  end

  defp nested_list(0), do: throw([])
  defp nested_list(n) do
    try do
      nested_list(n - 1)
    catch
      :throw, value -> throw([value])
    end
  end

  defp hidden, do: :erlang.error({:inner, 7})

  defp absorb do
    try do
      hidden()
    catch
      :error, _ -> :handled
    end
  end

  defp absorbed do
    try do
      absorb()
    catch
      :error, reason -> unreachable(reason)
    end
  end

  defp propagate do
    try do
      hidden()
    catch
      :error, {:inner, value} -> :erlang.error({:other, value})
    end
  end

  defp propagated do
    try do
      propagate()
    catch
      :error, {:other, value} -> value
    end
  end

  defp shared(value), do: throw(value)

  defp inner(value) do
    try do
      shared(value)
    catch
      :throw, _ -> :handled
    end
  end

  defp unreachable(reason), do: {:leaked, reason}

  defp fully_handled(value) do
    try do
      inner(value)
    catch
      :throw, reason -> unreachable(reason)
    end
  end

  defp guarded(value) do
    try do
      shared(value)
    catch
      :throw, v when v == :local -> :handled
    end
  end

  defp partial(value) do
    try do
      guarded(value)
    catch
      :throw, reason -> {:forwarded, reason}
    end
  end

  def run do
    IO.inspect({descend(5, 40), fail(4), leave(3)})
    IO.inspect(descend(5, 40) + fail(4) + leave(3))
    IO.inspect(bounce(3, :ready))
    IO.inspect(bounce(2, {4, "ok"}))
    IO.inspect(bounce(1, 42))
    IO.inspect(relay(-1, 41))

    try do
      wrap(4)
    catch
      :throw, v -> IO.inspect(v)
    end

    observe(:error)
    observe(:exit)
    try do
      nested_list(4)
    catch
      :throw, v -> IO.inspect(v)
    end

    IO.inspect({absorbed(), propagated()})
    IO.inspect({fully_handled(:inner), partial(:local), partial(:other)})
  end
end
