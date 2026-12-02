defmodule ListAtomContract do
  def main do
    IO.inspect(List.to_existing_atom([]) === :"")
    IO.inspect(List.to_existing_atom(String.to_charlist("Elixir")) === Elixir)
    IO.inspect(List.to_existing_atom(String.to_charlist("fixed_native_atom")) === :fixed_native_atom)

    for chars <- [String.to_charlist("fresh_exnative_atom_20261201"), String.to_charlist("αβ"), [0x1F680], [97, 0, 98], List.duplicate(?q, 255)] do
      observe(fn -> List.to_existing_atom(chars) end)
      created = List.to_atom(chars)
      IO.inspect(Atom.to_string(created))
      IO.inspect(List.to_existing_atom(chars) === created)
    end

    for chars <- [[0xD800], [0x110000], [-1], [1_267_650_600_228_229_401_496_703_205_376], [65, :bad]] do
      observe(fn -> List.to_atom(chars) end)
      observe(fn -> List.to_existing_atom(chars) end)
    end

    oversize = List.duplicate(?q, 256)
    observe(fn -> List.to_existing_atom(oversize) end)
    observe(fn -> List.to_atom(oversize) end)
    ListAtomStaticSeeds.main()
  end

  defp observe(fun) do
    IO.inspect(Atom.to_string(fun.()))
  rescue
    error in [ArgumentError, SystemLimitError] -> IO.inspect({error.__struct__, Exception.message(error)})
  end
end

defmodule ListAtomStaticSeeds do
  def main do
    IO.inspect(Atom.to_string(List.to_existing_atom(String.to_charlist("Elixir.ListAtomStaticSeeds"))))
    IO.inspect(Atom.to_string(List.to_existing_atom(String.to_charlist("seed_from_an_unreached_export"))))
    IO.inspect(Atom.to_string(List.to_existing_atom(String.to_charlist("seed_from_an_unreached_body"))))
    IO.inspect(Atom.to_string(List.to_existing_atom(String.to_charlist("seed_from_a_pattern"))))
    IO.inspect(Atom.to_string(List.to_existing_atom(String.to_charlist("seed_inside_a_literal_pair"))))
  end

  def seed_from_an_unreached_export, do: :seed_from_an_unreached_body
  def match(:seed_from_a_pattern), do: :matched
  def literal, do: {:marker, {:seed_inside_a_literal_pair, 1}}
end

defmodule ListAtomActors do
  def main do
    parent = self()
    left = spawn(fn -> create_atom(parent, :left) end)
    right = spawn(fn -> create_atom(parent, :right) end)

    receive do
      :left_ready -> :ok
    end

    receive do
      :right_ready -> :ok
    end

    send(left, :start)
    send(right, :start)

    first =
      receive do
        {:left, atom} -> atom
      end

    second =
      receive do
        {:right, atom} -> atom
      end

    IO.inspect(first === second)
    IO.inspect(List.to_existing_atom(name()) === first)
    IO.inspect(Atom.to_string(second))
  end

  defp create_atom(parent, side) do
    case side do
      :left -> send(parent, :left_ready)
      :right -> send(parent, :right_ready)
    end

    receive do
      :start -> send(parent, {side, List.to_atom(name())})
    end
  end

  defp name, do: String.to_charlist("native_concurrent_atom_20261202")
end
