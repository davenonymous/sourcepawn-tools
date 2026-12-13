// policy: Modern::RequireSemicolons
// fix: unsafe
// expect: 1
// The pragma goes below the comments the file starts with.
/*
 * A header.
 */

#include <sourcemod>
#pragma newdecls required

public void OnPluginStart() {
	PrintToServer("hi");
}
