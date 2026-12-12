-- Checks which executable lines of pinned Elixir's tokenizer the parser
-- corpus leaves unrun against the list that names each with its reason
-- (tests/parser/tokenizer-unrun.txt). It runs only in tests.
--
--   luajit tokenizer-unrun.lua LINES LIST [SOURCE_DIR]
--
-- LINES is what tests/parser/oracle_cover.exs writes: one
-- executable line per row, `MODULE<TAB>LINE<TAB>CALLS`. LIST has rows
-- `MODULE<TAB>LINES<TAB>REASON`, where LINES are numbers and ranges a-b
-- separated by spaces (`#` starts a comment). It fails on an unrun line no
-- row names, on a named number that is not an unrun executable line, and
-- on a range holding an executable line that ran, or none at all. With
-- SOURCE_DIR (Elixir's lib/elixir/src) each failure shows the line's text.
-- Exit status: 0 when the list matches, 1 when it does not, 2 on bad input.
local lines_path, list_path, source_dir = arg[1], arg[2], arg[3]
if not (lines_path and list_path) then
  io.stderr:write("usage: tokenizer-unrun.lua LINES LIST [SOURCE_DIR]\n")
  os.exit(2)
end

local function fail_input(message)
  io.stderr:write("tokenizer-unrun: ", message, "\n")
  os.exit(2)
end

-- calls[module][line] = how many times the line ran.
local calls, executable = {}, 0
for row in assert(io.lines(lines_path)) do
  local module, line, count = row:match("^(%S+)\t(%d+)\t(%d+)$")
  if not module then fail_input(lines_path .. ": malformed row: " .. row) end
  calls[module] = calls[module] or {}
  calls[module][tonumber(line)] = tonumber(count)
  executable = executable + 1
end

local sources = {}
local function text(module, line)
  if not source_dir then return "" end
  if not sources[module] then
    sources[module] = {}
    local file = io.open(source_dir .. "/" .. module .. ".erl")
    if file then
      for source_line in file:lines() do sources[module][#sources[module] + 1] = source_line end
      file:close()
    end
  end
  local found = sources[module][line]
  return found and (": " .. found:gsub("^%s+", "")) or ""
end

local ok = true
local function problem(module, line, message)
  io.stderr:write(module, ":", line, " ", message, text(module, line), "\n")
  ok = false
end

-- named[module][line] = true for every executable line a row names.
local named, listed = {}, 0
local row_number = 0
for row in assert(io.lines(list_path)) do
  row_number = row_number + 1
  local content = row:gsub("#.*$", "")
  if content:match("%S") then
    local module, spec, reason = content:match("^(%S+)\t([%d%- ]+)\t(%S.*)$")
    if not module then fail_input(list_path .. ":" .. row_number .. ": malformed row: " .. row) end
    if not calls[module] then fail_input(list_path .. ":" .. row_number .. ": no module " .. module) end
    named[module] = named[module] or {}
    for item in spec:gmatch("%S+") do
      local first, last = item:match("^(%d+)%-(%d+)$")
      if first then
        first, last = tonumber(first), tonumber(last)
        local any = false
        for line = first, last do
          local count = calls[module][line]
          if count then
            any = true
            if count > 0 then problem(module, line, "runs, but the range " .. item .. " names it") end
            named[module][line] = true
          end
        end
        if not any then problem(module, item, "names no executable line") end
      else
        local line = tonumber(item)
        local count = calls[module][line]
        if count == nil then
          problem(module, line, "is not an executable line")
        elseif count > 0 then
          problem(module, line, "runs, but the list names it")
        end
        named[module][line] = true
      end
    end
  end
end

local unrun = 0
local modules = {}
for module in pairs(calls) do modules[#modules + 1] = module end
table.sort(modules)
for _, module in ipairs(modules) do
  local numbers = {}
  for line in pairs(calls[module]) do numbers[#numbers + 1] = line end
  table.sort(numbers)
  for _, line in ipairs(numbers) do
    if calls[module][line] == 0 then
      unrun = unrun + 1
      if named[module] and named[module][line] then
        listed = listed + 1
      else
        problem(module, line, "runs for no input, and the list does not name it")
      end
    end
  end
end

io.write(string.format("%d of %d executable lines run; %d unrun, %d of them named with a reason\n",
  executable - unrun, executable, unrun, listed))
os.exit(ok and 0 or 1)
