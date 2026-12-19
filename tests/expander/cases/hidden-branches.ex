defmodule ExpanderCase.HiddenBranches do
  def f(x) do
    case x do
      _ -> :a
      :b -> :b
      _ -> :c
    end
  end
  def g do
    fn
      a, b -> {a,b}
      1, _ -> 2
      2, _ -> 3
    end
  end
  def h do
    receive do
      _ -> 1
      :b -> 2
      :c -> 3
    end
  end
  def c(x) do
    throw(x)
  catch
    _ -> 1
    :exit, _ -> 2
    :throw, _ -> 3
    :error, _ -> 4
  end
  def d(x) do
    throw(x)
  catch
    _, _ -> 1
    :exit, _ -> 2
    :throw, _ -> 3
    :error, _ -> 4
  end
  def m(x) do
    try do
      x.()
    rescue
      _ -> :no
    else
      _ -> 1
      :b -> 2
      _ -> 3
    end
  end
end
