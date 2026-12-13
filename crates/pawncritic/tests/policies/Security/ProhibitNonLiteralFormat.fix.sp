// policy: Security::ProhibitNonLiteralFormat
// fix: unsafe
// expect: 11 12 13
#pragma semicolon 1
#define PREFIX "[X] "
native void PrintToChat(int client, const char[] format, any ...);
native void PrintToChatAll(const char[] format, any ...);
native int Format(char[] buffer, int maxlength, const char[] format, any ...);
public void OnClientSay(int client, const char[] message) {
	char buffer[128];
	PrintToChat(client, message);
	PrintToChatAll(buffer);
	Format(buffer, sizeof(buffer), message);
	PrintToChat(client, message); // no critic (NonLiteralFormat)
	PrintToChat(client, "%s", message);
	PrintToChat(client, message, client);
	PrintToChat(client, PREFIX ... "hello");
}
