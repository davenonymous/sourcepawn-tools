-- Copyright 2026 davenonymous

local function is_max_clients(node)
    if node:kind() == "identifier" then
        return node:text() == "MaxClients"
    end
    if node:kind() == "call_expression" then
        return node:child_by_field("function"):text() == "GetMaxClients"
    end
    return false
end

local function operator_of(node)
    for _, child in ipairs(node:children()) do
        if child:field() == "operator" then
            return child
        end
    end
end

-- The inclusive form of the comparisons that stop early.
local inclusive = { ["<"] = "<=", [">"] = ">=" }

return {
    name = "Bugs::RequireInclusiveMaxClients",
    severity = 4,
    themes = { "core", "bugs" },
    summary = "the loop stops before the last client; client indices run from 1 to MaxClients",
    description = [[
        Client indices run from 1 to `MaxClients` inclusive. A loop with `i < MaxClients` never
        reaches the last slot, a bug that only shows on a full server. Loop with
        `for (int client = 1; client <= MaxClients; client++)`. The unsafe fix makes the comparison
        inclusive: `i < MaxClients` becomes `i <= MaxClients`, `MaxClients > i` becomes
        `MaxClients >= i`. It is unsafe because a loop that starts at 0 over an array of
        `MaxClients` elements then reads past its end.
    ]],
    fixes = "unsafe",
    on = {
        for_statement = function(node, ctx)
            local condition = node:child_by_field("condition")
            if not condition or condition:kind() ~= "binary_expression" then
                return
            end
            local operator = operator_of(condition)
            local symbol = operator and operator:text()
            local left = condition:child_by_field("left")
            local right = condition:child_by_field("right")
            local stops_early = (symbol == "<" and is_max_clients(right)) or (symbol == ">" and is_max_clients(left))
            if stops_early then
                ctx:report(condition, nil, {
                    hint = "compare with `<= MaxClients`",
                    fix = { edits = { { operator, inclusive[symbol] } } },
                })
            end
        end,
    },
}
