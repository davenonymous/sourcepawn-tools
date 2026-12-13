// policy: Malicious::ProhibitObfuscatedStrings
// fix: unsafe
// expect: 10 11 12 13 15 16 17 18
// Arrays become string literals unless they have comments, a size that is
// no number, or too small a size for the text and its terminator. The
// arrays spcomp 1.12 rejects are inside `#if 0`.
#pragma semicolon 1
#define SIZE 12
#if 0
char g_terminated[] = { 115, 118, 95, 99, 104, 101, 97, 116, 115, 32, 49, 0 };
char g_unterminated[] = { 114, 99, 111, 110, 95, 112, 97, 115, 115 };
char g_commented[] = { 114, 99, 111, 110, /* x */ 95, 112, 97, 115, 115, 0 };
char g_small[9] = { 114, 99, 111, 110, 95, 112, 97, 115, 115 };
#endif
char g_sized[48] = { 34, 92, 32, 97, 98, 99, 100, 101, 102, 103, 104 };
char g_macro[SIZE * 4] = { 114, 99, 111, 110, 95, 112, 97, 115, 115, 0 };
char g_escaped[] = "\x72\x63\x6f\x6e_password";
new String:g_old[40] = { 0x72, 0x63, 0x6f, 0x6e, 0x5f, 0x70, 0x61, 0x73 };
public void OnPluginStart() {
	g_sized[0] = g_macro[0] + g_escaped[0] + g_old[0];
}
