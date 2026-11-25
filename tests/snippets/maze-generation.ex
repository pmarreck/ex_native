defmodule Maze do
  def generate(w, h, maze \\ %{}, rand_seed \\ :os.timestamp) do
    :random.seed(rand_seed)
    :rand.seed(:exs64, rand_seed)
    maze_tuples = (for i <- 1..w, j <- 1..h, do: {i,j})
    maze = Enum.reduce(maze_tuples, maze, fn({i,j}, maze) -> Map.put(maze, {:vis, i, j}, true) end)
    get(w, h, walk(:random.uniform(w), :random.uniform(h), maze))
  end

  def print(w, h, maze \\ %{}, rand_seed \\ :os.timestamp) do
    Maze.generate(w, h, maze, rand_seed) |> Enum.each(&IO.puts(&1))
  end

  defp walk(x, y, %{} = maze) do
    Enum.reduce(
      Enum.shuffle([{x-1,y}, {x,y+1}, {x+1,y}, {x,y-1}]),
      %{maze | {:vis, x, y} => false},
      fn({i,j}, maze) ->
        if maze[{:vis, i, j}] do
          walk(i, j, (if i == x, do: Map.put(maze, {:hor, x, max(y, j)}, "+   "), else: Map.put(maze, {:ver, max(x, i), y}, "    ")))
        else
          maze
        end
      end
    )
  end

  defp get(w, h, %{} = maze) do
    Enum.map(1..h, fn j ->
      [(Enum.map(1..w, fn i -> Map.get(maze, {:hor, i, j}, "+---") end) |> Enum.join) <> "+",
       (Enum.map(1..w, fn i -> Map.get(maze, {:ver, i, j}, "|   ") end) |> Enum.join) <> "|"]
    end) ++ [String.duplicate("+---", w) <> "+"]
    |> List.flatten
  end
end

defmodule NativeMazeGeneration do
  def main do
    [width, height, first, second, third] = Enum.map(System.argv(), &String.to_integer/1)
    Maze.print(width, height, %{}, {first, second, third})
  end

  def benchmark do
    args = System.argv()
    rounds = List.first(args, "500") |> String.to_integer()
    case args do
      [_, warmup] -> IO.puts(checksum(String.to_integer(warmup)))
      _ -> :ok
    end
    IO.puts(checksum(rounds))
  end

  defp checksum(rounds) do
    Enum.reduce(1..rounds//1, 0, fn index, sum ->
      width = 20 + rem(index, 3)
      rows = Maze.generate(width, 20, %{}, {1454 + index, 367294, 550155})
      Enum.reduce(rows, sum, fn row, current ->
        <<first, second, _::binary>> = row
        current + first + second + byte_size(row)
      end)
    end)
  end
end
