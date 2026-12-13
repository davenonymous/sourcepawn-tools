// policy: Modern::RequireNewDecls
// fix: unsafe
// expect: 1
// Without includes the pragma goes after the pragmas at the top.
#pragma semicolon 1
int g_value;
