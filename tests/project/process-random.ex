defmodule ProcessRandom do
  use GenServer

  # Each process has a generator of its own, seeded or not, which stays with it
  # wherever it runs.
  def run do
    seeded()
    unseeded()
    main_receives()
    server()
    sleeping()
  end

  # Seeded: the same numbers as Elixir. Each process has its own generator.
  def seeded do
    :rand.seed(:exsss, {1, 2, 3})
    IO.inspect(draws(3))
    parent = self()

    pids =
      for n <- [5, 6, 7, 8] do
        spawn(fn ->
          :rand.seed(:exsss, {n, n, n})
          first = draws(2)
          send(parent, {:ready, self()})

          receive do
            :go ->
              send(
                parent,
                {n, first, draws(3), Enum.shuffle([1, 2, 3, 4, 5]), Enum.random([10, 20, 30])}
              )
          end
        end)
      end

    for pid <- pids do
      receive do
        {:ready, ^pid} -> :ok
      end
    end

    for pid <- pids, do: send(pid, :go)

    for n <- [5, 6, 7, 8] do
      receive do
        {^n, first, rest, shuffled, random} ->
          IO.inspect({n, first, rest, shuffled, random})
      end
    end

    # Nothing that the others did moved this generator.
    IO.inspect(draws(3))
    IO.inspect({:rand.uniform() < 0.2901, :rand.uniform() < 0.5})
  end

  # What an unseeded process draws is random, so only the count and range are
  # certain. It does not move the generator of its parent.
  def unseeded do
    :rand.seed(:exsss, {1, 2, 3})
    IO.inspect(draws(4))
    a = Task.await(Task.async(fn -> draws(4) end))
    b = Task.await(Task.async(fn -> draws(4) end))

    IO.inspect({length(a), Enum.all?(a, fn n -> n in 1..1_000_000 end)})
    IO.inspect({length(b), Enum.all?(b, fn n -> n in 1..1_000_000 end)})
    IO.inspect(draws(4))
  end

  # The main process draws between the answers of another one.
  def main_receives do
    :rand.seed(:exs64, {7, 8, 9})
    echo = spawn(fn -> echo() end)

    for n <- 1..5 do
      send(echo, {self(), n})

      receive do
        ^n -> IO.inspect({n, draws(1)})
      end
    end

    send(echo, :stop)
  end

  defp echo do
    receive do
      {from, n} ->
        send(from, n)
        echo()

      :stop ->
        :ok
    end
  end

  # As the only random function of a program.
  def uniform_alone do
    Enum.each(1..20, fn _ ->
      value = :rand.uniform()
      IO.inspect(value >= 0.0 and value < 1.0)
    end)
  end

  # The older module returns the seed before, and a new process has none.
  def legacy_alone do
    IO.inspect(:random.seed({1, 2, 3}))
    IO.inspect(for _ <- 1..3, do: :random.uniform(1000))
    parent = self()

    spawn(fn ->
      before = :random.seed({4, 5, 6})
      send(parent, {before, for(_ <- 1..3, do: :random.uniform(1000))})
    end)

    receive do
      {before, drawn} -> IO.inspect({before, drawn})
    end

    IO.inspect(for _ <- 1..3, do: :random.uniform(1000))
  end

  def draws(count), do: for(_ <- 1..count, do: :rand.uniform(1_000_000))

  def init(seed) do
    :rand.seed(:exsss, {seed, seed, seed})
    {:ok, seed}
  end

  def handle_call(:draw, _from, state), do: {:reply, :rand.uniform(1000), state}

  def server do
    {:ok, a} = GenServer.start_link(__MODULE__, 1)
    {:ok, b} = GenServer.start_link(__MODULE__, 2)
    for _ <- 1..4, do: IO.inspect({GenServer.call(a, :draw), GenServer.call(b, :draw)})
  end

  def sleeping do
    parent = self()

    pid =
      spawn(fn ->
        :rand.seed(:exsss, {4, 5, 6})
        send(parent, :rand.uniform(1000))
        :erlang.hibernate(__MODULE__, :awake, [parent])
      end)

    receive do
      n -> IO.inspect(n)
    end

    send(pid, :wake)

    receive do
      n -> IO.inspect(n)
    end
  end

  def awake(parent) do
    receive do
      :wake -> send(parent, :rand.uniform(1000))
    end
  end
end
