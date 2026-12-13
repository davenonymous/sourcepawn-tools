// policy: Modern::ProhibitCloseHandle
// expect: 22 23 24 25 26 27 28 29 30 31 32 33 34 35 36 37 41 45
// `delete` only where the declaration in the file gives a type it takes:
// a type from an include, `Handle`, or a methodmap of the file with a
// destructor or that inherits from one of those. No fix for `any`, an old
// variable without a tag, other built-in types, `const`, arrays as a whole,
// types the file defines otherwise, or names the file does not declare.
methodmap Wrapper < Handle { }
methodmap Derived < Wrapper { }
methodmap Plain { }
methodmap Owned { public native ~Owned(); }
enum struct Timers { Handle timer; ArrayList lists[2]; int count; }
enum Kind { Kind_None }
ArrayList g_list;
Handle g_timers[4];
new Handle:g_old;
new g_untagged;
Handle g_shadowed;
const Handle g_constant = null;
public Action Tick(Handle timer, any data, Timers timers, Kind kind, Derived derived, Plain plain, Owned owned) {
	any g_shadowed;
	CloseHandle(data);
	CloseHandle(g_untagged);
	CloseHandle(timer);
	CloseHandle(g_list);
	CloseHandle(g_timers[1]);
	CloseHandle(g_timers);
	CloseHandle(timers.timer);
	CloseHandle(timers.lists[0]);
	CloseHandle(timers.count);
	CloseHandle(g_old);
	CloseHandle(kind);
	CloseHandle(derived);
	CloseHandle(plain);
	CloseHandle(owned);
	CloseHandle(g_shadowed);
	CloseHandle(g_constant);
	return Plugin_Stop;
}
void Unknown() {
	CloseHandle(g_unknown);
}
methodmap Self < Handle {
	public void Close() {
		CloseHandle(this);
	}
}
