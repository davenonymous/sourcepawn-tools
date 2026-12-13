-- Copyright 2026 davenonymous

local declarations = pawn.library("declarations")
local functions = pawn.library("functions")
local tags = pawn.library("tags")

local old_variable_kinds = pawn.set({
    "old_variable_declaration_statement",
    "old_global_variable_declaration",
    "old_for_loop_variable_declaration_statement",
})

-- The type an old declarator declares, as the name of a new-style type:
-- `int` without a tag, nil for a tag group such as `{Float,_}:`.
local function declared_type(declarator)
    local old_type = declarator:child_by_field("type")
    if not old_type then
        return "int"
    end
    return tags.type_name(old_type:text())
end

-- The keyword `new` or `decl` of an old declaration, or nil when it starts
-- with `static`, `const` or the like instead.
local function keyword_of(statement)
    for _, child in ipairs(statement:children()) do
        if not child:is_named() and (child:kind() == "new" or child:kind() == "decl") then
            return child
        end
    end
    return nil
end

-- Whether the declaration is `const` and declares a variable that is no
-- array: typed, such a variable becomes a constant without storage, which
-- cannot be passed by reference.
local function declares_const_scalar(statement, declarators)
    local is_const = false
    for _, child in ipairs(statement:named_children()) do
        is_const = is_const or (child:kind() == "variable_storage_class" and child:text() == "const")
    end
    if not is_const then
        return false
    end
    for _, declarator in ipairs(declarators) do
        if #declarator:find("dimension", "fixed_dimension") == 0 then
            return true
        end
    end
    return false
end

-- The declarators of an old declaration and the one type they all declare,
-- or nil when their types differ.
local function declarators_of(statement)
    local declarators = {}
    for _, child in ipairs(statement:named_children()) do
        if child:kind() == "old_variable_declaration" then
            declarators[#declarators + 1] = child
        end
    end
    local type_name = declarators[1] and declared_type(declarators[1])
    for _, declarator in ipairs(declarators) do
        if declared_type(declarator) ~= type_name or not declarator:child_by_field("name") then
            return nil
        end
    end
    return declarators, type_name
end

-- The fix that rewrites an old declaration whose declarators all have the
-- same type as a typed one: `new` or `decl` goes, the type comes before the
-- first name and the tags go. nil for a declaration with comments or errors
-- and for a `const` one of a variable that is no array.
local function declaration_fix(statement)
    if statement:has_error() or #statement:find("comment") > 0 then
        return nil
    end
    local declarators, type_name = declarators_of(statement)
    if not type_name or declares_const_scalar(statement, declarators) then
        return nil
    end
    local edits = {}
    local keyword = keyword_of(statement)
    if keyword then
        local keyword_start = keyword:byte_range()
        local following_start = keyword:next_sibling():byte_range()
        edits[#edits + 1] = { { start_byte = keyword_start, end_byte = following_start }, "" }
    end
    for index, declarator in ipairs(declarators) do
        local old_type = declarator:child_by_field("type")
        local text = index == 1 and type_name .. " " or ""
        if old_type then
            edits[#edits + 1] = tags.type_edit(old_type, text)
        elseif text ~= "" then
            local declarator_start = declarator:byte_range()
            edits[#edits + 1] = { { start_byte = declarator_start, end_byte = declarator_start }, text }
        end
    end
    return { edits = edits }
end

local function report_old_variable(node, ctx)
    local keyword = node:text():match("^(%a+)")
    local extra = { fix = declaration_fix(node) }
    if keyword == "decl" then
        ctx:report(node, "`decl` declares a variable without initializing it; declare it with its type, as in `int count;`", extra)
        return
    end
    ctx:report(node, nil, extra)
end

-- Whether every use of the function's name in the file, other than its own,
-- is a call that is a statement of its own, so nothing uses a return value.
-- `references` is the result of `declarations.references_by_name`.
local function is_only_called_as_statement(function_node, name, references)
    for _, identifier in ipairs(references[name] or {}) do
        local parent = identifier:parent()
        local is_own_name = parent == function_node
        local is_statement_call = parent:kind() == "call_expression" and identifier:field() == "function"
            and parent:parent():kind() == "expression_statement"
        if not is_own_name and not is_statement_call then
            return false
        end
    end
    return true
end

-- Whether a `return` in the function's body gives a value.
local function returns_value(function_node)
    for _, statement in ipairs(function_node:find("return_statement")) do
        if statement:child_by_field("expression") then
            return true
        end
    end
    return false
end

-- The fix that declares the function `void`: only for a function with a
-- body that returns no value and is not public, whose name the file uses
-- in calls that are statements of their own and nowhere else. A public
-- function may implement a forward of an include that expects a value.
local function void_fix(function_node, name, references)
    local is_candidate = function_node:kind() == "function_definition" and not function_node:has_error()
        and not functions.is_public(function_node)
    if not is_candidate or returns_value(function_node) then
        return nil
    end
    if not is_only_called_as_statement(function_node, name:text(), references) then
        return nil
    end
    local name_start = name:byte_range()
    return { edits = { { { start_byte = name_start, end_byte = name_start }, "void " } } }
end

local function report_missing_return_type(node, ctx, references)
    local name = node:child_by_field("name")
    local message = ("function `%s` has no return type; declare it, as in `void %s(...)`"):format(name:text(), name:text())
    ctx:report(name, message, { fix = void_fix(node, name, references) })
end

local function_kinds = pawn.set({ "function_definition", "function_declaration" })

local checked_kinds = { "function_definition", "function_declaration" }
for kind in pairs(old_variable_kinds) do
    checked_kinds[#checked_kinds + 1] = kind
end

return {
    name = "Modern::ProhibitOldDeclarations",
    severity = 4,
    themes = { "core", "modern" },
    summary = "old-style declaration; declare the variable with its type, as in `int count = 0;`",
    description = [[
        SourcePawn 1.7 introduced typed declarations: `int count = 0;` instead of `new count = 0;`,
        `char name[64];` instead of `decl String:name[64];`, and functions with a return type,
        `void OnPluginStart()` instead of `OnPluginStart()`. Old declarations hide the type in a tag,
        and `decl` leaves the variable uninitialized. With `#pragma newdecls required` the compiler
        rejects them; see Modern::RequireNewDecls. The fix rewrites a `new` or `decl` declaration whose
        variables all have the same type as a typed one (`new Float:x, Float:y;` becomes
        `float x, y;`; giving up `decl` only adds the zero initialization), and declares a function
        `void` when it is not public, returns no value and the file uses its name only in calls that
        are statements of their own. Variables of different types, a `const` variable that is no
        array (typed, it becomes a constant that cannot be passed by reference) and other functions
        get no fix.
    ]],
    fixes = "safe",
    check = function(file, ctx)
        local references = nil
        for _, node in ipairs(file:find(checked_kinds)) do
            if not function_kinds[node:kind()] then
                report_old_variable(node, ctx)
            elseif not node:child_by_field("returnType") then
                references = references or declarations.references_by_name(file)
                report_missing_return_type(node, ctx, references)
            end
        end
    end,
}
