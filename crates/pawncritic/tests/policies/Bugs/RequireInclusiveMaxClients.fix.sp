// policy: Bugs::RequireInclusiveMaxClients
// fix: unsafe
// expect: 8 10 12
#pragma semicolon 1
int MaxClients;
int GetMaxClients() { return MaxClients; }
public void OnPluginStart() {
	for (int i = 1; i < MaxClients; i++) {
	}
	for (int i = 1; MaxClients > i; i++) {
	}
	for (int i = 1; i < GetMaxClients(); i++) {
	}
	for (int i = 1; i < MaxClients; i++) { // no critic (InclusiveMaxClients)
	}
	for (int client = 1; client <= MaxClients; client++) {
	}
}
