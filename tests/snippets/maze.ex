# Maze module from elixir-snippets at 649ffe8.
# See LICENSE for redistribution terms.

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

  def render_fixture do
    [width, height] = System.argv()
    walls = %{{:hor, 1, 2} => "+   ", {:hor, 2, 3} => "+   ", {:ver, 2, 1} => "    "}
    get(String.to_integer(width), String.to_integer(height), walls)
    |> Enum.each(&IO.puts(&1))
  end

  def repeat_fixture do
    [text, count] = System.argv()
    IO.puts(String.duplicate(text, String.to_integer(count)))
  end

  def benchmark do
    rounds = String.to_integer(List.first(System.argv(), "500"))
    if rounds > 0, do: render_boards(20), else: 0
    IO.puts("ready")
    IO.puts(if rounds > 0, do: render_boards(rounds), else: 0)
  end

  defp render_boards(count) do
    Enum.reduce(1..count, 0, fn index, checksum ->
      width = 20 + rem(index, 3)
      wall = if rem(index, 2) == 0, do: {1, 2}, else: {2, 3}
      {x, y} = wall
      walls = %{{:hor, x, y} => "+   ", {:ver, 2, 1} => "    "}
      rows = get(width, 20, walls)
      Enum.reduce(rows, checksum, fn row, total ->
        <<first, second, _::binary>> = row
        total + first + second + byte_size(row)
      end)
    end)
  end
end
