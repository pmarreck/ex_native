-- Writes the parser corpus's Prepend cases: one file for each kind of
-- string-like literal and each character a Prepend character (such as
-- U+0600) can come before. A Prepend character joins the character after
-- it into its grapheme cluster, and Elixir reads a literal's text a cluster
-- at a time (elixir_interpolation:extract/8), so the cluster can take the
-- closing delimiter, a backslash or the `#` of `#{`, changing where the
-- literal ends, what it escapes and its columns. Pinned Elixir parses each
-- file in the parser oracle, which records its tree or its error. It runs
-- only in tests; nothing it produces ships.
--
--   luajit prepend-cases.lua OUT
--
-- Each file is `v = [LITERAL, 1]` and `:after`, so that both the literal and
-- what follows it are compared. Where the cluster takes the closing
-- delimiter, the delimiter is doubled, so the literal ends one character
-- later and the file parses.
local out = assert(arg[1], "usage: prepend-cases.lua OUT")

local function utf8(code)
  if code < 0x800 then
    return string.char(0xC0 + math.floor(code / 0x40), 0x80 + code % 0x40)
  elseif code < 0x10000 then
    return string.char(0xE0 + math.floor(code / 0x1000), 0x80 + math.floor(code / 0x40) % 0x40,
      0x80 + code % 0x40)
  end
  return string.char(0xF0 + math.floor(code / 0x40000), 0x80 + math.floor(code / 0x1000) % 0x40,
    0x80 + math.floor(code / 0x40) % 0x40, 0x80 + code % 0x40)
end

local P = utf8(0x0600) -- ARABIC NUMBER SIGN, Prepend
local P4 = utf8(0x110BD) -- KAITHI NUMBER SIGN, Prepend, four bytes in UTF-8
local ACUTE = utf8(0x0301) -- COMBINING ACUTE ACCENT, Extend
local RLO = utf8(0x202E) -- RIGHT-TO-LEFT OVERRIDE, forbidden in strings
local LS = utf8(0x2028) -- LINE SEPARATOR, forbidden in strings
local LF, CRLF = "\n", "\r\n"

-- The literals: name, opening, closing.
local literals = {
  { "string", '"', '"' },
  { "charlist", "'", "'" },
  { "atom", ':"', '"' },
  { "atom-single", ":'", "'" },
  { "sigil-paren", "~s(", ")" },
  { "sigil-bracket", "~s[", "]" },
  { "sigil-brace", "~s{", "}" },
  { "sigil-angle", "~s<", ">" },
  { "sigil-bar", "~s|", "|" },
  { "sigil-slash", "~s/", "/" },
  { "sigil-quote", '~s"', '"' },
  { "sigil-apostrophe", "~s'", "'" },
  { "rawsigil-paren", "~S(", ")" },
  { "rawsigil-bar", "~S|", "|" },
  { "rawsigil-quote", '~S"', '"' },
}

-- What comes after `x` (after the opening, for "start"), given the closing
-- delimiter c: name, text. A backslash after P joins P's cluster, so
-- Elixir reads what follows it as if no backslash came before, and the
-- backslash then escapes what it read when the text is unescaped.
local followers = {
  { "close", function(c) return P .. c .. c end },
  { "close-4byte", function(c) return P4 .. c .. c end },
  { "close-twice", function(c) return P .. P .. c .. c end },
  { "close-after-mark", function(c) return P .. ACUTE .. c end },
  { "start", function(c) return c .. c end },
  { "backslash-n", function(c) return P .. "\\n" .. c end },
  { "backslash-x", function(c) return P .. "\\x41" .. c end },
  { "backslash-u", function(c) return P .. "\\u0041" .. c end },
  { "backslash-u-brace", function(c) return P .. "\\u{41}" .. c end },
  { "backslash-q", function(c) return P .. "\\q" .. c end },
  { "backslash-mark", function(c) return P .. "\\" .. ACUTE .. c end },
  { "backslash-close", function(c) return P .. "\\" .. c end },
  { "backslash-backslash-close", function(c) return P .. "\\\\" .. c .. "y" .. c end },
  { "backslash-backslash-interpolation", function(c) return P .. "\\\\#{1}" .. c end },
  { "backslash-backslash-n", function(c) return P .. "\\\\n" .. c end },
  { "backslash-backslash-newline", function(c) return P .. "\\\\" .. LF .. "y" .. c end },
  { "backslash-backslash-crlf", function(c) return P .. "\\\\" .. CRLF .. "y" .. c end },
  { "backslash-interpolation", function(c) return P .. "\\#{1}" .. c end },
  { "backslash-newline", function(c) return P .. "\\" .. LF .. "y" .. c end },
  { "backslash-crlf", function(c) return P .. "\\" .. CRLF .. "y" .. c end },
  { "interpolation", function(c) return P .. "#{1}" .. c end },
  { "newline", function(c) return P .. LF .. "y" .. c end },
  { "crlf", function(c) return P .. CRLF .. "y" .. c end },
  { "space", function(c) return P .. " " .. c end },
  { "tab", function(c) return P .. "\t" .. c end },
  { "bidi", function(c) return P .. RLO .. c end },
  { "line-separator", function(c) return P .. LS .. c end },
}

-- Heredocs, whose closing delimiter opens its own line: P on a line of
-- the body, before the same characters.
local heredocs = {
  { "heredoc", '"""', '"""' },
  { "heredoc-single", "'''", "'''" },
  { "sigil-heredoc", '~s"""', '"""' },
  { "rawsigil-heredoc", '~S"""', '"""' },
}
local heredoc_lines = {
  { "end-of-line", "x" .. P },
  { "quote", "x" .. P .. '"' },
  { "quotes", "x" .. P .. '"""' },
  { "apostrophes", "x" .. P .. "'''" },
  { "backslash-n", "x" .. P .. "\\n" },
  { "backslash-backslash", "x" .. P .. "\\\\n" },
  { "backslash-quotes", "x" .. P .. '\\"""' },
  { "backslash-end-of-line", "x" .. P .. "\\" },
  { "interpolation", "x" .. P .. "#{1}" },
  { "backslash-interpolation", "x" .. P .. "\\#{1}" },
  { "line-start", P .. "x" },
}

local function write(name, text)
  local file = assert(io.open(out .. "/" .. name .. ".exs", "wb"))
  assert(file:write(text))
  assert(file:close())
end

for _, literal in ipairs(literals) do
  local name, open, close = literal[1], literal[2], literal[3]
  for _, follower in ipairs(followers) do
    local opened = follower[1] == "start" and open .. P or open .. "x"
    write(name .. "--" .. follower[1], "v = [" .. opened .. follower[2](close) .. ", 1]\n:after\n")
  end
end
for _, heredoc in ipairs(heredocs) do
  for _, line in ipairs(heredoc_lines) do
    write(heredoc[1] .. "--" .. line[1],
      "v = [\n  " .. heredoc[2] .. "\n  " .. line[2] .. "\n  " .. heredoc[3] .. ",\n  1\n]\n:after\n")
  end
end
-- Quotes Elixir reads as a string's in other places: a keyword key, a
-- quoted call and a string inside an interpolation.
write("keyword--close", "v = [" .. '"x' .. P .. '""' .. ": 1]\n:after\n")
write("keyword--space", "v = [" .. '"x' .. P .. ' ": 1]\n:after\n')
write("keyword--backslash-n", "v = [" .. '"x' .. P .. '\\n": 1]\n:after\n')
write("call--close", "v = Kernel." .. '"x' .. P .. '""' .. "()\n:after\n")
write("call--backslash-n", "v = Kernel." .. '"x' .. P .. '\\n"' .. "()\n:after\n")
write("interpolated-string--close", 'v = "a#{"x' .. P .. '""}b"\n:after\n')
write("interpolated-string--backslash-n", 'v = "a#{"x' .. P .. '\\n"}b"\n:after\n')
