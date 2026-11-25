defmodule IterativeGamblingSimulator do
  def start(), do: start(0.49, 2000, 100, 1)

  def start(win_odds, games_left, 0, bet_per_game) do
    IO.puts "Ran out of money with #{games_left} games left to play."
    IO.puts "Win odds: #{win_odds * 100}%"
    IO.puts "Bet per game: $#{bet_per_game}"
  end

  def start(win_odds, 0, cash_left, bet_per_game) do
    IO.puts "We didn't go bankrupt!"
    IO.puts "Win odds: #{win_odds * 100}%"
    IO.puts "Bet per game: $#{bet_per_game}"
    IO.puts "Cash left: $#{cash_left}"
  end

  def start(win_odds, num_games, start_cash, bet_per_game) when num_games > 0 do
    win = :rand.uniform < win_odds
    cash_left = start_cash - bet_per_game
    new_cash = if win do
      cash_left + (bet_per_game * 2)
    else
      cash_left
    end
    start(win_odds, num_games - 1, new_cash, bet_per_game)
  end

end

defmodule NativeGambling do
  def main do
    [mode] = System.argv()
    :rand.seed(:exsss, {1, 2, 3})

    case mode do
      "ruin" -> IterativeGamblingSimulator.start(0.0, 5, 2, 1)
      "survive" -> IterativeGamblingSimulator.start(1.0, 6, 1, 1)
      "original" -> IterativeGamblingSimulator.start()
    end
  end
end

defmodule NativeRandomDraws do
  def main do
    [algorithm] = System.argv()

    case algorithm do
      "exs64" ->
        :rand.seed(:exs64, {1, 2, 3})
        emit()
      "exsss" ->
        :rand.seed(:exsss, {1, 2, 3})
        emit()
      "unseeded" ->
        Enum.each(1..100, fn _ ->
          value = :rand.uniform()
          IO.puts(value >= 0.0 and value < 1.0)
        end)
    end
  end

  defp emit do
    print_samples()
    IO.puts(Enum.join(Enum.shuffle([1, 2, 3, 4, 5]), ","))
    print_samples()
  end

  defp print_samples do
    Enum.each(1..8, fn _ ->
      <<bits::64>> = <<:rand.uniform()::float>>
      IO.puts(bits)
    end)
  end
end
