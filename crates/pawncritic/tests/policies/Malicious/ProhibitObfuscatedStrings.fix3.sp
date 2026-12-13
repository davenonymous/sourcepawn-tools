// policy: Malicious::ProhibitObfuscatedStrings
// expect: 7 8 9 10
// A `;` right after a numeric escape belongs to the escape, so an escape
// of `;` after one that stays is kept; the fix keeps the value of the
// literal.
#pragma semicolon 1
char g_hex[] = "\x01\x3b\x72\x63\x6f\x6e";
char g_decimal[] = "\1\59\114\99\111\110";
char g_own[] = "\x01;\x3b\x72\x63\x6f\x6e";
char g_short[] = "\x4g\x72\x63\x6f\x6e";
public void OnPluginStart() {
	g_hex[0] = g_decimal[0] + g_own[0] + g_short[0];
}
