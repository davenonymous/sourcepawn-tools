-- Copyright 2026 davenonymous

-- The tags of old Pawn, such as `Float:`: their names, the new-style types
-- they stand for, and the fix edit that writes such a type in a tag's place.

-- The new-style types of the tags whose type has another name.
local renamed = {
    Float = "float",
    String = "char",
    _ = "int",
}

-- The name of a tag as written, `Float:` or `Float :`, without its colon.
local function name(tag)
    if pawn.ends_with(tag, ":") then
        return pawn.trim(tag:sub(1, -2))
    end
    return tag
end

-- The new-style type a tag stands for: `float` for `Float:`, `char` for
-- `String:`, `int` for `_:`, and the tag's own name when it is a plain name,
-- such as `bool` or `Handle`. nil for a tag group such as `{Float,_}:`.
local function type_name(tag)
    local tag_name = name(tag)
    local new_type = renamed[tag_name] or tag_name
    if not new_type:find("^[%a_][%w_]*$") then
        return nil
    end
    return new_type
end

-- The fix edit that replaces an `old_type` node and the whitespace after it,
-- up to the next node, with `text`: `Float:x` and `type_edit(node, "float ")`
-- give `float x`.
local function type_edit(old_type, text)
    local type_start = old_type:byte_range()
    local following_start = old_type:next_sibling():byte_range()
    return { { start_byte = type_start, end_byte = following_start }, text }
end

return {
    name = name,
    type_name = type_name,
    type_edit = type_edit,
}
