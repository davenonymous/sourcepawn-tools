-- Copyright 2026 davenonymous

local lines = pawn.library("lines")

-- The unsafe fix that inserts the pragma on a line of its own before the
-- first line of code, below the comments the file starts with; nil when that
-- line starts inside a comment.
local function pragma_fix(file)
    local target, text = lines.insertion(file, lines.code_start(file), "#pragma semicolon 1")
    if not target then
        return nil
    end
    return { edits = { { target, text } } }
end

return {
    name = "Modern::RequireSemicolons",
    severity = 4,
    themes = { "core", "modern" },
    summary = "the file lacks `#pragma semicolon 1`",
    description = [[
        Without `#pragma semicolon 1` the compiler accepts statements without a closing semicolon,
        and a line break may end a statement where the author did not mean it to. Put the pragma at
        the top of every plugin. Include files are only checked with the option `check_includes`.
        The unsafe fix inserts the pragma before the first line of code, below the comments the file
        starts with, unless the file sets `#pragma semicolon` otherwise or that place lies inside a
        block comment; code that leaves out a semicolon stops compiling.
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
            if directive.text:match("^#%s*pragma%s+semicolon%s+1") then
                return
            end
            has_other_setting = has_other_setting or directive.text:match("^#%s*pragma%s+semicolon") ~= nil
        end
        ctx:report({ line = 1 }, nil, {
            hint = "add `#pragma semicolon 1` at the top",
            fix = not has_other_setting and pragma_fix(file) or nil,
        })
    end,
}
