# Literals, containers and Kernel's arithmetic and comparisons, which
# expand to calls to :erlang, as the values run/0 returns.
defmodule EvalCase.RegexEscape do
  def run do
    {Regex.escape(""), Regex.escape("plain"), Regex.escape(<<0, 255, ?., ?#, 11>>),
     Regex.escape(".^$*+?()[]{}|#-\\\t\n\f\r ")}
  end
end

defmodule EvalCase.AtomNames do
  def run do
    [Atom.to_charlist(Plug.Builder), :erlang.atom_to_list(:""), Atom.to_charlist(:"é🐈"),
     attempt("not an atom")]
  end

  defp attempt(value) do
    :erlang.atom_to_list(value)
  catch
    kind, reason -> {kind, reason}
  end
end

defmodule EvalCase.Copy do
  def run do
    [:binary.copy(<<0, 255>>, 3), :binary.copy("one", 0), :binary.copy("", 5),
     attempt(<<1::4>>, 0), attempt(:atom, 2), attempt("x", -1)]
  end

  defp attempt(bytes, count) do
    :binary.copy(bytes, count)
  catch
    kind, reason -> {kind, reason}
  end
end

defmodule EvalCase.Literals do
  def run do
    {:atom, 1, 2.5, "binary", [1, 2 | [3]], {1, 2, 3}, %{a: 1, b: [2]}, [1 | 2], {}, %{}}
  end
end

defmodule EvalCase.PathSegments do
  def run do
    [
      Path.join(["deps/view", "priv", "static", "view.js"]),
      Path.join(["deps/view", ~c"priv", [233]]),
      Path.join(["a", "b///", "/c/"]),
      Path.join(["a/", "", "./b", "..", "c"]),
      Path.join(["only/"]),
      Path.join("dir/", "/file/"),
      Path.join("/", "file"),
      Path.split("priv/gettext/en/LC_MESSAGES/errors.po"),
      Path.split(""),
      Path.split("/"),
      Path.split("//a///b/"),
      Path.split("./foo/../bar/."),
      Path.split(~c"/café/été"),
      Path.split(["hé", 47, 98]),
      Path.split(<<255, 47, 0>>),
      Path.expand("../view", "/app/lib"),
      Path.expand("/app/./a/../lib/", "/ignored"),
      Path.expand(~c"../a/é", ~c"/app/lib"),
      Path.expand("../../..", "/root"),
      Path.expand(".", "/app//lib/"),
      Path.expand("", "/app/lib"),
      Path.expand("~user", "/app")
    ]
  end
end

defmodule EvalCase.EnumerableLookup do
  def run do
    [
      Enumerable.impl_for([]),
      Enumerable.impl_for([1 | :tail]),
      Enumerable.impl_for(%{}),
      Enumerable.impl_for(1..3),
      Enumerable.impl_for(fn -> 1 end),
      Enumerable.impl_for(:atom),
      Enumerable.impl_for(42),
      Enumerable.impl_for({1, 2}),
      Enumerable.impl_for("binary")
    ]
  end
end

defmodule EvalCase.Arithmetic do
  def run do
    x = 7
    y = 2
    [x + y, x - y, x * y, x / y, div(x, y), rem(x, y), rem(-x, y), div(-x, y), -x, abs(-3), 1 + 2.0, max(x, y), min(x, 1.5), trunc(2.7), round(-2.5)]
  end
end

defmodule EvalCase.Comparisons do
  def run do
    [1 == 1.0, 1 === 1.0, 1 != 2, 1 !== 1.0, 1 < :atom, :atom < {}, {} < %{}, %{} < [], [] < "", {1, 2} < {1, 3}, [1, 2] > [1], not true]
  end
end

defmodule EvalCase.Data do
  def run do
    tuple = {:a, :b, :c}
    map = %{one: 1, two: 2}
    list = [1, 2, 3]
    [elem(tuple, 1), put_elem(tuple, 0, :z), tuple_size(tuple), map_size(map), %{map | one: 10}, map.two, hd(list), tl(list), length(list), list ++ [4], list -- [2], is_list(list), is_map(map), is_atom(nil), is_boolean(false), is_number(1.0)]
  end
end

defmodule EvalCase.StrictStruct do
  defstruct [:first, mode: :default]

  def run do
    [
      struct(__MODULE__),
      struct(__MODULE__, first: :a, other: 2, first: :b),
      struct(__MODULE__, %{mode: :other, first: 9, unknown: true}),
      struct(struct(__MODULE__, first: 1), __struct__: Other, mode: 2),
      struct!(__MODULE__),
      struct!(__MODULE__, first: 1, first: 2),
      struct!(__MODULE__, %{mode: :other}),
      for(pair <- %{mode: :other}, do: pair),
      for(pair <- %{1.5 => :float}, do: pair),
      unknown()
    ]
  end

  defp unknown do
    struct!(__MODULE__, missing: 1)
  rescue
    KeyError -> :missing_key
  end
end

defmodule EvalCase.Structs do
  def run do
    range = 1..9//2
    [
      range,
      %Range{range | last: 6},
      kind(range),
      kind(%{__struct__: "Range"}),
      kind(%{}),
      start(range),
      start(%{__struct__: Other, first: 1}),
      start(%{first: 1}),
      for(i <- 5..1//-2, do: i),
      for(i <- 1..5//-1, do: i),
      for(i <- 9223372036854775807..9223372036854775809, do: i),
      Enum.to_list(0..4//2)
    ]
  end

  defp kind(%name{}), do: name
  defp kind(_), do: nil
  defp start(%Range{first: number}), do: number
  defp start(_), do: :other
end

defmodule EvalCase.RelativeUri do
  def run do
    bytes = for byte <- 0..255, into: <<>>, do: <<byte>>
    [
      URI.encode("/users/你好?next=%2F&name=José #top"),
      URI.encode(bytes),
      URI.encode(bytes, &URI.char_unreserved?/1),
      URI.encode(bytes, &URI.char_reserved?/1),
      URI.encode(bytes, &URI.char_unescaped?/1),
      URI.encode(bytes, fn n -> if n == 0, do: :keep, else: nil end),
      URI.encode_www_form(bytes),
      URI.decode(URI.encode(bytes)),
      URI.decode_www_form(URI.encode_www_form(bytes)),
      URI.decode("%%41%2+%ff%a"),
      URI.decode_www_form("%2b+%2+%g2%F"),
      URI.parse(""),
      URI.parse("?#"),
      URI.parse("a/b:c?x?y#z#k"),
      URI.parse("/path%20space"),
      URI.parse("../雪?q=/a#top"),
      URI.new!(""),
      URI.new("?#"),
      URI.new!("/path%20space?x=1&y=2#top"),
      URI.new("./:a?x/y?z")
    ]
  end
end
