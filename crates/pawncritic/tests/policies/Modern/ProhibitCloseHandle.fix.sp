// policy: Modern::ProhibitCloseHandle
// expect: 6 7 8 9 10
Handle g_Timers[4];
enum struct Data { Handle timer; }
void f(Handle h, Data data) {
	CloseHandle(h);
	CloseHandle(g_Timers[1]);
	CloseHandle(data.timer);
	CloseHandle(CreateTimer(1.0, Tick));
	if (CloseHandle(h)) {
	}
	CloseHandle(h); // no critic (CloseHandle)
}
