-- Writes the inputs of the parser's character runs, which compare
-- ExNative's parser with pinned Elixir's on short strings of characters,
-- where the enumeration (enumerate.exs) does not look: it joins whole
-- tokens and ends every input with a newline, so it never ends an input
-- right after a character, or holds a character that makes no token.
--
--   luajit characters.lua RUN OUT.bundle [COUNT SEED]
--
-- RUN is chars1, each character alone and after each of a few prefixes,
-- chars2, every pair of characters, chars3, every three characters, or
-- chars-sampled, COUNT strings of four to six characters drawn from SEED
-- (a nonzero integer) with xorshift32, a uniform length and uniform
-- characters, beyond where enumerating every string can go; each input is
-- written twice, ending where its characters end and with a newline after
-- them, so chars-sampled writes 2 * COUNT inputs. The characters
-- are printable ASCII, tab, newline and carriage return. OUT is a bundle
-- as enumerate.exs writes one, which tests/parser/oracle.exs and
-- parser-compare read as a corpus: for each input, a u32 length and the
-- relative path it would have as a file (0/0.exs), then a u32 length and
-- its text, lengths big-endian. The output depends only on the arguments.
local run, out = arg[1], arg[2]
assert(run and out, "usage: luajit characters.lua chars1|chars2|chars3 OUT.bundle | chars-sampled OUT.bundle COUNT SEED")

local characters = { "\t", "\n", "\r" }
for byte = 0x20, 0x7E do
  characters[#characters + 1] = string.char(byte)
end

-- Places where an expression, an argument, a list element, a call name
-- and an operand start.
local prefixes = { "", "x = ", "f(", "[1, ", "a.", "x " }

local texts = {}
local function add(text)
  texts[#texts + 1] = text
  texts[#texts + 1] = text .. "\n"
end
if run == "chars1" then
  for _, prefix in ipairs(prefixes) do
    for _, c in ipairs(characters) do
      add(prefix .. c)
    end
  end
elseif run == "chars2" then
  for _, first in ipairs(characters) do
    for _, second in ipairs(characters) do
      add(first .. second)
    end
  end
elseif run == "chars3" then
  for _, first in ipairs(characters) do
    for _, second in ipairs(characters) do
      for _, third in ipairs(characters) do
        add(first .. second .. third)
      end
    end
  end
elseif run == "chars-sampled" then
  local count, seed = tonumber(arg[3]), tonumber(arg[4])
  assert(count and seed and seed % 1 == 0 and seed ~= 0, "characters.lua: chars-sampled needs COUNT and a nonzero integer SEED")
  -- xorshift32 (Marsaglia), on LuaJIT's 32-bit bit operations, which wrap
  -- the same on every platform; Lua's % keeps a negative state's draw in
  -- 0 .. n - 1.
  local state = bit.tobit(seed)
  local function draw(n)
    state = bit.bxor(state, bit.lshift(state, 13))
    state = bit.bxor(state, bit.rshift(state, 17))
    state = bit.bxor(state, bit.lshift(state, 5))
    return state % n
  end
  for _ = 1, count do
    local parts = {}
    for _ = 1, 4 + draw(3) do
      parts[#parts + 1] = characters[draw(#characters) + 1]
    end
    add(table.concat(parts))
  end
else
  error("characters.lua: unknown run " .. run)
end

local function u32(n)
  return string.char(
    bit.band(bit.rshift(n, 24), 255),
    bit.band(bit.rshift(n, 16), 255),
    bit.band(bit.rshift(n, 8), 255),
    bit.band(n, 255)
  )
end

local file = assert(io.open(out, "wb"))
for index, text in ipairs(texts) do
  local i = index - 1
  local path = string.format("%d/%d.exs", math.floor(i / 4000), i)
  assert(file:write(u32(#path), path, u32(#text), text))
end
assert(file:close())
