defmodule StdlibCalls.Range do
  def calls do
    bounds = [-9, -2, 0, 1, 3, 12]
    counts = [-17, -3, -1, 0, 1, 3, 17]
    constructors = for first <- bounds, last <- bounds, step <- [-7, -1, 0, 1, 4],
      do: {:new, [first, last, step]}
    defaults = for first <- bounds, last <- bounds, do: {:new, [first, last]}
    ranges = [0..13//3, 4..0//-3, -12..12//5, 1..0//1, 3..3//-4, 9..1//1,
      -4..-15//-2, 8..9//-6, 1..17//5]
    pairs = for left <- ranges, right <- ranges, do: {:disjoint?, [left, right]}
    scalar = for range <- ranges, name <- [:size, :to_list], do: {name, [range]}
    relative = for range <- ranges, count <- counts, name <- [:split, :shift],
      do: {name, [range, count]}
    constructors ++ defaults ++ pairs ++ scalar ++ relative
  end
end
