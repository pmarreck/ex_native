-- Usage: luajit random-states.lua FIRST_SEED LAST_SEED > random-states.ex
-- Writes random programs that update, share, branch on and read again maps,
-- structs and tuples with binaries in them. `NativeRandomStates.main/0` runs all of
-- them and prints every value that they still have.
--
-- A generated program may change a value in place, or take a field out of it, only
-- if nothing uses that any more (crates/exnative-cli/src/emit/moves). Rust does not
-- notice a mistake with a field. The value is just wrong, so check.sh compares the
-- output with Elixir. A seed always gives the same program.

local first, last = tonumber(arg[1]), tonumber(arg[2])
assert(first and last and first <= last, "expected the first and the last seed")

local random = math.random
local FUNCTIONS = 14
local KINDS = { "map", "struct", "tuple" }
local STARTS = {
  map = '%{buffer: "m", other: "o", count: 0}',
  struct = '%__MODULE__{buffer: "s", other: "o"}',
  tuple = '{"t", 0}',
}

local lines, names = {}, 0

local function put(depth, text, ...)
  lines[#lines + 1] = ("  "):rep(depth) .. (select("#", ...) > 0 and text:format(...) or text)
end

local function pick(list)
  return list[random(#list)]
end

local function name(prefix)
  names = names + 1
  return prefix .. names
end

local function with(list, item)
  local copy = { unpack(list) }
  copy[#copy + 1] = item
  return copy
end

-- Expressions. `scope` has the names of the states and of the binaries.
local function field(scope, state)
  if scope.kind == "tuple" then
    return ("elem(%s, 0)"):format(state)
  end
  return state .. pick({ ".buffer", ".buffer", ".other" })
end

local function binary(scope, depth)
  local choice = random(7)
  if choice <= 3 then
    return field(scope, pick(scope.states))
  elseif choice == 5 then
    return ('"%s"'):format(string.char(96 + random(26)))
  elseif choice >= 6 and depth > 0 then
    return ("(%s <> %s)"):format(binary(scope, depth - 1), binary(scope, depth - 1))
  end
  return pick(scope.binaries)
end

local function longer(scope, state)
  return ("%s <> %s"):format(field(scope, state), binary(scope, 1))
end

local function update(scope, state)
  if scope.kind == "tuple" then
    return pick({
      ("put_elem(%s, 0, %s)"):format(state, longer(scope, state)),
      ("put_elem(%s, 0, %s)"):format(state, binary(scope, 1)),
      ("{%s, elem(%s, 1) + 1}"):format(longer(scope, state), state),
    })
  end
  local choices = {
    ("%%{%s | buffer: %s}"):format(state, longer(scope, state)),
    ("%%{%s | other: %s}"):format(state, longer(scope, state)),
    ("%%{%s | buffer: %s, count: %s.count + 1}"):format(state, longer(scope, state), state),
    ("%%{%s | buffer: %s, other: %s}"):format(state, longer(scope, state), longer(scope, state)),
    ("%%{%s | other: %s.buffer <> %s.other}"):format(state, state, state),
  }
  if scope.kind == "map" then
    choices[#choices + 1] = ("Map.put(%s, :buffer, %s)"):format(state, longer(scope, state))
  end
  return pick(choices)
end

local function replace_buffer(scope, state, value)
  if scope.kind == "tuple" then
    return ("put_elem(%s, 0, %s)"):format(state, value)
  end
  return ("%%{%s | buffer: %s}"):format(state, value)
end

local statements = {}

-- Each statement adds to the scope what it binds.
local function block(scope, nesting, depth)
  local inner = { kind = scope.kind, states = { unpack(scope.states) }, binaries = { unpack(scope.binaries) } }
  for _ = 1, random(2, 5) do
    pick(statements)(inner, nesting, depth)
  end
  return inner
end

statements = {
  function(scope, _, depth)
    local state = pick(scope.states)
    put(depth, "%s = %s", state, update(scope, state))
  end,
  function(scope, _, depth)
    local state = name("s")
    put(depth, "%s = %s", state, update(scope, pick(scope.states)))
    scope.states = with(scope.states, state)
  end,
  function(scope, _, depth)
    local value = name("b")
    put(depth, "%s = %s", value, longer(scope, pick(scope.states)))
    scope.binaries = with(scope.binaries, value)
  end,
  -- The new value has a name before the update.
  function(scope, _, depth)
    local state, value = pick(scope.states), name("b")
    put(depth, "%s = %s", value, longer(scope, state))
    put(depth, "%s = %s", state, replace_buffer(scope, state, value))
    if random(3) == 1 then
      scope.binaries = with(scope.binaries, value)
    end
  end,
  function(scope, _, depth)
    put(depth, "show_%s(%s)", scope.kind, pick(scope.states))
  end,
  -- Only one branch replaces the field that was read before.
  function(scope, _, depth)
    local state, value = pick(scope.states), name("b")
    local read = scope.kind == "tuple" and "elem(%s, 0)" or "%s.buffer"
    local updated, kept = replace_buffer(scope, state, value .. ' <> "j"'), state
    if random(2) == 1 then
      updated, kept = kept, updated
    end
    put(depth, "%s = %s", value, read:format(state))
    put(depth, "%s = if rem(n, 2) == 0, do: %s, else: %s", state, updated, kept)
  end,
  function(scope, nesting, depth)
    if nesting == 0 then
      return
    end
    local state = pick(scope.states)
    put(depth, "%s =", state)
    put(depth + 1, "if rem(n, %d) == 0 do", random(2, 3))
    put(depth + 2, pick(block(scope, nesting - 1, depth + 2).states))
    put(depth + 1, "else")
    put(depth + 2, pick(block(scope, nesting - 1, depth + 2).states))
    put(depth + 1, "end")
  end,
  function(scope, nesting, depth)
    if nesting == 0 then
      return
    end
    local state, matched, number = pick(scope.states), name("t"), name("m")
    put(depth, "%s =", state)
    put(depth + 1, "case {%s, n} do", update(scope, state))
    put(depth + 2, "{%s, %s} when %s > %d ->", matched, number, number, random(0, 3))
    local taken = { kind = scope.kind, states = with(scope.states, matched), binaries = scope.binaries }
    put(depth + 3, pick(block(taken, nesting - 1, depth + 3).states))
    put(depth + 2, "_ ->")
    put(depth + 3, pick(scope.states))
    put(depth + 1, "end")
  end,
  function(scope, _, depth)
    local value = name("b")
    local pattern = scope.kind == "tuple" and "{%s, _} = %s" or "%%{buffer: %s} = %s"
    put(depth, pattern, value, pick(scope.states))
    scope.binaries = with(scope.binaries, value)
  end,
  function(scope, _, depth)
    local state = pick(scope.states)
    local folded = { kind = scope.kind, states = { "acc", pick(scope.states) }, binaries = scope.binaries }
    put(depth, "%s =", state)
    put(depth + 1, "Enum.reduce(1..%d, %s, fn _step, acc ->", random(3), state)
    put(depth + 2, "%s", update(folded, "acc"))
    put(depth + 1, "end)")
  end,
  function(scope, _, depth)
    local state = pick(scope.states)
    put(depth, "%s = step_%s(%s, n)", state, scope.kind, state)
  end,
  -- A failure after the update must leave the old state as it was.
  function(scope, _, depth)
    local state = pick(scope.states)
    put(depth, "%s =", state)
    put(depth + 1, "try do")
    put(depth + 2, "failing_%s(%s, n)", scope.kind, update(scope, state))
    put(depth + 1, "rescue")
    put(depth + 2, "_ in ArgumentError -> %s", pick({ state, update(scope, state) }))
    put(depth + 1, "end")
  end,
}

local function helpers(kind)
  local buffer = kind == "tuple" and "elem(state, 0)" or "state.buffer"
  put(0, "")
  if kind == "tuple" then
    put(1, 'defp show_tuple({buffer, count}), do: IO.puts("#{buffer} #{count}")')
  else
    put(1, 'defp show_' .. kind .. '(state), do: IO.puts("#{state.buffer} #{state.other} #{state.count}")')
  end
  put(0, "")
  put(1, "defp step_%s(state, 0), do: state", kind)
  put(1, "defp step_%s(state, n), do: step_%s(%s, n - 1)", kind, kind,
    kind == "tuple" and '{elem(state, 0) <> "k", n}' or '%{state | buffer: state.buffer <> "k"}')
  put(0, "")
  put(1, "defp failing_%s(state, n) do", kind)
  put(2, "if rem(n, 2) == 1, do: raise(ArgumentError, %s), else: state", buffer)
  put(1, "end")
end

local function program(seed)
  math.randomseed(seed)
  names = 0
  put(0, "defmodule NativeRandomStates.Seed%d do", seed)
  put(1, 'defstruct buffer: "", other: "", count: 0')
  put(0, "")
  put(1, "def main do")
  put(2, "for n <- 0..3 do")
  for index = 1, FUNCTIONS do
    local kind = KINDS[(index - 1) % #KINDS + 1]
    put(3, 'IO.puts("seed %d f%d")', seed, index)
    put(3, "state = " .. STARTS[kind])
    put(3, 'show_%s(f%d(state, n, "z"))', kind, index)
    put(3, "show_%s(state)", kind)
    put(3, 'show_%s(f%d(%s, n, "y"))', kind, index, STARTS[kind])
  end
  put(2, "end")
  put(1, "end")
  for index = 1, FUNCTIONS do
    local kind = KINDS[(index - 1) % #KINDS + 1]
    local scope = { kind = kind, states = { "s0" }, binaries = { "z" } }
    local head = "s0"
    if random(3) == 1 then
      local patterns = { map = "%{buffer: b0} = s0", struct = "%__MODULE__{buffer: b0} = s0", tuple = "{b0, _} = s0" }
      head = patterns[kind]
      scope.binaries = { "b0", "z" }
    end
    put(0, "")
    put(1, "defp f%d(%s, n, z) do", index, head)
    local states = block(scope, 2, 2).states
    for _, state in ipairs(states) do
      if random(3) == 1 then
        put(2, "show_%s(%s)", kind, state)
      end
    end
    put(2, "_ = {n, z}")
    put(2, pick(states))
    put(1, "end")
  end
  for _, kind in ipairs(KINDS) do
    helpers(kind)
  end
  put(0, "end")
  put(0, "")
end

for seed = first, last do
  program(seed)
end
put(0, "defmodule NativeRandomStates do")
put(1, "def main do")
for seed = first, last do
  put(2, "NativeRandomStates.Seed%d.main()", seed)
end
put(2, ":ok")
put(1, "end")
put(0, "end")
io.write(table.concat(lines, "\n"), "\n")
