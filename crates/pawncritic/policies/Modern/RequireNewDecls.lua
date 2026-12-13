-- Copyright 2026 davenonymous

local lines = pawn.library("lines")

local includes = pawn.set({ "include", "tryinclude" })
local pragmas = pawn.set({ "pragma" })
local opens_conditional = pawn.set({ "if", "ifdef", "ifndef" })

-- The directives before the first token other than a comment or directive,
-- with the keyword of each.
local function head_directives(file)
    local head = {}
    for _, token in ipairs(file:tokens()) do
        if token.kind == "directive" then
            head[#head + 1] = { token = token, keyword = token.text:match("^#%s*(%a+)") }
        elseif token.kind ~= "line_comment" and token.kind ~= "block_comment" then
            break
        end
    end
    return head
end

-- The line after the last directive of the head whose keyword is in
-- `keywords`, or after the `#endif` closing the conditional it is in. nil
-- when there is none, false when its conditional does not close in the head.
local function line_after_last(head, keywords)
    local depth, pending, line = 0, false, nil
    for _, directive in ipairs(head) do
        if opens_conditional[directive.keyword] then
            depth = depth + 1
        elseif directive.keyword == "endif" then
            depth = depth - 1
        end
        pending = pending or keywords[directive.keyword] ~= nil
        if pending and depth == 0 then
            line = directive.token.end_line + 1
            pending = false
        end
    end
    if pending then
        return false
    end
    return line
end

-- The unsafe fix that inserts the pragma on a line of its own after the
-- includes at the top of the file, after its pragmas when it has no
-- includes, else before its first line of code; nil when no place fits or
-- the place starts inside a comment.
local function pragma_fix(file)
    local head = head_directives(file)
    local line = line_after_last(head, includes)
    if line == nil then
        line = line_after_last(head, pragmas)
    end
    if line == nil then
        line = lines.code_start(file)
    end
    if not line then
        return nil
    end
    local target, text = lines.insertion(file, line, "#pragma newdecls required")
    if not target then
        return nil
    end
    return { edits = { { target, text } } }
end

return {
    name = "Modern::RequireNewDecls",
    severity = 4,
    themes = { "core", "modern" },
    summary = "the file lacks `#pragma newdecls required`",
    description = [[
        `#pragma newdecls required` makes the compiler reject old-style declarations, so a plugin
        stays in modern SourcePawn once it is converted. Put it at the top of every plugin, after the
        includes. Include files are only checked with the option `check_includes`, since a pragma in
        an include also applies to the files that include it. The unsafe fix inserts the pragma
        after the includes at the top of the file (after a conditional block holding one), or after
        the pragmas there when it has no includes, else before the first line of code. There is no
        fix when the file sets `#pragma newdecls` otherwise or that place lies inside a block
        comment. Old-style declarations stop compiling.
    ]],
    fixes = "unsafe",
    options = {
        check_includes = { default = false, description = "Also require the pragma in .inc files." },
    },
    check = function(file, ctx)
        if file.kind == "inc" and not ctx.options.check_includes then
            return
        end
        local has_other_setting = false
        for _, directive in ipairs(file:directives()) do
            if directive.text:match("^#%s*pragma%s+newdecls%s+required") then
                return
            end
            has_other_setting = has_other_setting or directive.text:match("^#%s*pragma%s+newdecls") ~= nil
        end
        ctx:report({ line = 1 }, nil, {
            hint = "add `#pragma newdecls required` after the includes",
            fix = not has_other_setting and pragma_fix(file) or nil,
        })
    end,
}
