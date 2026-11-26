defmodule NativeBoundRescueDivision do
  def small do
    case System.argv() do
      ["zero"] -> display(17, 0)
      ["minimum"] -> IO.puts(safe_remainder(-9_223_372_036_854_775_808, -1))
      _ -> display(-17, 3)
    end
  end

  def big do
    [left, right] = System.argv()
    left = String.to_integer(left)
    right = String.to_integer(right)
    display(left, right)
    IO.puts(wide_literal(right))
  end

  def quotient_at_limit do
    IO.puts(safe_divide(-9_223_372_036_854_775_808, -1))
  end

  def unproven_parse do
    [number, divisor] = System.argv()
    divisor = String.to_integer(divisor)

    try do
      div(String.to_integer(number), divisor)
    rescue
      error -> IO.puts(Exception.message(error))
    end
  end

  def unproven_float do
    [mode] = System.argv()
    right = if mode == "zero", do: 0.0, else: 2.0

    try do
      27.0 / right
    rescue
      error -> IO.puts(Exception.message(error))
    end
  end

  defp display(left, right) do
    IO.puts(safe_divide(left, right))
    IO.puts(safe_remainder(left, right))
    IO.puts(raw_divide(left, right))
  end

  defp safe_divide(left, right) do
    try do
      div(left, right)
    rescue
      error ->
        IO.puts(error === %ArithmeticError{})
        Exception.message(error)
    catch
      :error, :badarith -> "catch bypassed rescue"
    end
  end

  defp safe_remainder(left, right) do
    try do
      rem(left, right)
    rescue
      error -> Exception.message(error)
    catch
      :error, :badarith -> "catch bypassed rescue"
    end
  end

  defp raw_divide(left, right) do
    try do
      div(left, right)
    catch
      :error, :badarith -> "raw badarith"
    end
  end

  defp wide_literal(right) do
    try do
      rem(123_456_789_012_345_678_901, right)
    rescue
      error -> Exception.message(error)
    end
  end
end
