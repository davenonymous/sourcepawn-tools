-- Copyright 2026 davenonymous

local tags = pawn.library("tags")

-- The type `view_as` takes for a tag, or nil: none for a tag group such as
-- `{Float,_}`, nor for `String`, which no value can be cast to.
local function view_as_type(tag)
    if tag == "String" then
        return nil
    end
    return tags.type_name(tag)
end

return {
    name = "Modern::ProhibitTagCasts",
    severity = 4,
    themes = { "core", "modern" },
    summary = "old-style tag cast; use `view_as<Type>(value)`",
    description = [[
        A tag cast like `_:value` or `Float:value` reinterprets a value without telling the reader
        what happens. `view_as<int>(value)` says the same with the type spelled out and is the form
        the compiler documents. The fix rewrites the cast as `view_as<Type>(value)` when the tag is a
        plain name other than `String` and the cast parses without errors.
    ]],
    fixes = "safe",
    on = {
        old_type_cast = function(node, ctx)
            local tag_node = node:child_by_field("type")
            local value_node = node:child_by_field("value")
            if value_node:kind() == "parenthesized_expression" then
                value_node = value_node:child_by_field("expression") or value_node
            end
            local tag = tags.name(tag_node:text())
            local cast_type = view_as_type(tag)
            local type_name = cast_type or tag
            local view_as = ("view_as<%s>(%s)"):format(type_name, value_node:text())
            local fixable = cast_type ~= nil and not node:has_error()
            ctx:report(node, ("old-style tag cast `%s:`; use `view_as<%s>(...)`"):format(tag, type_name), {
                hint = view_as,
                fix = fixable and view_as or nil,
            })
        end,
    },
}
