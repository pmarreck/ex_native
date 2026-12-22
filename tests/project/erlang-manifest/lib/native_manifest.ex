defmodule NativeManifest do
  # Each entry is exercised on hand-written inputs. The differential
  # check verifies the list of inspected functions against the manifest.
  def main do
    IO.inspect(:base64.encode(<<0, 17, 128>>))
    IO.inspect(:base64.encode(<<251, 255>>, %{mode: :urlsafe, padding: false}))

    IO.inspect(:calendar.datetime_to_gregorian_seconds({{2000, 2, 29}, {23, 59, 59}}))
    IO.inspect(:calendar.date_to_gregorian_days({1900, 3, 1}))
    IO.inspect(:calendar.day_of_the_week({2001, 1, 1}))
    IO.inspect(:calendar.gregorian_seconds_to_datetime(86_400))
    IO.inspect(:calendar.is_leap_year(2100))
    IO.inspect(:calendar.iso_week_number({2021, 1, 3}))
    IO.inspect(:calendar.last_day_of_the_month(2400, 2))
    IO.inspect(:calendar.seconds_to_daystime(-86_401))
    IO.inspect(:calendar.valid_date({1900, 2, 29}))
    IO.inspect(:calendar.rfc3339_to_system_time(~c"2024-02-29T12:30:00Z"))
    946_681_200 = :calendar.rfc3339_to_system_time(~c"1999-12-31T23:59:60+01:00")
    -1 = :calendar.rfc3339_to_system_time("1969-12-31T23:59:59.99Z")
    -3_600 = :calendar.rfc3339_to_system_time("1970-01-01T00:00:00+01")
    900 = :calendar.rfc3339_to_system_time(~c"1970-01-01T00:00:00-00:15")
    0 = :calendar.rfc3339_to_system_time("1970-01-01 00:00:00.1.2z")
    -62_167_219_200 = :calendar.rfc3339_to_system_time("0000-01-01T00:00:00Z")
    253_402_300_799 = :calendar.rfc3339_to_system_time("9999-12-31T23:59:59Z")

    tree = {3, {8, :root, {1, :first, nil, nil}, {21, :last, nil, nil}}}
    IO.inspect(:gb_trees.from_orddict([{1, :a}, {3, :b}, {5, :c}, {7, :d}]))
    {0, nil} = :gb_trees.from_orddict([])
    {1, {:one, 1, nil, nil}} = :gb_trees.from_orddict([{:one, 1}])
    pairs = [{1, :a}, {2, :b}, {3, :c}, {4, :d}, {5, :e}]
    built_tree = :gb_trees.from_orddict(pairs)
    ^pairs = :gb_trees.to_list(built_tree)
    {:value, :b} = :gb_trees.lookup(2, built_tree)
    :none = :gb_trees.lookup(0, built_tree)
    IO.inspect(:gb_trees.lookup(21, tree))
    IO.inspect(:gb_trees.to_list(tree))

    values = [2, 4, 7, 11]
    pairs = [{1, 9}, {2, 5}]
    even = fn x -> rem(x, 2) == 0 end
    IO.inspect(:lists.append([values, [], [15]]))
    IO.inspect(:lists.delete(7, values))
    IO.inspect(:lists.droplast(values))
    IO.inspect(:lists.dropwhile(even, values))
    IO.inspect(:lists.duplicate(3, :test))
    IO.inspect(:lists.enumerate(values))
    IO.inspect(:lists.flatten([[1], [2, [3, 4]]]))
    IO.inspect(:lists.foldl(fn value, acc -> value - acc end, 0, values))
    IO.inspect(:lists.foldr(fn value, acc -> value - acc end, 0, values))
    IO.inspect(:lists.join(0, values))
    IO.inspect(:lists.keydelete(5, 2, pairs))
    IO.inspect(:lists.keyfind(1, 1, pairs))
    IO.inspect(:lists.keystore(2, 1, pairs, {2, 17}))
    IO.inspect(:lists.last(values))
    IO.inspect(:lists.member(7, values))
    IO.inspect(:lists.nth(3, values))
    IO.inspect(:lists.nthtail(2, values))
    IO.inspect(:lists.partition(even, values))
    IO.inspect(:lists.reverse(values))
    IO.inspect(:lists.search(even, values))
    IO.inspect(:lists.seq(2, 6))
    IO.inspect(:lists.splitwith(even, values))
    IO.inspect(:lists.sublist(values, 2))
    IO.inspect(:lists.sublist(values, 2, 2))
    IO.inspect(:lists.unzip(pairs))
    IO.inspect(:lists.zip([3, 4], [5, 6]))
    IO.inspect(:lists.zip3([1], [2], [3]))

    IO.inspect(:orddict.append(1, :b, [{1, [:a]}]))
    IO.inspect(:orddict.erase(1, pairs))
    IO.inspect(:orddict.filter(fn key, _ -> key > 1 end, pairs))
    IO.inspect(:orddict.find(2, pairs))
    IO.inspect(:orddict.fold(fn _, n, total -> n + total end, 0, pairs))
    IO.inspect(:orddict.merge(fn _, a, b -> a + b end, pairs, [{2, 8}]))
    IO.inspect(:orddict.store(3, 12, pairs))
    IO.inspect(:orddict.update_counter(2, 4, pairs))

    options = [{:fast, true}, {:name, :first}, {:name, :second}]
    IO.inspect(:proplists.compact(options))
    IO.inspect(:proplists.get_bool(:fast, options))
    IO.inspect(:proplists.get_value(:name, options, :unknown))
    IO.inspect(:proplists.is_defined(:missing, options))
    IO.inspect(:proplists.lookup_all(:name, options))
    IO.inspect(:proplists.to_map([:fast, {:name, :first}, {:name, :last}, {:fast, false}]), custom_options: [sort_maps: true])
    IO.inspect(:proplists.unfold([:fast, :debug]))
    IO.inspect(:sets.is_element(4, %{4 => [], 7 => []}))
    # Sets use exact keys. Integer and float members with equal numeric
    # values coexist, and repeated insertions do not change the size.
    true = :sets.is_empty(:sets.new())
    left = :sets.from_list([1, 1.0, 3, :shared, 1])
    right = :sets.add_element(2, :sets.from_list([1.0, :shared]))
    false = :sets.is_empty(left)
    IO.inspect(:sets.add_element(1.0, left))
    IO.inspect(:sets.del_element(1, left))
    IO.inspect(:sets.filter(&:erlang.is_integer/1, left))
    IO.inspect(:sets.from_list([:a, {:a, 2}, :a]))
    IO.inspect(:sets.intersection(left, right))
    IO.inspect(:sets.is_disjoint(:sets.del_element(:shared, right), :sets.from_list([1])))
    IO.inspect(:sets.is_subset(:sets.intersection(left, right), right))
    IO.inspect(:sets.size(left))
    IO.inspect(:sets.subtract(left, right))
    IO.inspect(:sets.to_list(:sets.from_list([7, 3, 4, 3])))
    IO.inspect(:sets.union(left, right))

    # OTP uses a hash map above 32 keys. Check every element independently
    # of its enumeration order, then exercise both subtraction branches.
    members = :lists.seq(1, 40)
    wide = :sets.from_list(members)
    pair = :sets.from_list([1, 41])
    true = :lists.sort(:sets.to_list(wide)) == members
    [41] = :sets.to_list(:sets.subtract(pair, wide))
    true = :lists.sort(:sets.to_list(:sets.subtract(wide, pair))) == :lists.seq(2, 40)

    :rejected =
      try do
        :sets.filter(fn _ -> :maybe end, wide)
      catch
        :error, {:bad_filter, :maybe} -> :rejected
      end

    IO.inspect(:translation_basics.classify(-9))
    IO.inspect(:translation_basics.safe_div(2.5, 1))
    IO.inspect(:translation_basics.squares([1.5, 2, 3, 4]))
    IO.inspect(:translation_basics.sum([1.5, 2, 3]))
    IO.inspect(:translation_basics.tally([1, 2.5, 4], 3))
    IO.inspect(:lists.sum([9_007_199_254_740_993, -9_007_199_254_740_992, 0.25]))
    double = fn x -> is_integer(x) and {true, x * 2} end
    IO.inspect(:lists.filtermap(double, [1.5, 2]))
    IO.inspect(:translation_effects.rethrow(:error))
    IO.inspect(:translation_effects.bits(<<0, 85, 170, 255>>))
    IO.inspect(:translation_effects.decode(<<2, "abc">>))
    IO.inspect(:translation_effects.dynamic(:nope, :f, []))
    {:error, :undef} = :translation_effects.dynamic(:not_a_handler, :f, [1, 2])
    {:error, :badarg} = :translation_effects.dynamic(:nope, :f, :bad)
    {:error, :badarg} = :translation_effects.dynamic(:erlang, :hd, [[]])
    {:error, :badarg} = :translation_effects.dynamic(:erlang, :tl, [[]])
    {:error, :badarg} = :translation_effects.dynamic(:erlang, :length, [:bad])
    {:ok, 1} = :translation_effects.dynamic(:erlang, :hd, [[1, 2]])
    {:ok, [2]} = :translation_effects.dynamic(:erlang, :tl, [[1, 2]])
    {:ok, 2} = :translation_effects.dynamic(:erlang, :length, [[1, 2]])
    {:throw, :t} = :translation_effects.dynamic(:erlang, :throw, [:t])
    {:exit, :e} = :translation_effects.dynamic(:erlang, :exit, [:e])
    {:ok, [2, 1]} = :translation_effects.dynamic(:lists, :reverse, [[1, 2]])
    IO.inspect(:translation_effects.key_lookup(:name, %{name: :found}))
    IO.inspect(:translation_effects.map_ops(%{}, :__struct__), custom_options: [sort_maps: true])
    IO.inspect(:translation_effects.nap(0))
    IO.inspect(:translation_effects.sign(-2))
    IO.inspect(:translation_effects.strict({:ok, 42}))
    IO.inspect(:base64.decode("UlVTVA=="))
    IO.inspect(:base64.decode_to_string("QUJD"))
    IO.inspect(:base64.encode_to_string(<<1, 2>>))
    IO.inspect(:base64.mime_decode("Q U J D\n"))

    IO.inspect(:lists.keysort(2, pairs))
    IO.inspect(:lists.max(values))
    IO.inspect(:lists.merge(values, [1, 5, 9]))
    IO.inspect(:lists.sort([3, 8, 1, 3]))
    IO.inspect(:lists.split(2, values))
    IO.inspect(:lists.subtract(values, [4, 11]))
    IO.inspect(:lists.ukeysort(1, [{2, :x}, {1, :y}, {2, :z}]))
    IO.inspect(:lists.usort([7, 9, 3, 7, 9]))
    IO.inspect(:orddict.fetch(1, pairs))
    IO.inspect(:orddict.from_list([{2, 5}, {1, 3}, {2, 9}]))
    IO.inspect(:proplists.delete(:fast, options))
    IO.inspect(:proplists.get_all_values(:name, options))
    IO.inspect(:proplists.get_keys([{:name, :first}, {:name, :second}]))
    IO.inspect(:proplists.get_value(:name, options))
    IO.inspect(:proplists.split(options, [:name, :fast]))

    queue = {[8, 6], [1, 3]}
    IO.inspect(:queue.all(even, queue))
    IO.inspect(:queue.drop(queue))
    IO.inspect(:queue.filter(even, queue))
    IO.inspect(:queue.from_list(values))
    IO.inspect(:queue.in(9, queue))
    IO.inspect(:queue.in_r(9, queue))
    IO.inspect(:queue.len(queue))
    IO.inspect(:queue.member(6, queue))
    IO.inspect(:queue.out(queue))
    IO.inspect(:queue.out_r(queue))
    IO.inspect(:queue.peek(queue))
    IO.inspect(:queue.peek_r(queue))
    IO.inspect(:queue.reverse(queue))
    IO.inspect(:queue.split(2, queue))
    IO.inspect(:queue.to_list(queue))

    IO.inspect(:string.chomp("a\r\nb\r\n\n"))
    ~c"a\r" = :string.chomp(~c"a\r\r\n")
    "" = :string.chomp("\n\r\n")
    <<255>> = :string.chomp(<<255, 13, 10, 10>>)
    "a\r" = :string.chomp("a\r")
    :exact =
      case :string.chomp(~c"ab\n") do
        [?a] -> :short
        [?a, ?b, _] -> :long
        [[?a], ?b] -> :nested
        [?a, ?b] -> :exact
        _ -> :wrong
      end

    :nested =
      case :string.to_graphemes(~c"áb") do
        [?a, 769, ?b] -> :flat
        [[?a, 769], ?b] -> :nested
        _ -> :wrong
      end
    IO.inspect(:string.is_empty([[], <<>>, [[], <<>>]]))
    false = :string.is_empty([[], [<<>>, ?a]])
    IO.inspect(:string.length("áb"))
    IO.inspect(:string.next_grapheme("áb"))
    IO.inspect(:string.reverse("áb\r\n"))
    IO.inspect(:string.slice("ábc", 1, 1))
    IO.inspect(:string.titlecase("test"))
    IO.inspect(:string.to_graphemes([?a, 0x301, ?b, 13, 10]))
    IO.inspect(:string.lexemes(" a, ,b,, c ", ~c" ,"))
    [~c"a", ~c"b"] = :string.lexemes(~c"a, b", ~c", ")
    ["á", "b"] = :string.lexemes("á,b", [?,])
    ["b"] = :string.lexemes("áb", [~c"á"])
    ["áb"] = :string.lexemes("áb", [?a])
    ["a", "b"] = :string.lexemes("áb", [769])
    [""] = :string.lexemes("", [])
    [] = :string.lexemes("", [?,])
    [["a"], "b"] = :string.lexemes(["a", ",b"], [?,])
    [["b"], "b"] = :string.lexemes(["ab", "ab"], [?a])
    IO.inspect(:string.split("a,b,,c", ","))
    IO.inspect(:string.split("a,b,,c", ",", :all))
    IO.inspect(:string.replace("a,b,,c", ",", "!", :all))
    ["a", ""] = :string.split("aaa", "aa", :trailing)
    ["", "a"] = :string.split("aaa", "aa", :all)
    ["áb"] = :string.split("áb", "a", :all)
    [~c"a", [], ~c"b"] = :string.split(~c"a,,b", ",", :all)
    [~c"a", "!", ~c"b"] = :string.replace(~c"a,b", ",", "!", :leading)
    [[], ""] = :string.split(["a", "b"], "ab")
    [[], [98, "z"]] = :string.split([~c"ab", "z"], "a", :all)
    ["a", ["", "c"]] = :string.split(["a", "b", "c"], "b")
    ["abc"] = :string.split("abc", "", :all)
    ["abc"] = :string.split("abc", [[]], :all)
    [~c"abc"] = :string.split(~c"abc", [""], :leading)
    ["abc"] = :string.replace("abc", [""], "x", :all)
    [<<97, 255>>, "b"] = :string.lexemes(<<97, 255, 44, 98>>, [?,])
    [["a", <<255>>]] = :string.lexemes(["a", <<255>>], [?,])
    {:badarg, <<255>>} =
      try do
        :string.lexemes(<<97, 44, 255>>, [?,])
      catch
        :error, reason -> reason
      end

    {:badarg, <<255>>} =
      try do
        :string.lexemes([<<255>>], [?,])
      catch
        :error, reason -> reason
      end

    [["\u0301\u0301x", "y"]] = :string.split(["\u0301\u0301x", "y"], [769, ?x])
    ["\u0301", ""] = :string.split(["\u0301\u0301x"], [769, ?x])
    [~c"a", []] = :string.split(~c"aaa", "aa", :trailing)
    ["a", ""] = :string.split(["a", "a", "a"], "aa", :trailing)
    [~c"ab", ["", ""]] = :string.split([~c"ab", "ab", ""], "ab", :trailing)
    IO.inspect(:string.find("hello", "l"))
    IO.inspect(:string.find("aaa", "aa", :trailing))
    :nomatch = :string.find(["á́", "b"], "́")
    ["́́", "b"] = :string.find(["á́", "b"], "́́")
    ["a", "ab"] = :string.find(["za", "ab"], "aa", :leading)
    "aa" = :string.find(["aaa"], "aa", :trailing)
    ["a", "a"] = :string.find(["aa", "a"], "aa", :trailing)
    "abc" = :string.find(<<255, 97, 98, 99>>, "ab")
    "abc" = :string.find("abc", [])
    ~c"abca" = :string.find(~c"ababca", ~c"abc")
    IO.inspect(:string.prefix("áb", "á"))
    IO.inspect(:string.pad("áb", 5, :both, ?x))
    :nomatch = :string.prefix("áb", "a")
    :nomatch = :string.prefix("báb", "ba")
    :nomatch = :string.prefix("🇦🇧🇨", "🇦🇧")
    ["", "bc"] = :string.prefix(["a", "bc"], "a")
    "c" = :string.prefix(["a", "bc"], "ab")
    ~c"b" = :string.prefix(~c"ab", "a")
    <<255>> = :string.prefix(<<97, 255>>, ~c"a")
    [[], "ab"] = :string.pad("ab", -1, :leading, ?x)
    ["ab", ?x, ?x] = :string.pad("ab", 4, :trailing, ?x)
    [~c"x", "ab", ~c"x", ?x] = :string.pad("ab", 5, :both, ?x)
    [[~c"á"], ~c"ab", [~c"á"]] = :string.pad(~c"ab", 4, :both, ~c"á")
    IO.inspect(:string.equal(["Stra", ~c"ße"], "STRASSE", true))
    true = :string.equal(~c"İ", "i̇", true)
    true = :string.equal("ςΣσ", ~c"σσσ", true)
    false = :string.equal("ß", ~c"SS", false)
    true = :string.equal(~c"abc", "abc", false)
    false = :string.equal("a", "b", false)
    false = :string.equal([], <<255>>, false)
    false = :string.equal(~c"a", <<97,255>>, false)
    true = :string.equal([], [[], ""], false)
    false = :string.equal("ẞ", "s", true)
    true = :string.equal(<<65,255>>, <<97,255>>, true)
    false = :string.equal(<<97,255>>, "b", true)
    {:badarg, <<255>>} = try do
      :string.equal(<<97,255>>, "ab", true)
    catch
      :error, reason -> reason
    end
    IO.inspect(:string.uppercase("Straße éﬃ"))
    IO.inspect(:string.lowercase("ΑΣΣ İ"))
    IO.inspect(:string.casefold("Straße Σς İﬃ"))
    "꟎" = :string.lowercase("꟎")
    "꟏" = :string.uppercase("꟏")
    "꟎" = :string.casefold("꟎")
    "ꭰ" = :string.lowercase("Ꭰ")
    "Ꭰ" = :string.casefold("ꭰ")
    ~c"strasse" = :string.casefold(["Stra", ~c"ße"])
    ~c"STRASSE" = :string.uppercase(~c"Straße")
    [105, 775, 963] = :string.lowercase([304, "Σ"])
    "x" = :string.casefold("X")
    [] = :string.uppercase([])
    "" = :string.lowercase("")
    {:badarg, <<255>>} =
      try do
        :string.lowercase(<<65, 255>>)
      catch
        :error, reason -> reason
      end
    IO.inspect(:string.to_integer("-123+more"))
    {:error, :no_integer} = :string.to_integer(" 12")
    {:error, :no_integer} = :string.to_integer("--2")
    {:error, :no_integer} = :string.to_integer("1\u0301")
    {1, "2\u0301"} = :string.to_integer("12\u0301")
    {1, ""} = :string.to_integer("+1")
    {9999999999999999999999, "tail"} = :string.to_integer("9999999999999999999999tail")
    {:error, :badarg} = :string.to_integer(<<49, 255>>)
    {1, <<97, 255>>} = :string.to_integer(<<49, 97, 255>>)
    {23, [8364]} = :string.to_integer(~c"+23€")
    {1, [50, 769]} = :string.to_integer([49, 50, 769])
    {12, ["ab"]} = :string.to_integer(["12", "ab"])
    {1, "ab"} = :string.to_integer([49 | "ab"])
    {12, [43, 51, 50, "x"]} = :string.to_integer(["12+32x"])
    {0, [<<120, 255>>]} = :string.to_integer(["0", "", <<120, 255>>])
    {:error, :badarg} = :string.to_integer(["0", "x", <<255>>])
    {:error, :badarg} = :string.to_integer([49, 49, -1])
    IO.inspect(:string.trim("\u200E\u0085a\u00A0 b\r\n"))
    ~c"ab" = :string.trim(~c" \tab\n")
    "a " = :string.trim(" a ", :leading)
    " x" = :string.trim(" x\u2029", :trailing)
    "a ́" = :string.trim("a ́ ")
    IO.inspect(:string.trim(~c",a, b,, ", :both, ~c" ,"))
    "abc" = :string.trim("áabc", :leading, [[97, 769]])
    " a " = :string.trim(" a ", :both, [])
    ~c"xyabc" = :string.chomp([~c"xy", ~c"abc"])
    ~c"xyabc" = :string.chomp([~c"xy", ~c"abc\n"])
    ["a" | "b"] = :string.chomp(["a", "b"])
    ["a" | "b"] = :string.chomp(["a", "b\n"])
    ~c"abc" = :string.trim([~c"ab", ~c"c "])
    ["a" | "b"] = :string.trim(["a", "b "])
    ["a" | "b"] = :string.trim(["a", "b ", " "])
    "ab" = :string.trim(["ab ", " "])
    [97, 98 | "xyz"] = :string.trim([97, 98 | "xyz "])
    ["x " | " b"] = :string.trim([" x ", " b "])
    ["x" | ""] = :string.trim(["x", " "])
    ["x", " " | "y"] = :string.trim(["x", " ", "y"])
    "a" = :string.chomp(["a\r", "\n"])
    ["a" | "\u0301"] = :string.trim(["a", "\u0301 "])
    "x" = :string.trim(["x", 32])
    ["a" | ""] = :string.trim(["a", ""])
    ~c"ab" = :string.trim([[97, 98]])
    ~c"x" = :string.trim([["x"], [" "]])
    ~c"x " = :string.chomp([["x"], [" "]])
    [120, "yz", 112, "q"] = :string.trim([["xyz"], ["pq"]])
    [120, "y", 122, "a"] = :string.trim([["xy", "z"], "a"])
    ["a", 98, "c"] = :string.chomp(["a", ["bc"]])
    [[97, 769], "b"] = :string.trim([["a\u0301"], "b"])
    [97, 98 | "xy"] = :string.trim([[97, 98] | "xy"])
    [97, 32, "a"] = :string.trim([97, 32, "a "])
    [97 | "a"] = :string.chomp([97, "a", []])
    ["a\r", [10] | "x"] = :string.chomp(["a\r", "\nx"])
    ["a\r", [10] | "x"] = :string.trim(["a\r", "\n", "x "])
    "" = :string.trim([32, [32], " "])
    [] = :string.trim([" "])
    ["x" | <<255>>] = :string.trim(["x", <<255>>])
    ["x" | <<255>>] = :string.chomp(["x", <<255, 10>>])
    IO.inspect(:translation_effects.caught(:exit))
    IO.inspect(:translation_effects.counter(values))
    IO.inspect(:translation_effects.maybe_sum(2, 7))
    IO.inspect(:translation_effects.nested([2, 3]))
    IO.inspect(:uri_string.compose_query([{"a", "1"}, {"b c", "d&e"}, {"f", true}]))
    IO.inspect(:uri_string.dissect_query("a=1&x=%20y&x=2"))
    IO.inspect(:uri_string.normalize("HTTP://H:80/a/%2e%2E/b/./%7e?q=%2f#%41"))
    IO.inspect(:uri_string.resolve("../x?y", "HTTP://Ex.AMPLE.org:/a/../b/./c"))
    "/a%2" = :uri_string.normalize("/a%2")
    "https://m/b" = :uri_string.normalize(%{scheme: "HTTPS", host: "M", path: "/a/../b"})
    {:error, :invalid_uri, "123456"} = :uri_string.parse(~c"//host:123456")
    {:error, :invalid_uri, [233]} = :uri_string.parse("/é")
    {:error, :invalid_uri, [252]} = :uri_string.parse("//ü.example")
    "//%3A%3A1%5Dab" = :uri_string.recompose(:uri_string.parse("//[::1]ab"))
    {:error, :invalid_input, <<255>>} = :uri_string.resolve(%{scheme: "a", path: <<255>>}, "x:")
    "http://h/a/x" = :uri_string.resolve(%{path: "x"}, %{scheme: "http", host: "h", path: "/a/b"})
    :missing_base_path =
      try do
        :uri_string.resolve("x", %{scheme: "http", host: "h"})
      catch
        :error, :function_clause -> :missing_base_path
      end
    "https://hAst/" = :uri_string.normalize("HTTPS://H%41ST:443")
    ~c"http://h/b" = :uri_string.normalize(~c"HTTP://H:80/a/../b")
    {:error, :invalid_percent_encoding, "%zz"} = :uri_string.normalize("a/%zz")
    "http://a/b/c/g" = :uri_string.resolve("g", "http://a/b/c/d;p?q")
    "http://h/a/../b?x#z" = :uri_string.resolve("#z", "http://h/a/../b?x#f")
    "http://h/a?" = :uri_string.resolve("?", "http://h/a?x")
    "http://other/x" = :uri_string.resolve("//other/x", "http://u@h:80/a?x")
    "x:y" = :uri_string.resolve("x:y", "bad url")
    {:error, :invalid_scheme, []} = :uri_string.resolve("a", "relative")
    ~c"http://h/x" = :uri_string.resolve("x", ~c"http://h")
    IO.inspect(:uri_string.parse("https://u:p@[::1]:80/p?a=1#f"), width: :infinity, custom_options: [sort_maps: true])
    %{scheme: "a+b", path: "x:y"} = :uri_string.parse("a+b:x:y")
    %{host: ~c"h", port: :undefined, path: ~c"/a", query: [], fragment: []} =
      :uri_string.parse(~c"//h:/a?#")
    %{host: "::ffff:192.0.2.1", path: ""} = :uri_string.parse("//[::ffff:192.0.2.1]")
    %{path: "%zz"} = :uri_string.parse("%zz")
    {:error, :invalid_uri, ~c":"} = :uri_string.parse("https://ex.org/sp ace")
    {:error, :invalid_uri, ~c"@"} = :uri_string.parse("//u@h/a b")
    {:error, :invalid_uri, "123456"} = :uri_string.parse("//host:123456")
    {:error, :invalid_uri, ~c"/"} = :uri_string.parse("//[::/p")
    IO.inspect(:uri_string.recompose(%{host: "::1", path: "/a b", port: :undefined, query: "x=%20y", scheme: "http"}))
    "https://u:p@example.org:80/a%20b?x=%C3%A9#f" =
      :uri_string.recompose(%{scheme: "https", userinfo: "u:p", host: "example.org", port: 80,
        path: "a b", query: "x=é", fragment: "f"})
    "//h%41st/%7Euser?" = :uri_string.recompose(%{path: "/%7Euser", host: "h%41st", query: ""})
    ~c"ftp://[::ffff:192.0.2.1]/x" =
      :uri_string.recompose(%{path: ~c"x", host: "::ffff:192.0.2.1", scheme: "ftp"})
    "//[fe80::1%25en0]" = :uri_string.recompose(%{path: "", host: "fe80::1%25en0"})
    "//bad%3Ahost" = :uri_string.recompose(%{host: "bad:host", path: ""})
    {:error, :invalid_scheme, "x y"} = :uri_string.recompose(%{scheme: "x y", path: ""})
    {:error, :invalid_input, <<255>>} = :uri_string.recompose(%{path: <<255>>})
    {:error, :invalid_map, %{host: "h"}} = :uri_string.recompose(%{host: "h"})
    "a+%7E*-%2F%2B%26%3D=%F0%9F%98%80" = :uri_string.compose_query([{"a ~*-/+&=", "😀"}])
    ~c"q=%C3%A9&empty" = :uri_string.compose_query([{~c"q", "é"}, {"empty", true}])
    "a=%FF" = :uri_string.compose_query([{"a", <<255>>}])
    {:error, :invalid_input, false} = :uri_string.compose_query([{"bad", false}])
    [{"a", "a=b"}, {"x", true}, {"", true}] = :uri_string.dissect_query("a=a=b&x&")
    [{~c"q", ~c"é +"}] = :uri_string.dissect_query(~c"q=é+%2B")
    [{"a", "A"}] = :uri_string.dissect_query("a=%26%2365%3B")
    {:error, :invalid_percent_encoding, ~c"%zzx"} = :uri_string.dissect_query("a=%zzx")
    {:error, :invalid_input, [255]} = :uri_string.dissect_query("%ff")
    {:error, :invalid_character, [255]} = :uri_string.dissect_query(<<255>>)
    {:error, :invalid_input, <<255>>} = :uri_string.dissect_query(<<"%zz", 255>>)
    IO.inspect(:uri_string.quote("abc:/% ~"))
    IO.inspect(apply(:uri_string, :unquote, ["a%2Fb%2b%20+"]))
    IO.inspect(:uri_string.percent_decode("%41%42"))
    "%F0%9F%98%80" = :uri_string.quote("😀")
    "-_.~abcXYZ012" = :uri_string.quote("-_.~abcXYZ012")
    ~c"%C3%A9%2F" = :uri_string.quote(["é", ?/])
    ~c"é/" = apply(:uri_string, :unquote, [[~c"%c3", "%A9%2f"]])
    "a%2" = :uri_string.percent_decode("a%2")
    "%" = apply(:uri_string, :unquote, ["%"])
    {:error, :invalid_percent_encoding, "%zz"} = apply(:uri_string, :unquote, [~c"a%zz"])
    {:error, :invalid_utf8, <<255>>} = :uri_string.percent_decode(~c"%ff")
    %{path: "/", query: "a+b", scheme: "%41", port: 80} =
      :uri_string.percent_decode(%{path: "%2F", query: "a%2Bb", scheme: "%41", port: 80})
    {:error, :invalid_utf8, <<47, 255>>} = :uri_string.percent_decode(%{path: "/%ff"})
    {:error, {:invalid, {:query, {:invalid_percent_encoding, "%zz"}}}} =
      :uri_string.percent_decode(%{query: ~c"%zz"})
    {:error, :invalid_input, <<255, 47>>} =
      try do
        :uri_string.quote(<<97, 255, 47>>)
      catch
        :throw, term -> term
      end
    {:error, :invalid_percent_encoding, "%x9"} =
      try do
        apply(:uri_string, :unquote, ["%ff%x9"])
      catch
        :throw, term -> term
      end
    {:error, :invalid_utf8, <<90, 255>>} =
      try do
        :uri_string.percent_decode("Z%ff")
      catch
        :throw, term -> term
      end
    :ok
  end
end
