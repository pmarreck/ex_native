defmodule ExNativeParallelMandelbrot do
  def main do
    [size, iterations, jobs] = System.argv()
    side = String.to_integer(size)
    limit = String.to_integer(iterations)
    actors = String.to_integer(jobs)

    if side < 1 or limit < 1 or actors < 1 do
      raise ArgumentError, "size, iterations, and actor count must be positive"
    else
      IO.puts(checksum(side, limit, actors))
    end
  end

  def benchmark do
    [warm_side, warm_limit, side, limit, actors] = Enum.map(System.argv(), &String.to_integer/1)
    IO.puts("ready")
    IO.puts(checksum(warm_side, warm_limit, actors))
    IO.puts(checksum(side, limit, actors))
  end

  @spec checksum(integer(), integer(), integer()) :: integer()
  defp checksum(side, limit, actors) do
    parent = self()
    re_step = 3.0 / side
    im_step = 2.4 / side

    for row <- 0..(actors - 1)//1 do
      spawn_link(fn ->
        score = rows(row, side, actors, re_step, im_step, limit, 0)
        send(parent, {:row_score, score})
      end)
    end

    Enum.reduce(1..actors//1, 0, fn _, total ->
      receive do
        {:row_score, score} -> total + score
      end
    end)
  end

  @spec rows(integer(), integer(), integer(), float(), float(), integer(), integer()) :: integer()
  defp rows(y, side, stride, re_step, im_step, limit, total) when y < side do
    imaginary = -1.2 + y * im_step
    score = columns(0, side, re_step, imaginary, limit, 0)
    rows(y + stride, side, stride, re_step, im_step, limit, total + score)
  end

  defp rows(_, _, _, _, _, _, total), do: total

  @spec columns(integer(), integer(), float(), float(), integer(), integer()) :: integer()
  defp columns(x, side, step, imaginary, limit, total) when x < side do
    real = -2.0 + x * step
    score = escape(0.0, 0.0, real, imaginary, limit, 0)
    columns(x + 1, side, step, imaginary, limit, total + score)
  end

  defp columns(_, _, _, _, _, total), do: total

  @spec escape(float(), float(), float(), float(), integer(), integer()) :: integer()
  defp escape(_, _, _, _, limit, count) when count == limit, do: count

  defp escape(zr, zi, real, imaginary, limit, count) do
    real_squared = zr * zr
    imaginary_squared = zi * zi

    if real_squared + imaginary_squared > 4.0 do
      count
    else
      escape(
        real_squared - imaginary_squared + real,
        2.0 * zr * zi + imaginary,
        real,
        imaginary,
        limit,
        count + 1
      )
    end
  end
end
