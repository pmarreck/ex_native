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

    tree = {3, {8, :root, {1, :first, nil, nil}, {21, :last, nil, nil}}}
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
    :ok
  end
end
