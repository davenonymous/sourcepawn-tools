// policy: Malicious::ProhibitObfuscatedStrings
// expect: 7 8 9 10 12
// Escapes of printable characters become the characters, quoted where
// needed; other escapes stay, and so does one whose character would become
// a digit of the escape before it. Arrays only get the unsafe fix.
#pragma semicolon 1
char g_escaped[] = "\x72\x63\x6f\x6e_\x22\x5c\n\x01\x31\x41;\x32";
char g_digits[] = "\x7\x31\x32\x33\x34\x35";
char g_decimal[] = "\114\101\97\107\1\49";
char g_array[36] = { 114, 99, 111, 110, 95, 112, 97, 115, 115 };
char g_hidden[] = "\x72\x63\x6f\x6e_password"; // no critic (ObfuscatedStrings)
char g_blob[] = "cmNvbl9wYXNzd29yZCBzZWNyZXQ7IGNvbm5lY3QgMS4yLjMuNDoyNzAxNTsgcXVpdDsgcmNvbg==";
public void OnPluginStart() {
	g_escaped[0] = g_digits[0] + g_decimal[0] + g_array[0] + g_hidden[0] + g_blob[0];
}
