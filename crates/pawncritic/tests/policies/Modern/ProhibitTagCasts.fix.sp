// policy: Modern::ProhibitTagCasts
// expect: 4 6 7 8 9 10 10 11
enum Handle { INVALID_HANDLE = 0 };
int g_sizes[_:3];
int f(int arr[2], float b) {
	int a = _:2.0 + arr[1];
	float c = Float:(a + 1) * 2.0;
	bool d = bool:a;
	Handle h = Handle:0;
	int e = -_:b + _:arr[1];
	int s = String:b;
	int u = _:b; // no critic (TagCasts)
	return a + view_as<int>(c) + view_as<int>(d) + view_as<int>(h) + e + s + u;
}
