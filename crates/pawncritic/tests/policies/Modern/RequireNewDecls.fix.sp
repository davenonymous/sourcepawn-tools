// policy: Modern::RequireNewDecls
// fix: unsafe
// expect: 1
// The pragma goes after the includes at the top, here after the
// conditional block that holds the last one.
#pragma semicolon 1

#include <sourcemod>
#undef REQUIRE_PLUGIN
#if defined USE_UPDATER
#include <updater> // optional
#endif
#define REQUIRE_PLUGIN

int g_value;
#include <late>
