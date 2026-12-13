// policy: Modern::ProhibitOldTypeTags
// expect: 11 11 15 15 15 18 18 18 18 18 18 18 21 21 21 24 26 29 32 37 37 38
// Tags in the signatures of functions, forwards and natives become types,
// one at a time, since spcomp accepts signatures that mix both styles.
// Variables, functags, tag groups, mixed dimensions and `String:` as a
// return type get no fix.
#pragma semicolon 1
enum Action { Plugin_Continue = 0 };
enum Handle { INVALID_HANDLE = 0 };
native Handle CreateTimer(float interval, Function func, any data = 0);
forward OnThing(Handle:h, bool:x);

public OnThing(Handle h, bool x) {}

public Action:Timer(Handle:timer, any:data) {
	return Plugin_Continue;
}
stock Float:GetIt(const String:s[], Float:vec[3], &Float:out, String:t[][], _:n, bool:b = false) {
	return 1.0 + s[0] + vec[0] + out + t[0][0] + n + b;
}
native Float:NativeThing(const String:fmt[], any:...);

public OnPluginStart() {
	new Float:speed = 1.0;
	CreateTimer(speed, Timer);
	decl String:name[32];
	name[0] = 0;
}
stock MixedDimensions(String:s[][4]) {
	return s[0][0];
}
stock String:Name() {
}
stock Silenced(Float:value) { // no critic (OldTypeTags)
	return 0;
}
functag public Action:MyTag(Handle:h);
stock Grouped({Float,_}:value) {
	return value;
}
