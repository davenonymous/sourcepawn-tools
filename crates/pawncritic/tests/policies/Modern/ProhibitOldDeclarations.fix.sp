// policy: Modern::ProhibitOldDeclarations
// expect: 9 10 11 12 13 14 15 16 18 22 25 27 31 32 33 34 35 36 37 40
// Declarations whose variables all have one type become typed ones;
// mixed types, comments and a `const` variable that is no array get no
// fix. A function becomes `void` when it is not public, returns no value
// and is only called as a statement of its own.
#pragma semicolon 1
enum Handle { INVALID_HANDLE = 0 };
new g_count = 0, g_total;
new Float:g_speed, Float:g_scale = 2.0;
static const String:g_names[][] = { "one", "two" };
new const g_limit = 5;
stock const String:g_prefix[] = "[X] ";
public g_published;
new Handle:g_handle = INVALID_HANDLE, g_mixed;
new _:g_untagged, g_plain;

Reset() {
	g_count = 0;
	return;
}
Count() {
	return g_count;
}
Used() {
}
CalledInExpression() {
}
Silent() { // no critic (OldDeclarations)
}
public OnPluginStart() {
	decl String:buffer[64];
	static String:cache[8];
	new Float:/* speed */ local;
	new String:text[] = "abc";
	new bool:on = true, bool:off;
	for (new i = 0, j = 1; i < j; i++) {
		Reset();
	}
	new value = CalledInExpression();
	Silent();
	Used();
	buffer[0] = cache[0] + text[0] + g_names[0][0] + g_prefix[0];
	g_total = value + g_limit + g_published + g_mixed + g_untagged + g_plain + Count() + _:on + _:off;
	g_speed = local * g_scale;
	g_handle = INVALID_HANDLE;
}
