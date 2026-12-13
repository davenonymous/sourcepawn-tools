-- Copyright 2026 davenonymous

-- Where the variables of a file are declared and used: which declaration a
-- name refers to and what type it declares, and where a local declaration
-- may move to, the analysis of Variables::RequireLateDeclarations and
-- Variables::RequireNarrowDeclarations.

local functions = pawn.library("functions")
local tags = pawn.library("tags")

local constant_kinds = pawn.set({
    "int_literal", "float_literal", "char_literal", "string_literal", "packed_string_literal", "bool_literal", "null",
})

local loop_kinds = pawn.set({ "for_statement", "while_statement", "do_while_statement" })

local function is_constant(node)
    if constant_kinds[node:kind()] then
        return true
    end
    if node:kind() == "unary_expression" then
        local argument = node:child_by_field("argument")
        return argument ~= nil and is_constant(argument)
    end
    if node:kind() ~= "array_literal" then
        return false
    end
    for _, item in ipairs(node:named_children()) do
        if item:kind() ~= "comment" and not is_constant(item) then
            return false
        end
    end
    return true
end

-- Moving a declaration with no initializer or a constant one never changes what the code does.
local function has_constant_initializer(declaration)
    local value = declaration:child_by_field("initialValue")
    return value == nil or is_constant(value)
end

local function is_plain_declaration(statement)
    if statement:kind() ~= "variable_declaration_statement" then
        return false
    end
    for _, declaration in ipairs(statement:find("variable_declaration")) do
        if not has_constant_initializer(declaration) then
            return false
        end
    end
    return true
end

local function is_statement(node)
    return node:is_named() and node:kind() ~= "comment" and not pawn.starts_with(node:kind(), "preproc_")
end

local function is_array(declaration)
    for _, child in ipairs(declaration:named_children()) do
        if child:kind() == "fixed_dimension" or child:kind() == "dimension" then
            return true
        end
    end
    return false
end

-- Whether an identifier names a variable, not a member, a scope or a named argument.
local function is_variable_reference(identifier)
    local parent = identifier:parent()
    local field = identifier:field()
    if parent == nil then
        return false
    end
    if (parent:kind() == "field_access" or parent:kind() == "scope_access") and field == "field" then
        return false
    end
    if parent:kind() == "scope_access" and field == "scope" then
        return false
    end
    return not (parent:kind() == "named_arg" and field == "arg_name")
end

-- Every identifier of the file that names a variable, by its name, in document order.
local function references_by_name(file)
    local references = {}
    for _, identifier in ipairs(file:find("identifier")) do
        if is_variable_reference(identifier) then
            local name = identifier:text()
            references[name] = references[name] or {}
            table.insert(references[name], identifier)
        end
    end
    return references
end

-- The statement directly inside `block` that holds `node`.
local function statement_in(block, node)
    local current = node
    for ancestor in node:ancestors() do
        if ancestor == block then
            return current
        end
        current = ancestor
    end
    return nil
end

local function is_shadowed(block, declaration, name)
    for _, other in ipairs(block:find("variable_declaration", "old_variable_declaration")) do
        local other_name = other:child_by_field("name")
        if other ~= declaration and other_name and other_name:text() == name then
            return true
        end
    end
    return false
end

local function mentions(node, name)
    if node:kind() == "identifier" then
        return node:text() == name and is_variable_reference(node)
    end
    for _, identifier in ipairs(node:find("identifier")) do
        if identifier:text() == name and is_variable_reference(identifier) then
            return true
        end
    end
    return false
end

-- How many statements between two statements of a block do something other than declare.
local function count_gap(from, to)
    local gap = 0
    local current = from:next_named_sibling()
    while current and current ~= to do
        if is_statement(current) and not is_plain_declaration(current) then
            gap = gap + 1
        end
        current = current:next_named_sibling()
    end
    return gap
end

-- A braced body of a condition or a loop, where a declaration may move to.
local function is_target_block(node)
    if node:kind() ~= "block" then
        return false
    end
    local parent = node:parent()
    local field = node:field()
    if parent:kind() == "condition_statement" then
        return field == "truePath" or field == "falsePath"
    end
    return loop_kinds[parent:kind()] ~= nil and field == "body"
end

local function is_plain_assignment_target(use, name)
    local assignment = use:parent()
    if assignment:kind() ~= "assignment_expression" or use:field() ~= "left" then
        return false
    end
    local operator = assignment:child_by_field("operator")
    local right = assignment:child_by_field("right")
    return operator ~= nil and operator:text() == "=" and right ~= nil and not mentions(right, name)
end

-- Whether the array is handed to a call as the buffer the call fills: SourcePawn passes a buffer
-- with its size right after it, `sizeof(name)`. A call that also gets the array among its other
-- arguments reads it too, as `Format(name, sizeof(name), "%s", name)` does, and a call without
-- the size, such as `strcmp(previous, name)`, only reads it.
local function is_filled_buffer(use, name)
    local arguments = use:parent()
    if arguments:kind() ~= "call_arguments" then
        return false
    end
    local size = use:next_named_sibling()
    local sized = size and size:kind() == "sizeof_expression" and size:child_by_field("type")
    if not sized or sized:text() ~= name then
        return false
    end
    for _, argument in ipairs(arguments:named_children()) do
        if argument ~= use and argument ~= size and mentions(argument, name) then
            return false
        end
    end
    return true
end

-- Whether every pass through `target` gives the variable a new value before reading it, so no
-- value has to survive from an earlier pass of a loop: the first use is a plain assignment or
-- an array handed to a call as the buffer it fills, in a statement that always runs.
local function is_fresh_each_pass(target, first_use, declaration, name)
    local statement = statement_in(target, first_use)
    if statement:kind() == "condition_statement" then
        local condition = statement:child_by_field("condition")
        if not (condition and condition:contains(first_use)) then
            return false
        end
    elseif statement:kind() ~= "expression_statement" then
        return false
    end
    if is_plain_assignment_target(first_use, name) then
        return true
    end
    return is_array(declaration) and is_filled_buffer(first_use, name)
end

-- The node below `block` that holds every use, and the nodes from `block` down to it.
local function path_to_common_ancestor(block, uses)
    local path = {}
    local current = uses[1]
    while current and current ~= block do
        table.insert(path, 1, current)
        current = current:parent()
    end
    for depth = #path, 1, -1 do
        local holds_all = true
        for _, use in ipairs(uses) do
            if not (path[depth] == use or path[depth]:contains(use)) then
                holds_all = false
                break
            end
        end
        if holds_all then
            return { table.unpack(path, 1, depth) }
        end
    end
    return {}
end

-- The innermost block of a condition or loop that holds every use and may take the declaration.
local function narrowest_block(block, uses, declaration, name)
    local target = nil
    local inside_loop = false
    for _, node in ipairs(path_to_common_ancestor(block, uses)) do
        if is_target_block(node) and (not inside_loop or is_fresh_each_pass(node, uses[1], declaration, name)) then
            target = node
        end
        if loop_kinds[node:kind()] then
            inside_loop = true
        end
    end
    return target
end

-- Where a local variable is declared and used, or nil when its declaration cannot move safely
-- or it is never used (spcomp reports that).
local function analyze(declaration, references)
    local statement = declaration:parent()
    local block = statement and statement:parent()
    if statement:kind() ~= "variable_declaration_statement" or block == nil or block:kind() ~= "block" then
        return nil
    end
    local name_node = declaration:child_by_field("name")
    if name_node == nil or block:has_error() or not has_constant_initializer(declaration) then
        return nil
    end
    local name = name_node:text()
    local _, declaration_end = declaration:byte_range()
    local uses = {}
    for _, identifier in ipairs(references[name] or {}) do
        if identifier:byte_range() >= declaration_end and block:contains(identifier) then
            table.insert(uses, identifier)
        end
    end
    if #uses == 0 or is_shadowed(block, declaration, name) then
        return nil
    end
    local first_statement = statement_in(block, uses[1])
    if first_statement == statement then
        return nil
    end
    local target = narrowest_block(block, uses, declaration, name)
    return {
        name = name,
        first_statement = first_statement,
        gap = count_gap(statement, first_statement),
        target = target,
        target_statement = target and statement_in(target, uses[1]),
    }
end

-- The kinds of nodes that declare one named variable.
local variable_kinds = { "variable_declaration", "old_variable_declaration", "parameter_declaration" }

-- The kinds of nodes a local declaration is visible in to its end.
local local_scope_kinds = { "block", "for_statement" }

-- Every declaration of a variable in the file by its name, in document
-- order: globals, locals and the parameters of functions with a body.
local function variables_by_name(file)
    local variables = {}
    for _, declaration in ipairs(file:find(variable_kinds)) do
        local name = declaration:child_by_field("name")
        if name then
            local list = variables[name:text()] or {}
            list[#list + 1] = declaration
            variables[name:text()] = list
        end
    end
    return variables
end

-- The node a declaration is visible in, and whether it is visible there
-- before it, as a global is; nil for a parameter of a function without a
-- body, such as a forward or a typedef.
local function scope_of(declaration)
    if declaration:kind() == "parameter_declaration" then
        return declaration:ancestor(functions.kinds), true
    end
    local scope = declaration:ancestor(local_scope_kinds)
    if scope then
        return scope, false
    end
    return declaration:ancestor("source_file"), true
end

-- The declaration the identifier `use` refers to, from `variables_by_name`:
-- of those whose scope holds the use, and that come before it unless they
-- are globals or parameters, the one of the innermost scope, the last one
-- there. nil when the file declares no such variable.
local function visible_declaration(use, variables)
    local found, found_scope = nil, nil
    local use_start = use:byte_range()
    for _, declaration in ipairs(variables[use:text()] or {}) do
        local scope, visible_before = scope_of(declaration)
        local is_visible = scope and scope:contains(use) and (visible_before or declaration:byte_range() < use_start)
        if is_visible and (not found_scope or scope:id() >= found_scope:id()) then
            found, found_scope = declaration, scope
        end
    end
    return found
end

-- The number of `dimension` and `fixed_dimension` children of a node.
local function dimension_count(node)
    local count = 0
    for _, child in ipairs(node:named_children()) do
        if child:kind() == "dimension" or child:kind() == "fixed_dimension" then
            count = count + 1
        end
    end
    return count
end

-- The node of the type a declaration names: the `type` of a parameter or
-- an enum struct field, or of the statement that holds a declarator.
local function type_node_of(declaration)
    local owner = declaration:kind() == "variable_declaration" and declaration:parent() or declaration
    for _, child in ipairs(owner:children_by_field("type")) do
        if child:is_named() then
            return child
        end
    end
    return nil
end

-- The type a declaration of a variable, a parameter or an enum struct field
-- declares, and its number of dimensions: `int` for an old declaration
-- without a tag, the type a tag stands for, the type as written otherwise.
-- nil for a tag group or a declaration without a type.
local function declared_type(declaration)
    local dimensions = dimension_count(declaration)
    local type_node = type_node_of(declaration)
    if not type_node then
        return declaration:kind() == "old_variable_declaration" and "int" or nil, dimensions
    end
    if type_node:kind() == "old_type" then
        return tags.type_name(type_node:text()), dimensions
    end
    if type_node:kind() == "array_type" then
        dimensions = dimensions + dimension_count(type_node)
        type_node = type_node:named_children()[1]
    end
    return type_node and type_node:text(), dimensions
end

-- Whether a declaration is `const`: its own storage class or, for a
-- declarator, that of its statement.
local function is_const(declaration)
    local is_declarator = declaration:kind() == "variable_declaration" or declaration:kind() == "old_variable_declaration"
    local owner = is_declarator and declaration:parent() or declaration
    for _, child in ipairs(owner:named_children()) do
        if child:kind() == "variable_storage_class" and child:text():find("const") then
            return true
        end
    end
    return false
end

return {
    references_by_name = references_by_name,
    analyze = analyze,
    variables_by_name = variables_by_name,
    visible_declaration = visible_declaration,
    declared_type = declared_type,
    is_const = is_const,
}
