Code.require_file("case_funs.ex", __DIR__)

defmodule ErlangTranslationCases do
  @moduledoc false
  # Calls for the Erlang translation oracle: hand-picked edge cases plus
  # inputs drawn from a fixed seed, so every run makes the same calls.

  @inputs [[], [1], [1, 2, 3], [3, 1, 2], [-1, 0, 5, 8], [:a, :b], [{:k, 1}, {:j, 2}, {:k, 3}], [1.5, 2], "abc"]
  @small [0, 1, 2, 3, -1, :a, 1.5, [], {:k, 1}]

  def calls do
    :rand.seed(:exsss, {101, 202, 303})

    [
      translation_basics: basics(),
      translation_effects: effects(),
      lists: lists() ++ random(300, &random_lists/0),
      string: strings() ++ random(250, &random_string/0),
      base64: base64() ++ random(80, &random_base64/0),
      proplists: proplists() ++ random(80, &random_proplists/0),
      orddict: orddict() ++ random(60, &random_orddict/0),
      queue: queue() ++ random(80, &random_queue/0),
      sets: sets() ++ random(60, &random_sets/0),
      gb_trees: gb_trees(),
      calendar: calendar() ++ random(60, &random_calendar/0),
      uri_string: uri_string() ++ random(80, &random_uri/0)
    ]
  end

  defp random(count, generate), do: for(_ <- 1..count, do: generate.())

  defp basics do
    for(x <- @small ++ @inputs, do: {:classify, [x]}) ++
      for(l <- @inputs, do: {:sum, [l]}) ++
      for(l <- @inputs, limit <- [0, 2, 10], do: {:tally, [l, limit]}) ++
      for(a <- [7, -7, 0, 1.0], b <- [2, 0, -3], do: {:safe_div, [a, b]}) ++
      for(l <- @inputs, do: {:squares, [l]})
  end

  defp effects do
    for(m <- [%{}, %{count: 1}, %{a: 2}], k <- [:a, :count, 1], do: {:map_ops, [m, k]}) ++
      [{:map_ops, [:not_a_map, :a]}] ++
      for(m <- [%{}, %{a: 1}, %{1 => :x}], k <- [:a, 1], do: {:key_lookup, [k, m]}) ++
      [{:key_lookup, [:a, :not_a_map]}] ++
      for(b <- [<<3, "abcde">>, <<0>>, <<9, 1, 2>>, <<0xAB, 0xCD>>, <<1::1>>, "", <<255, 1>>], do: {:decode, [b]}) ++
      for(x <- [:throw, :exit, :error, 1, 2, 5, :other], do: {:caught, [x]}) ++
      for(n <- [0, 1, 5], do: {:mailbox, [n]}) ++
      for(x <- [{:ok, 1}, {:error, 2}, :ok], do: {:strict, [x]}) ++
      for(x <- [1, -1, 0], do: {:sign, [x]}) ++
      for(x <- [:hi, [1, 2], %{k: 1}], do: {:echo, [x]}) ++
      for(limit <- [0, 5, 10, 100], wait <- [0, 1], do: {:pick, [limit, wait]}) ++
      for(l <- [[], [1, 2, 3], [5]], do: {:counter, [l]}) ++
      [
        {:dynamic, [:lists, :reverse, [[1, 2]]]},
        {:dynamic, [:erlang, :hd, [[]]]},
        {:dynamic, [:nope, :f, []]},
        {:dynamic, [:erlang, :throw, [:t]]},
        {:dynamic, [:erlang, :exit, [:e]]}
      ] ++
      for(l <- [[], [1, 2, 3, 4], [:a, 6]], do: {:nested, [l]}) ++
      for(b <- ["", "abc", <<0, 255>>], do: {:bits, [b]}) ++
      for(a <- [1, 1.5, :x], b <- [2, 2.5, :y], do: {:maybe_sum, [a, b]}) ++
      for(t <- [0, 1, -1, :x, 1.5], do: {:nap, [t]}) ++
      for(n <- [0, 1, 3], do: {:drain, [n]}) ++
      for(tag <- [:a, :other], do: {:flush_first, [tag]}) ++
      for(kind <- [:throw, :exit, :error, :none], do: {:rethrow, [kind]})
  end

  defp lists do
    for(l <- @inputs, f <- [:reverse, :sort, :usort, :last, :max, :enumerate], do: {f, [l]}) ++
      for(l <- @inputs, n <- [0, 1, 2, 5], do: {:sublist, [l, n]}) ++
      for(l <- @inputs, do: {:flatten, [[l, [l]]]}) ++
      for(l <- @inputs, x <- [1, :a], do: {:delete, [x, l]}) ++
      for(l <- @inputs, n <- [1, 2], do: {:split, [n, l]}) ++
      for(l <- @inputs, do: {:keyfind, [:k, 1, l]}) ++
      for(l <- @inputs, do: {:zip, [l, l]}) ++
      for(l <- @inputs, do: {:foldl, [&ErlangTranslationCases.Funs.cons/2, [], l]}) ++
      for(l <- @inputs, do: {:filtermap, [&ErlangTranslationCases.Funs.double_integer/1, l]})
  end

  defp random_lists do
    list = random_list(2)
    pairs = for _ <- 1..:rand.uniform(6), do: {random_atom(), random_leaf()}
    numbers = for _ <- 0..:rand.uniform(8), do: random_number()

    Enum.random([
      {:sort, [list]},
      {:usort, [list]},
      {:reverse, [list]},
      {:keysort, [1, pairs]},
      {:ukeysort, [1, pairs]},
      {:keyfind, [random_atom(), 1, pairs]},
      {:keydelete, [random_atom(), 1, pairs]},
      {:keystore, [random_atom(), 1, pairs, {:z, 0}]},
      {:merge, [Enum.sort(list), Enum.sort(random_list(1))]},
      {:sublist, [list, :rand.uniform(4), :rand.uniform(4) - 1]},
      {:nthtail, [:rand.uniform(5) - 1, list]},
      {:split, [:rand.uniform(5) - 1, list]},
      {:partition, [&is_integer/1, list]},
      {:foldr, [&ErlangTranslationCases.Funs.cons/2, [:end], list]},
      {:flatten, [[list, [random_list(1)]]]},
      {:zip3, [list, list, list]},
      {:unzip, [pairs]},
      {:duplicate, [:rand.uniform(4) - 1, random_leaf()]},
      {:seq, [:rand.uniform(10) - 5, :rand.uniform(10) - 5]},
      {:droplast, [list]},
      {:sum, [numbers]},
      {:max, [numbers]},
      {:member, [random_leaf(), list]},
      {:subtract, [list, random_list(1)]},
      {:append, [[list, random_list(1)]]},
      {:nth, [:rand.uniform(4), list]},
      {:dropwhile, [&is_integer/1, list]},
      {:splitwith, [&is_atom/1, list]},
      {:join, [:sep, list]},
      {:search, [&is_tuple/1, list]}
    ])
  end

  defp strings do
    texts = ["", "abc", " padded ", "héllo wörld", ~c"chars", "a,b,,c", "ÅÄÖ"]

    for(s <- texts, do: {:uppercase, [s]}) ++
      for(s <- texts, do: {:trim, [s]}) ++
      for(s <- ["a,b,,c", "abc", ""], do: {:split, [s, ","]}) ++
      for(s <- ["a,b,,c", "abc"], do: {:split, [s, ",", :all]}) ++
      for(s <- ["abc", "héllo", ""], f <- [:length, :reverse, :to_graphemes], do: {f, [s]}) ++
      for(s <- ["hello world", "abc"], p <- ["o", "zz"], do: {:find, [s, p]}) ++
      for(s <- ["  12 ", "x", "42abc"], do: {:to_integer, [s]})
  end

  @alphabet ~c"ab ,.-xyzÅéö🍊" ++ [0x0301]

  defp random_text do
    chars = for _ <- 0..:rand.uniform(10), do: Enum.random(@alphabet)
    if :rand.uniform(2) == 1, do: List.to_string(chars), else: chars
  end

  defp random_string do
    s = random_text()
    p = Enum.random(["a", ",", " ", "é", "xy", "🍊"])

    Enum.random([
      {:split, [s, p, Enum.random([:leading, :trailing, :all])]},
      {:trim, [s, Enum.random([:leading, :trailing, :both]), ~c" ,"]},
      {:lowercase, [s]},
      {:uppercase, [s]},
      {:casefold, [s]},
      {:titlecase, [s]},
      {:slice, [s, :rand.uniform(4) - 1, :rand.uniform(5) - 1]},
      {:pad, [s, :rand.uniform(12), Enum.random([:leading, :trailing, :both]), ?*]},
      {:replace, [s, p, "<>", Enum.random([:leading, :trailing, :all])]},
      {:lexemes, [s, ~c" ,"]},
      {:find, [s, p, Enum.random([:leading, :trailing])]},
      {:equal, [s, random_text(), true]},
      {:length, [s]},
      {:reverse, [s]},
      {:next_grapheme, [s]},
      {:to_graphemes, [s]},
      {:prefix, [s, p]},
      {:chomp, [s]},
      {:is_empty, [s]}
    ])
  end

  defp base64 do
    for(b <- ["", "a", "ab", "abc", "hello world", <<0, 255, 128>>, :binary.copy("xyz", 50)], do: {:encode, [b]}) ++
      for(b <- ["", "YQ==", "YWI=", "YWJj", "aGVsbG8gd29ybGQ=", "!!", "YW"], do: {:decode, [b]}) ++
      for(b <- ["abc", <<1, 2, 3, 4>>], do: {:encode_to_string, [b]}) ++
      for(b <- ["abc", "hello"], opts <- [%{padding: false}, %{mode: :urlsafe}], do: {:encode, [b, opts]})
  end

  defp random_base64 do
    bytes = :rand.bytes(:rand.uniform(20) - 1)
    encoded = :base64.encode(bytes)
    corrupt = if byte_size(encoded) > 0, do: binary_part(encoded, 0, :rand.uniform(byte_size(encoded))), else: "="

    Enum.random([
      {:encode, [bytes]},
      {:decode, [encoded]},
      {:decode, [corrupt]},
      {:mime_decode, [corrupt <> "\n" <> encoded]},
      {:encode, [bytes, %{mode: :urlsafe, padding: false}]},
      {:decode_to_string, [encoded]}
    ])
  end

  defp proplists do
    for(l <- @inputs, k <- [:k, :j, :a, 1], do: {:get_value, [k, l]}) ++
      for(l <- @inputs, k <- [:k, :a], do: {:get_all_values, [k, l]}) ++
      for(l <- @inputs, do: {:compact, [l]}) ++
      for(l <- @inputs, k <- [:k, :a], do: {:delete, [k, l]})
  end

  defp random_proplist do
    for _ <- 0..:rand.uniform(5), do: Enum.random([random_atom(), {random_atom(), random_leaf()}, {random_atom(), true}])
  end

  defp random_proplists do
    list = random_proplist()
    key = random_atom()

    Enum.random([
      {:get_value, [key, list, :default]},
      {:get_bool, [key, list]},
      {:lookup_all, [key, list]},
      {:is_defined, [key, list]},
      {:get_keys, [list]},
      {:split, [list, [[key], [random_atom()]]]},
      {:unfold, [list]},
      {:compact, [list]},
      {:to_map, [list]}
    ])
  end

  defp orddict do
    dicts = [[], [{1, :a}], [{1, :a}, {2, :b}]]

    for(l <- dicts, k <- [0, 1, 2, 3], do: {:store, [k, :v, l]}) ++
      for(l <- dicts, k <- [1, 3], do: {:find, [k, l]}) ++
      for(l <- @inputs, do: {:from_list, [Enum.map(List.wrap(l), &{&1, &1})]})
  end

  defp random_orddict do
    dict = :orddict.from_list(for _ <- 0..:rand.uniform(6), do: {:rand.uniform(8), random_leaf()})
    key = :rand.uniform(8)

    Enum.random([
      {:store, [key, :new, dict]},
      {:erase, [key, dict]},
      {:fetch, [key, dict]},
      {:update_counter, [key, 1, Enum.map(dict, fn {k, _} -> {k, 0} end)]},
      {:append, [key, :x, Enum.map(dict, fn {k, _} -> {k, []} end)]},
      {:merge, [&ErlangTranslationCases.Funs.pair_values/3, dict, :orddict.from_list([{key, :other}])]},
      {:filter, [&ErlangTranslationCases.Funs.even_key/2, dict]},
      {:fold, [&ErlangTranslationCases.Funs.swap_cons/3, [], dict]}
    ])
  end

  defp queue do
    lists = Enum.filter(@inputs, &is_list/1)

    for(l <- @inputs, do: {:from_list, [l]}) ++
      for(l <- lists, x <- [0, :z], do: {:in, [x, :queue.from_list(l)]}) ++
      for(l <- lists, f <- [:out, :reverse, :len], do: {f, [:queue.from_list(l)]}) ++
      for(l <- lists, do: {:to_list, [:queue.join(:queue.from_list(l), :queue.from_list(Enum.reverse(l)))]})
  end

  defp random_queue do
    q = :queue.from_list(random_list(1))

    Enum.random([
      {:in_r, [random_leaf(), q]},
      {:out_r, [q]},
      {:peek, [q]},
      {:peek_r, [q]},
      {:drop, [q]},
      {:split, [:rand.uniform(:queue.len(q) + 1) - 1, q]},
      {:filter, [&is_integer/1, q]},
      {:member, [random_leaf(), q]},
      {:to_list, [:queue.cons(:c, :queue.snoc(q, :s))]},
      {:all, [&is_atom/1, q]}
    ])
  end

  defp sets do
    lists = Enum.filter(@inputs, &is_list/1)

    for(l <- lists, do: {:from_list, [l]}) ++
      for(l <- lists, x <- [1, :a], do: {:is_element, [x, :sets.from_list(l)]}) ++
      for(l <- lists, do: {:to_list, [:sets.union(:sets.from_list(l), :sets.from_list([9]))]})
  end

  defp random_sets do
    a = :sets.from_list(random_list(1), version: 2)
    b = :sets.from_list(random_list(1), version: 2)

    Enum.random([
      {:union, [a, b]},
      {:intersection, [a, b]},
      {:subtract, [a, b]},
      {:is_subset, [a, b]},
      {:is_disjoint, [a, b]},
      {:size, [a]},
      {:add_element, [random_leaf(), a]},
      {:del_element, [random_leaf(), a]},
      {:filter, [&is_integer/1, a]}
    ])
  end

  defp gb_trees do
    trees = [[], [{1, :a}], [{1, :a}, {2, :b}, {3, :c}]]

    for(l <- trees, do: {:from_orddict, [l]}) ++
      for(l <- trees, k <- [0, 2], do: {:lookup, [k, :gb_trees.from_orddict(l)]}) ++
      for(k <- [4, 0], do: {:to_list, [:gb_trees.insert(k, :new, :gb_trees.from_orddict(List.last(trees)))]})
  end

  defp calendar do
    for(d <- [{2024, 2, 29}, {2023, 2, 29}, {1970, 1, 1}, {2000, 12, 31}], do: {:valid_date, [d]}) ++
      for(d <- [{2024, 2, 29}, {1970, 1, 1}], do: {:day_of_the_week, [d]}) ++
      for(d <- [{{2024, 2, 29}, {12, 30, 0}}, {{1970, 1, 1}, {0, 0, 0}}], do: {:datetime_to_gregorian_seconds, [d]}) ++
      for(s <- [0, 63_000_000_000, 63_871_000_000], do: {:gregorian_seconds_to_datetime, [s]}) ++
      for(y <- [1900, 2000, 2023, 2024], do: {:is_leap_year, [y]})
  end

  defp random_calendar do
    date = {:rand.uniform(400) + 1800, :rand.uniform(13), :rand.uniform(31)}
    seconds = :rand.uniform(100_000_000_000)

    Enum.random([
      {:valid_date, [date]},
      {:last_day_of_the_month, [elem(date, 0), :rand.uniform(12)]},
      {:gregorian_seconds_to_datetime, [seconds]},
      {:iso_week_number, [{elem(date, 0), :rand.uniform(12), :rand.uniform(28)}]},
      {:date_to_gregorian_days, [{elem(date, 0), :rand.uniform(12), :rand.uniform(28)}]},
      {:seconds_to_daystime, [seconds - 50_000_000_000]},
      {:rfc3339_to_system_time, [Enum.random([~c"2024-02-29T12:30:00Z", ~c"1999-12-31T23:59:60+01:00", ~c"bad"])]}
    ])
  end

  defp uri_string do
    for(u <- ["https://example.com/a/b?x=1#f", "mailto:user@host", "/relative/path", "http://[::1]:8080/", "%zz"], do: {:parse, [u]}) ++
      for(u <- ["https://example.com/a/b?x=1#f", "http://h/a/../b/./c"], do: {:normalize, [u]}) ++
      for(q <- ["a=1&b=2", "x=%20y", ""], do: {:dissect_query, [q]})
  end

  defp random_uri do
    scheme = Enum.random(["http", "https", "ftp", "HTTP"])
    host = Enum.random(["example.com", "Ex.AMPLE.org", "[::1]", "127.0.0.1", "h%41st"])
    port = Enum.random(["", ":80", ":8080", ":"])
    path = Enum.random(["", "/", "/a/b", "/a/../b/./c", "/%7Euser", "/sp ace"])
    query = Enum.random(["", "?a=1&b=2", "?x=%20y&x=2", "?"])
    uri = "#{scheme}://#{host}#{port}#{path}#{query}"

    Enum.random([
      {:parse, [uri]},
      {:normalize, [uri]},
      {:recompose, [:uri_string.parse(uri)]},
      {:dissect_query, [String.trim_leading(query, "?")]},
      {:compose_query, [[{"a", "1"}, {"b c", "d&e"}, {"f", true}]]},
      {:percent_decode, [Enum.random(["%41%42", "%zz", "a%2"])]},
      {:quote, [path]},
      {:unquote, [path]},
      {:resolve, ["../x?y", uri]}
    ])
  end

  ## Random terms

  defp random_atom, do: Enum.random([:a, :b, :c, :k, :z])

  defp random_number do
    case :rand.uniform(4) do
      1 -> :rand.uniform(200) - 100
      2 -> :rand.uniform() * 100 - 50
      3 -> 2 ** 70 - :rand.uniform(1000)
      4 -> 0
    end
  end

  defp random_leaf do
    case :rand.uniform(5) do
      1 -> random_atom()
      2 -> :rand.bytes(:rand.uniform(4) - 1)
      _ -> random_number()
    end
  end

  defp random_list(depth), do: for(_ <- 0..:rand.uniform(6), do: random_term(depth))

  defp random_term(0), do: random_leaf()

  defp random_term(depth) do
    case :rand.uniform(6) do
      1 -> random_list(depth - 1)
      2 -> List.to_tuple(random_list(depth - 1))
      3 -> {random_atom(), random_term(depth - 1)}
      _ -> random_leaf()
    end
  end
end
