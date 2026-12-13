-- Copyright 2026 davenonymous

-- The lines of a file that hold code, where the code starts, and how a fix
-- inserts a line of its own.

-- The lines that hold code, as a set of line numbers, and how many there are: every line a
-- token other than a comment touches.
local function code_lines(file)
    local lines = {}
    local count = 0
    for _, token in ipairs(file:tokens()) do
        if token.kind ~= "line_comment" and token.kind ~= "block_comment" then
            for line = token.line, token.end_line do
                if not lines[line] then
                    lines[line] = true
                    count = count + 1
                end
            end
        end
    end
    return lines, count
end

-- The number of the line the code starts on: the line of the first token
-- other than a comment, or one past the last line when there is none.
local function code_start(file)
    for _, token in ipairs(file:tokens()) do
        if token.kind ~= "line_comment" and token.kind ~= "block_comment" then
            return token.line
        end
    end
    return file:line_count() + 1
end

-- Whether the start of line `number` lies inside a token, such as a block
-- comment or a continued directive that runs over it.
local function starts_inside_token(file, number)
    for _, token in ipairs(file:tokens()) do
        if token.line >= number then
            return false
        end
        if token.end_line > number or (token.end_line == number and token.end_column > 1) then
            return true
        end
    end
    return false
end

-- Whether text appended after the last line would become part of the last
-- token: an unterminated block comment, or a directive ending in a backslash.
local function end_continues_token(file)
    local tokens = file:tokens()
    local last = tokens[#tokens]
    if not last then
        return false
    end
    if last.kind == "block_comment" then
        return not last.terminated
    end
    return last.kind == "directive" and pawn.ends_with(last.text, "\\")
end

-- The target and text of a fix edit that puts `text` on a line of its own
-- before line `number`, or after the last line when `number` is past it. nil
-- when the line would end up inside a token.
local function insertion(file, number, text)
    if number <= file:line_count() then
        if starts_inside_token(file, number) then
            return nil
        end
        return { line = number }, text .. "\n"
    end
    if end_continues_token(file) then
        return nil
    end
    local content = file:text()
    local separator = (content == "" or pawn.ends_with(content, "\n")) and "" or "\n"
    return { start_byte = #content, end_byte = #content }, separator .. text .. "\n"
end

return {
    code_lines = code_lines,
    code_start = code_start,
    insertion = insertion,
}
