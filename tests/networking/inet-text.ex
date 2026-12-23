# The text of addresses. These calls do no I/O, so both targets have them.
defmodule NativeInetText do
  def main do
    numbers()
    ipv6()
    scopes()
    other_terms()
    improper()
    mixed()
    written()
    zeros()
    outside()
    typed()
  end

  # Neither call reaches the other's code or that of the network.
  def parse_only, do: IO.inspect(:inet.parse_address(~c"127.0.0.1"))
  def format_only, do: IO.inspect(:inet.ntoa({127, 0, 0, 1}))

  defp all(term) do
    IO.inspect(term)

    IO.inspect(
      {attempt(fn -> :inet.parse_address(term) end),
       attempt(fn -> :inet.parse_strict_address(term) end),
       attempt(fn -> :inet.parse_ipv4_address(term) end),
       attempt(fn -> :inet.parse_ipv4strict_address(term) end),
       attempt(fn -> :inet.parse_ipv6_address(term) end),
       attempt(fn -> :inet.parse_ipv6strict_address(term) end)}
    )
  end

  defp attempt(call) do
    call.()
  rescue
    error in FunctionClauseError -> {:raised, Exception.message(error)}
  end

  defp texts(texts), do: for(text <- texts, do: all(String.to_charlist(text)))

  # One to four numbers, each of them decimal, octal or hexadecimal.
  defp numbers do
    IO.puts("IPv4")

    texts(
      ~w(127.0.0.1 0.0.0.0 255.255.255.255 1.2.3.0 127.1 1.2.3 1.2.65535 1.2.65536 1.16777215) ++
        ~w(1.16777216 0 4294967295 4294967296 9999999999 12345678901 256.1 1.2.3.256 256.2.3.4) ++
        ~w(1.2.3.4.5 1.2.3. 0.0.0.0. .1 1..2 . .. 1.2.3.4. 1000.2.3.4 1.2.3.1000)
    )

    IO.puts("octal and hexadecimal")

    texts(
      ~w(0177.0.0.1 00 01.02.03.04 1.2.3.04 08.1 1.09 037777777777 040000000000 077777777777) ++
        ~w(0000000000000000001 00000000000000377 0777777777777 00000000001 04294967295) ++
        ~w(0x7f.0.0.1 0X7F.1 0x7F000001 0xffffffff 0x1ffffffff 0x00000000ffffffff 0x00a.1) ++
        ~w(0x 0x0 0x00.1 0x.1 0xg 0x0x1 1.0x2.03.4 127.0.0.0x1)
    )

    # OTP hands each number to a conversion that takes a sign.
    IO.puts("signs, spaces and other characters")

    texts(
      ~w(+1.2.3.4 +12.2.3.4 1.2.3.+4 +123.2.3.4 -0.0.0.1 -1.0.0.1 +-1.0.0.1 + - +.1 0x+7 0x-0) ++
        ~w(0+7 0-0 1e3 1_0 localhost 1.2.3.a a) ++
        ["", " 127.0.0.1", "127.0.0.1 ", "127.0.0.1\n", "1 .2.3.4", "1.2.3.4\0", "é", "١.2.3.4"]
    )
  end

  defp ipv6 do
    IO.puts("IPv6")

    texts(
      ~w(:: ::1 1:: 0:0:0:0:0:0:0:0 1:2:3:4:5:6:7:8 2001:DB8::A 2001:db8::a ffff::FFFF) ++
        ~w(1:2:3:4:5:6:7:: ::2:3:4:5:6:7:8 1::3:4:5:6:7:8 1:2:3::5:6:7:8 0001::0010 1:0::0:1) ++
        ~w(1:2:3:4:5:6:7::8 ::1:2:3:4:5:6:7:8 1:2:3:4:5:6:7:8:: 1:2:3:4:5:6:7 1:2:3:4:5:6:7:8:9) ++
        ~w(1::2::3 ::: :::1 1::: : :1 1: 1::2: 12345:: 00001:: 1:12345::1 g:: 1:g:: ::g [::1] ::1/64)
    )

    IO.puts("IPv4 within IPv6")

    texts(
      ~w(::ffff:127.0.0.1 ::FFFF:1.2.3.4 ::1.2.3.4 1:2:3:4:5:6:1.2.3.4 1:2:3:4:5::1.2.3.4) ++
        ~w(1::2:3:4:5:1.2.3.4 ::2:3:4:5:6:1.2.3.4 ::1:2:3:4:5:6:1.2.3.4 1::2:3:4:5:6:1.2.3.4) ++
        ~w(1:2:3:4:5:1.2.3.4 1:2:3:4:5:6:7:1.2.3.4 1:2:3:4:5:6::1.2.3.4 1.2.3.4::) ++
        ~w(::127.1 ::01.2.3.4 ::0x1.2.3.4 ::256.2.3.4 ::1.2.3.256 ::1.2.3.4.5 ::1.2.3.4: ::a.2.3.4) ++
        ~w(::1.+2.3.4 ::1.2.3. ::1. ::1.2.3.4%01 ::1.2.3.4:1)
    )
  end

  # OTP keeps the scope of a link-local address in its second group.
  defp scopes do
    IO.puts("scopes")

    texts(
      ~w(fe80::1%lo fe80::1% fe80::1%0 fe80::1%01 fe80::1%1 fe80::1%25 fe80::1%065535) ++
        ~w(fe80::1%065536 fe80::1%000000000007 fe80::1%0x1 fe80::1%01a fe80::1%0-1 fe80::1%eth0%1) ++
        ~w(fe80::%05 fe80::%lo fe80::% FE80::1%09 ff02::1%03 ff02::%03 ff05::1%03 fe81::1%03) ++
        ~w(fe80:1::1%03 fe80:1::1%lo fe80:0:3:4:5:6:7:8%04 fe80:1:3:4:5:6:7:8%04) ++
        ~w(fe80:0:3:4:5:6:7%04 fe80::3:4:5:6:7:8%04 fe80:0::4:5:6:7:8%04 fe80:0:3:4:5:6:7::%04) ++
        ~w(::%01 %01 ::1%01 ::1%lo 0::1%01 1.2.3.4%01 fe80%01 ::fe80%01)
    )
  end

  # Only the calls for both families check that the term is a list.
  defp other_terms do
    IO.puts("other terms")
    all([])
    all("127.0.0.1")
    all("")
    all("::1")
    all(:localhost)
    all(:"127.0.0.1")
    all(nil)
    all(127)
    all(18_446_744_073_709_551_616)
    all(1.5)
    all({127, 0, 0, 1})
    all(%{host: ~c"127.0.0.1"})
    all([~c"127.0.0.1"])
    all(["127.0.0.1"])
    all([?1, ".", ?2])
    all([:a])
    all([?1, :a])
    all([1.0])
    all([?1, 300])
    all([?1, -1])
    all([?1, ?., ?2, ?., ?3, ?., 18_446_744_073_709_551_616])
    all([?:, ?:, 0x130])
    for depth <- 0..2, do: all(nested(depth))
  end

  defp nested(0), do: ~c"127.0.0.1"
  defp nested(depth), do: [nested(depth - 1)]

  # The name of the function that raises depends on how far OTP got.
  defp improper do
    IO.puts("improper lists")
    all([?1 | ?2])
    all([?1 | "2"])
    all([?0 | ?2])
    all([?0, ?0 | ?2])
    all([?0, ?x | ?2])
    all([?0, ?x, ?1 | ?2])
    all([?0, ?. | ?2])
    all([?1, ?. | ?2])
    all([?1, ?., ?2 | :x])
    all([?9, ?9, ?9, ?9, ?9, ?9, ?9, ?9, ?9, ?9, ?., ?1 | :x])
    all([?1, ?2, ?3, ?4 | :x])
    all([?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?0 | 1])
    all([?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?0, ?1 | 1])
    all([?1, ?., ?2, ?., ?3, ?., ?4 | 1])
    all([?1, ?., ?2, ?., ?3, ?., ?4, ?. | 1])
    all([?1, ?., ?2, ?., ?3, ?., ?4, ?., ?5 | 1])
    all([?0, ?., ?0, ?., ?0, ?., ?0, ?. | 1])
    all([?9, ?9, ?9, ?., ?1 | 1])
    all([?- | 1])
    all([?a | 1])
    all([?: | ?1])
    all([?:, ?: | ?1])
    all([?:, ?:, ?1 | ?1])
    all([?1, ?: | ?1])
    all([?1, ?:, ?: | ?1])
    all([?:, ?:, ?1, ?. | ?1])
    all([?:, ?:, ?1, ?., ?1 | ?1])
    all([?:, ?:, ?0, ?. | ?1])
    all([?:, ?:, ?1, ?., ?0, ?. | ?1])
    all([?:, ?:, ?1, ?% | ?1])
    all([?f, ?e, ?8, ?0, ?:, ?:, ?1, ?% | ?1])
    all([?f, ?e, ?8, ?0, ?:, ?:, ?%, ?0, ?z | ?1])
  end

  # Terms whose layout the caller learns only as it runs.
  defp mixed do
    IO.puts("terms of each kind")
    for kind <- [:text, :binary, :atom, :tuple, :improper], do: all(term(kind))
    for kind <- [:ipv4, :ipv6, :short, :wide, :text], do: IO.inspect(:inet.ntoa(address(kind)))
  end

  defp term(:text), do: ~c"127.1"
  defp term(:binary), do: "127.1"
  defp term(:atom), do: :"127.1"
  defp term(:tuple), do: {127, 1}
  defp term(:improper), do: [?1 | :x]

  defp address(:ipv4), do: {127, 0, 0, 1}
  defp address(:ipv6), do: {1, 0, 0, 0, 0, 0, 0, 1}
  defp address(:short), do: {127, 0, 1}
  defp address(:wide), do: {127, 0, 0, 256}
  defp address(:text), do: ~c"127.0.0.1"

  defp written do
    IO.puts("written")

    for ip <- [{127, 0, 0, 1}, {0, 0, 0, 0}, {255, 255, 255, 255}, {1, 20, 0, 100}] do
      round_trip(ip)
    end

    for ip <- [
          {0, 0, 0, 0, 0, 0, 0, 0},
          {0, 0, 0, 0, 0, 0, 0, 1},
          {0, 0, 0, 0, 0, 0, 0, 2},
          {0, 0, 0, 0, 0, 0, 0, 65_535},
          {0, 0, 0, 0, 0, 0, 1, 0},
          {0, 0, 0, 0, 0, 0, 0x7F00, 1},
          {0, 0, 0, 0, 0, 0xFFFF, 0, 0},
          {0, 0, 0, 0, 0, 0xFFFF, 0x7F00, 1},
          {0, 0, 0, 0, 0xFFFF, 0, 0x7F00, 1},
          {0, 0, 0, 0, 0, 0xFFFE, 0x7F00, 1},
          {1, 0, 0, 0, 0, 0xFFFF, 0x7F00, 1},
          {0x64, 0xFF9B, 0, 0, 0, 0, 0x102, 0x304},
          {0x2001, 0xDB8, 0, 0, 0, 0, 0xABCD, 0x0EF0},
          {65_535, 65_535, 65_535, 65_535, 65_535, 65_535, 65_535, 65_535},
          {0xFE80, 0, 0, 0, 0, 0, 0, 1},
          {0xFE80, 7, 0, 0, 0, 0, 0, 1},
          {0xFE80, 7, 0, 0, 0, 0, 0, 0},
          {0xFE80, 7, 3, 0, 0, 6, 7, 8},
          {0xFE80, 7, 3, 4, 5, 6, 7, 8},
          {0xFF02, 65_535, 0, 0, 0, 0, 0, 1},
          {0xFE81, 7, 0, 0, 0, 0, 0, 1},
          {0xFF05, 7, 0, 0, 0, 0, 0, 1}
        ] do
      round_trip(ip)
    end
  end

  # The longest run of zeros becomes "::", and the first one of several.
  defp zeros do
    IO.puts("each set of zeros")

    for a <- [0, 1], b <- [0, 2], c <- [0, 3], d <- [0, 4] do
      for e <- [0, 5], f <- [0, 6], g <- [0, 7], h <- [0, 0xABCD] do
        round_trip({a, b, c, d, e, f, g, h})
      end
    end
  end

  defp round_trip(ip) do
    text = :inet.ntoa(ip)
    IO.inspect({text, read(text) == ip})
  end

  defp read({:error, reason}), do: reason

  defp read(text) do
    {:ok, ip} = :inet.parse_strict_address(text)
    ip
  end

  defp outside do
    IO.puts("no addresses")
    IO.inspect(:inet.ntoa({256, 0, 0, 1}))
    IO.inspect(:inet.ntoa({1, 2, 3, -1}))
    IO.inspect(:inet.ntoa({1, 2, 3, 18_446_744_073_709_551_616}))
    IO.inspect(:inet.ntoa({1.0, 2, 3, 4}))
    IO.inspect(:inet.ntoa({1, 2, 3, :four}))
    IO.inspect(:inet.ntoa({1, 2, 3}))
    IO.inspect(:inet.ntoa({}))
    IO.inspect(:inet.ntoa({65_536, 0, 0, 0, 0, 0, 0, 0}))
    IO.inspect(:inet.ntoa({0, 0, 0, 0, 0, 0, 0, -1}))
    IO.inspect(:inet.ntoa({0, 0, 0, 0, 0, 0, 0, 0.0}))
    IO.inspect(:inet.ntoa({0, 0, 0, 0, 0, 0, 0, nil}))
    IO.inspect(:inet.ntoa({1, 2, 3, 4, 5, 6, 7}))
    IO.inspect(:inet.ntoa(~c"127.0.0.1"))
    IO.inspect(:inet.ntoa("127.0.0.1"))
    IO.inspect(:inet.ntoa([127, 0, 0, 1]))
    IO.inspect(:inet.ntoa(:any))
    IO.inspect(:inet.ntoa(nil))
    IO.inspect(:inet.ntoa(127))
    IO.inspect(:inet.ntoa(%{ip: {127, 0, 0, 1}}))
  end

  # The calls for one family give only addresses of its size. These accept no
  # other.
  defp typed do
    IO.puts("of one family")
    {:ok, four} = :inet.parse_ipv4_address(~c"10.1")
    {:ok, strict_four} = :inet.parse_ipv4strict_address(~c"10.0.0.2")
    {:ok, eight} = :inet.parse_ipv6_address(~c"10.1")
    {:ok, strict_eight} = :inet.parse_ipv6strict_address(~c"::2")
    IO.puts(octets(four))
    IO.puts(octets(strict_four))
    IO.puts(groups(eight))
    IO.puts(groups(strict_eight))
    # As a log line has it.
    IO.puts(written(eight) <> " and " <> written(strict_four))
    IO.puts(to_string(:inet.ntoa(strict_four)))
    IO.puts("v6=#{:inet.ntoa(eight)}")
    IO.puts(direct_ntoa_error({999, 0, 0, 1}))
  end

  defp direct_ntoa_error(ip) do
    try do
      to_string(:inet.ntoa(ip))
    rescue
      error in Protocol.UndefinedError -> Exception.message(error)
    end
  end

  defp written(ip), do: sentence(:inet.ntoa(ip))

  defp sentence(text) when is_list(text), do: "from #{text}"
  defp sentence({:error, reason}), do: inspect(reason)

  @spec octets({integer(), integer(), integer(), integer()}) :: String.t()
  defp octets({a, b, c, d}), do: Enum.join([a, b, c, d], ".")

  @spec groups(
          {integer(), integer(), integer(), integer(), integer(), integer(), integer(), integer()}
        ) ::
          String.t()
  defp groups({a, b, c, d, e, f, g, h}), do: Enum.join([a, b, c, d, e, f, g, h], ":")
end
