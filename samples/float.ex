defmodule Rotation do
  def main do
    # Turn the cube about its vertical axis.
    # The argument is in hundredths of a radian.
    [hundredths] = System.argv()
    angle = String.to_integer(hundredths) / 100
    c = :math.cos(angle)
    s = :math.sin(angle)
    IO.puts("cos = #{c}")
    IO.puts("sin = #{s}")
    face(-1.0, c, s)
    face(1.0, c, s)
  end

  defp face(z, c, s) do
    rotate(-1.0, -1.0, z, c, s)
    rotate(1.0, -1.0, z, c, s)
    rotate(1.0, 1.0, z, c, s)
    rotate(-1.0, 1.0, z, c, s)
  end

  defp rotate(x, y, z, c, s) do
    IO.inspect({x * c + z * s, y, z * c - x * s})
  end
end
