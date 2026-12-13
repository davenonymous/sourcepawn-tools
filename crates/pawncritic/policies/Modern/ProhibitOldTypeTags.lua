-- Copyright 2026 davenonymous

local tags = pawn.library("tags")

-- The kinds of functions whose signatures may mix old and new styles, so
-- that one tag at a time can become a type.
local function_kinds = pawn.set({ "function_definition", "function_declaration" })

-- The function whose return type or parameter `old_type` is, or nil for any
-- other place, such as a variable, a functag or a typedef.
local function owning_function(old_type)
    local parent = old_type:parent()
    if function_kinds[parent:kind()] then
        return parent
    end
    if parent:kind() ~= "parameter_declaration" and parent:kind() ~= "rest_parameter" then
        return nil
    end
    local list = parent:parent()
    local owner = list and list:parent()
    if owner and function_kinds[owner:kind()] then
        return owner
    end
    return nil
end

-- The dimensions of a parameter, and how many of them have no size.
local function dimensions_of(parameter)
    local dimensions, unsized = {}, 0
    for _, child in ipairs(parameter:named_children()) do
        if child:kind() == "dimension" or child:kind() == "fixed_dimension" then
            dimensions[#dimensions + 1] = child
        end
        if child:kind() == "dimension" then
            unsized = unsized + 1
        end
    end
    return dimensions, unsized
end

-- The `&` of a reference parameter, or nil.
local function ampersand_of(parameter)
    for _, child in ipairs(parameter:children()) do
        if child:kind() == "&" then
            return child
        end
    end
    return nil
end

-- The fix for the tag of a parameter: `Float:x` becomes `float x`,
-- `&Float:x` becomes `float &x`, and `String:s[]` becomes `char[] s`, since
-- brackets without a size after the name of a new-style parameter do not
-- compile. nil for a mix of sized and unsized dimensions or a comment in
-- the way.
local function parameter_fix(old_type, type_name)
    local parameter = old_type:parent()
    local ampersand = ampersand_of(parameter)
    if ampersand then
        local ampersand_start = ampersand:byte_range()
        local following_start = old_type:next_sibling():byte_range()
        return { edits = { { { start_byte = ampersand_start, end_byte = following_start }, type_name .. " &" } } }
    end
    local dimensions, unsized = dimensions_of(parameter)
    if unsized == 0 then
        return { edits = { tags.type_edit(old_type, type_name .. " ") } }
    end
    local name = parameter:child_by_field("name")
    if unsized < #dimensions or not name or #parameter:find("comment") > 0 then
        return nil
    end
    local type_start = old_type:byte_range()
    local _, dimensions_end = dimensions[#dimensions]:byte_range()
    local text = ("%s%s %s"):format(type_name, ("[]"):rep(#dimensions), name:text())
    return { edits = { { { start_byte = type_start, end_byte = dimensions_end }, text } } }
end

-- The fix for a tag of a function's signature, or nil: none for a tag
-- group, for `String:` as a return type, nor outside the signature of a
-- function (a variable's tag goes with Modern::ProhibitOldDeclarations).
local function fix_for(old_type, tag, type_name)
    local owner = owning_function(old_type)
    if not owner or owner:has_error() or not type_name then
        return nil
    end
    if old_type:field() == "returnType" and old_type:parent() == owner then
        if tag == "String" then
            return nil
        end
        return { edits = { tags.type_edit(old_type, type_name .. " ") } }
    end
    return parameter_fix(old_type, type_name)
end

return {
    name = "Modern::ProhibitOldTypeTags",
    severity = 4,
    themes = { "core", "modern" },
    summary = "old-style type tag; use the type instead",
    description = [[
        Tags such as `Float:`, `String:` and `Handle:` are the type system of old Pawn. Since
        SourcePawn 1.7 a declaration names its type in front: `float speed`, `char name[64]`,
        `Handle timer`, `Action OnTimer(Handle timer)`. Casts with tags are reported by
        Modern::ProhibitTagCasts instead. The fix rewrites a tag in the signature of a function, a
        forward or a native as the type: `Action:OnTimer(Handle:timer)` becomes
        `Action OnTimer(Handle timer)`, `&Float:out` becomes `float &out` and `const String:name[]`
        becomes `const char[] name`. There is no fix for the tag of a variable (fixed with its whole
        declaration by Modern::ProhibitOldDeclarations), in a functag, funcenum or other place, for
        a tag group, for a parameter with both sized and unsized dimensions, or for `String:` as a
        return type.
    ]],
    fixes = "safe",
    on = {
        old_type = function(node, ctx)
            if node:parent():kind() == "old_type_cast" then
                return
            end
            local tag = tags.name(node:text())
            local type_name = tags.type_name(tag)
            ctx:report(node, ("old-style tag `%s:`; use the type `%s`"):format(tag, type_name or tag), {
                fix = fix_for(node, tag, type_name),
            })
        end,
    },
}
