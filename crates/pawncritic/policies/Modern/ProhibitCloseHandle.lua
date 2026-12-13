-- Copyright 2026 davenonymous

local declarations = pawn.library("declarations")

-- The kinds of nodes that define a named type in the file.
local type_definition_kinds = {
    "methodmap", "enum_struct", "enum", "typedef", "typeset", "funcenum", "functag", "struct",
}

-- The types no value of which `delete` takes.
local value_types = pawn.set({ "any", "int", "float", "bool", "char", "void" })

-- The kinds of methodmap members that make its type deletable.
local destructor_kinds = pawn.set({ "methodmap_method_destructor", "methodmap_native_destructor" })

-- Every named type the file defines, by its name.
local function type_definitions(file)
    local definitions = {}
    for _, definition in ipairs(file:find(type_definition_kinds)) do
        local name = definition:child_by_field("name")
        if name then
            definitions[name:text()] = definition
        end
    end
    return definitions
end

-- Whether a methodmap has a destructor of its own.
local function has_destructor(methodmap)
    for _, member in ipairs(methodmap:named_children()) do
        if destructor_kinds[member:kind()] then
            return true
        end
    end
    return false
end

-- Whether `delete` takes a value of the type, as spcomp decides it: a
-- methodmap with a destructor. A type the file does not define comes from an
-- include and counts as a methodmap derived from `Handle`; one the file
-- defines must be a methodmap that has a destructor or inherits, through
-- methodmaps of the file, from `Handle` or from a methodmap of an include.
local function is_deletable_type(type_name, definitions)
    local visited = {}
    local current = type_name
    while current and not value_types[current] and not visited[current] do
        local definition = definitions[current]
        if not definition then
            return true
        end
        if definition:kind() ~= "methodmap" then
            return false
        end
        if has_destructor(definition) then
            return true
        end
        visited[current] = true
        local parent = definition:child_by_field("inherits")
        current = parent and parent:text()
    end
    return false
end

-- The enum struct field `name` of the type, or nil.
local function enum_struct_field(type_name, name, definitions)
    local definition = definitions[type_name]
    if not definition or definition:kind() ~= "enum_struct" then
        return nil
    end
    for _, field in ipairs(definition:find("enum_struct_field")) do
        local field_name = field:child_by_field("name")
        if field_name and field_name:text() == name then
            return field
        end
    end
    return nil
end

-- The type of the value an argument names, and its number of dimensions
-- left: a variable the file declares and that is not `const`, `this`, an
-- element of an array, or a field of an enum struct. nil when the file does
-- not tell.
local function argument_type(argument, file_index)
    local kind = argument:kind()
    if kind == "identifier" then
        local declaration = declarations.visible_declaration(argument, file_index.variables)
        if not declaration or declarations.is_const(declaration) then
            return nil
        end
        return declarations.declared_type(declaration)
    end
    if kind == "this" then
        local owner = argument:ancestor("methodmap", "enum_struct")
        local name = owner and owner:child_by_field("name")
        return name and name:text(), 0
    end
    if kind == "array_indexed_access" then
        local type_name, dimensions = argument_type(argument:child_by_field("array"), file_index)
        if not type_name or dimensions == 0 then
            return nil
        end
        return type_name, dimensions - 1
    end
    if kind == "field_access" then
        local type_name, dimensions = argument_type(argument:child_by_field("target"), file_index)
        local name = argument:child_by_field("field")
        if not type_name or dimensions ~= 0 or not name then
            return nil
        end
        local field = enum_struct_field(type_name, name:text(), file_index.definitions)
        if not field then
            return nil
        end
        return declarations.declared_type(field)
    end
    return nil
end

-- The `delete` statement that replaces the call, when the call is a
-- statement of its own and its one argument names a value of a type
-- `delete` takes; otherwise nil.
local function replacement(call, arguments, file_index)
    if call:parent():kind() ~= "expression_statement" or call:has_error() then
        return nil
    end
    local values = {}
    for _, child in ipairs(arguments:named_children()) do
        if child:kind() == "comment" then
            return nil
        end
        values[#values + 1] = child
    end
    if #values ~= 1 then
        return nil
    end
    local type_name, dimensions = argument_type(values[1], file_index)
    if not type_name or dimensions ~= 0 or not is_deletable_type(type_name, file_index.definitions) then
        return nil
    end
    return "delete " .. values[1]:text()
end

local close_handle_calls = [[
    (call_expression
        function: (identifier) @function (#eq? @function "CloseHandle")
        arguments: (call_arguments) @arguments) @call
]]

return {
    name = "Modern::ProhibitCloseHandle",
    severity = 4,
    themes = { "core", "modern" },
    summary = "`CloseHandle()` is superseded by `delete`",
    description = [[
        `delete handle;` closes a handle and sets the variable to `null`, so the variable can never
        point to a closed handle. `CloseHandle(handle)` leaves the stale value behind, and a second
        close or a later use fails at run time. The fix turns a call that is a statement of its
        own into `delete` when its argument is a variable, array element or enum struct field
        whose declaration in the file gives a type `delete` takes: not `any`, `int`, `float`,
        `bool` or `char` (an old declaration without a tag is an `int`), not a `const`, and, when
        the file defines the type, a methodmap with a destructor or one that inherits from
        `Handle` or from a methodmap the file does not define.
    ]],
    fixes = "safe",
    check = function(file, ctx)
        local file_index = nil
        for captures in file:query(close_handle_calls) do
            file_index = file_index
                or { variables = declarations.variables_by_name(file), definitions = type_definitions(file) }
            local argument = captures.arguments:text():sub(2, -2)
            ctx:report(captures.call, nil, {
                hint = ("delete %s;"):format(argument),
                fix = replacement(captures.call, captures.arguments, file_index),
            })
        end
    end,
}
