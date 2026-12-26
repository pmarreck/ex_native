defmodule AssertionContract do
  import ExUnit.Assertions

  def run do
    send(self(), {:ignored, 1})
    send(self(), {:email, 7})
    key = :email
    matched = assert_received {^key, email} when email > 5
    IO.inspect({matched, email, refute_received({:email, _})})
    IO.inspect(assert_received({:ignored, _}))
    IO.inspect(callback(fn n -> n + 1 end, email))
    callback(fn n -> n == 7 end, 8)
    callback(fn _ -> nil end, 42)
    IO.inspect(compare(10, 10))
    compare(11, 12)
    IO.inspect(assert email in [7, 9])
    IO.inspect(assert "hello" =~ "ll")

    send(self(), {:emails, [1, 2]})
    invalid_timeout()
    got = assert_receive {:emails, emails}, IO.inspect(25)
    IO.inspect({got, emails})
    missing()
    custom()
  end

  # Printing the arguments exposes duplicate evaluation and changes in order.
  defp callback(fun, arg) do
    assert fun.(IO.inspect(arg))
  rescue
    e in ExUnit.AssertionError ->
      IO.inspect({e.args, e.message, e.context})
      IO.write(Exception.message(e))
  end

  defp compare(x, y) do
    assert IO.inspect(x) == IO.inspect(y)
  rescue
    e in ExUnit.AssertionError ->
      IO.inspect({e.left, e.right, e.message, e.context})
      IO.write(Exception.message(e))
  end

  defp invalid_timeout do
    assert_receive {:emails, _}, -1
  rescue
    e in ArgumentError -> IO.inspect(e.message)
  end

  defp missing do
    assert_receive {:email, _}, 1
  rescue
    e in ExUnit.AssertionError -> IO.write(Exception.message(e))
  end

  defp custom do
    assert_receive {:missing, _}, 0, "custom"
  rescue
    e in ExUnit.AssertionError -> IO.inspect(e.message)
  end
end
