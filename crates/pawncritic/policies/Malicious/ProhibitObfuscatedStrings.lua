-- Copyright 2026 davenonymous

local calls = pawn.library("calls")
local tags = pawn.library("tags")

-- Whether a value is the code of a printable ASCII character.
local function is_printable(code)
    return type(code) == "number" and code >= 32 and code <= 126
end

-- The new-style type a declared variable has, or nil.
local function declared_type(declaration)
    if declaration:kind() == "old_variable_declaration" then
        local old_type = declaration:child_by_field("type")
        return old_type and tags.type_name(old_type:text())
    end
    local statement = declaration:parent()
    local type_node = statement and statement:child_by_field("type")
    return type_node and type_node:text()
end

-- The integer values of the items of an array literal, false for an item
-- other than an integer literal.
local function item_codes(array)
    local codes = {}
    for _, item in ipairs(array:named_children()) do
        if item:kind() ~= "comment" then
            codes[#codes + 1] = item:kind() == "int_literal" and tonumber(item:text())
        end
    end
    return codes
end

-- The text an array literal spells, or nil: it must initialize a char array
-- and hold at least `min_length` items, all integers of printable characters,
-- optionally followed by one 0, the terminator of a string.
local function numeric_text(array, min_length)
    local declaration = array:parent()
    if array:field() ~= "initialValue" or not declaration then
        return nil
    end
    local type_name = declared_type(declaration)
    if type_name ~= "char" then
        return nil
    end
    local codes = item_codes(array)
    if codes[#codes] == 0 then
        codes[#codes] = nil
    end
    local characters = {}
    for _, code in ipairs(codes) do
        if not is_printable(code) then
            return nil
        end
        characters[#characters + 1] = string.char(code)
    end
    return #characters >= min_length and table.concat(characters) or nil
end

-- Whether the file changes the escape character with `#pragma ctrlchar`, so
-- that a backslash may not start an escape.
local function changes_escape_character(file)
    for _, directive in ipairs(file:directives()) do
        if directive.text:find("^#%s*pragma%s+ctrlchar") then
            return true
        end
    end
    return false
end

-- The size of a fixed dimension as a number, or nil when it is no integer
-- literal.
local function literal_size(dimension)
    local size = dimension:named_children()[1]
    if not size or size:kind() ~= "int_literal" then
        return nil
    end
    return tonumber(size:text())
end

-- The number of elements the single dimension of a declaration gives, as
-- written: false for `[]`, nil for several dimensions or a size other than
-- an integer literal.
local function declared_size(declaration)
    local dimensions = {}
    for _, child in ipairs(declaration:named_children()) do
        if child:kind() == "dimension" or child:kind() == "fixed_dimension" then
            dimensions[#dimensions + 1] = child
        end
    end
    if #dimensions ~= 1 then
        return nil
    end
    if dimensions[1]:kind() == "dimension" then
        return false
    end
    return literal_size(dimensions[1])
end

-- The unsafe fix that replaces an array literal spelling `text` with a
-- string literal, or nil when the array has comments or a size that is no
-- integer literal or has no room for the text and its terminator. Unsafe
-- because spcomp 1.12 stores each item of a char array literal in a cell of
-- its own, so there the array never held the text.
local function array_fix(array, text)
    if #array:find("comment") > 0 or array:has_error() then
        return nil
    end
    local size = declared_size(array:parent())
    if size == nil or (size and size < #text + 1) then
        return nil
    end
    return { edits = { { array, '"' .. calls.encode_literal(text) .. '"' } }, unsafe = true }
end

-- Whether a piece of a literal's body is a numeric escape (\xNN, \NNN) of a
-- printable character.
local function is_printable_escape(piece)
    return piece.numeric and is_printable(piece.value:byte())
end

-- The number of numeric escapes of printable characters in a literal.
local function printable_escapes(pieces)
    local count = 0
    for _, piece in ipairs(pieces) do
        if is_printable_escape(piece) then
            count = count + 1
        end
    end
    return count
end

-- The string literal with every numeric escape of a printable character
-- written as the character itself; other escapes stay as written. An escape
-- stays too where its character would be read as part of the piece before
-- it, such as a digit or `;` after `\1`. nil when no escape changes or the
-- replacement would not have the original's value.
local function literal_replacement(literal, pieces)
    if literal:has_error() then
        return nil
    end
    local written, previous = {}, nil
    for _, piece in ipairs(pieces) do
        local text = piece.text
        if is_printable_escape(piece) then
            local character = calls.encode_literal(piece.value)
            local joined = previous and previous.text .. character or character
            local expected = previous and previous.value .. piece.value or piece.value
            if calls.decode_literal(joined) == expected then
                text = character
            end
        end
        written[#written + 1] = text
        previous = { text = text, value = piece.value }
    end
    local body = table.concat(written)
    local original = literal:text():sub(2, -2)
    if body == original or calls.decode_literal(body) ~= calls.decode_literal(original) then
        return nil
    end
    return '"' .. body .. '"'
end

-- Whether a value is a long run of base64 or hex digits.
local function is_blob(value, min_length)
    return #value >= min_length and (value:find("^[%w+/]+=*$") ~= nil)
end

-- Reports an array literal that spells text; `fixable` tells whether the
-- file lets a fix write a string literal.
local function check_array(node, ctx, fixable)
    local text = numeric_text(node, ctx.options.min_length)
    if not text then
        return
    end
    ctx:report(node, "the text is written as character codes", {
        hint = ("write it as a string: \"%s\""):format(text),
        fix = fixable and array_fix(node, text) or nil,
    })
end

-- Reports a string literal of escaped printable characters or a blob;
-- `fixable` tells whether the file lets a fix rewrite escapes.
local function check_string(node, ctx, fixable)
    local pieces = calls.literal_pieces(node:text():sub(2, -2))
    if printable_escapes(pieces) >= ctx.options.min_escapes then
        ctx:report(node, "printable characters are written as escapes", {
            hint = ("write them plainly: \"%s\""):format(calls.string_value(node)),
            fix = fixable and literal_replacement(node, pieces) or nil,
        })
        return
    end
    local value = calls.string_value(node)
    if value and is_blob(value, ctx.options.min_blob_length) then
        ctx:report(node, "a long base64 or hex string hides what it holds")
    end
end

return {
    name = "Malicious::ProhibitObfuscatedStrings",
    severity = 5,
    themes = { "core", "malicious", "security" },
    summary = "text is hidden from the reader",
    description = [[
        Plain text written so that a reader cannot see it is how malicious plugins hide commands,
        ConVar names and addresses from a review. Reported are a char array initialized with at
        least `min_length` integers that are all printable characters, optionally followed by the
        terminator `0` (`char cmd[] = { 114, 99, ... }`), a string literal with at least `min_escapes` escapes (`\x72`, `\114`) of printable
        characters, and a string literal of at least `min_blob_length` characters that are all
        base64 or hex digits. The fix writes a string literal's escapes of printable characters as the
        characters, keeping an escape whose character would become part of the escape before it
        and the value of the literal; the unsafe fix replaces the items of a char array with a string literal when the
        array is `[]` or its size is a number with room for the text and its terminator (unsafe since
        spcomp 1.12 stores each item in a cell of its own). Neither is offered in a file with
        `#pragma ctrlchar`, and a blob gets no fix.
    ]],
    fixes = "both",
    options = {
        min_length = { default = 8, description = "Printable integers that make a char array text." },
        min_escapes = { default = 4, description = "Escapes of printable characters that make a string hidden." },
        min_blob_length = { default = 64, description = "Length of a base64 or hex string that counts as a blob." },
    },
    check = function(file, ctx)
        local fixable = not changes_escape_character(file)
        for _, node in ipairs(file:find("array_literal", "string_literal")) do
            if node:kind() == "array_literal" then
                check_array(node, ctx, fixable)
            else
                check_string(node, ctx, fixable)
            end
        end
    end,
}
