// policy: Modern::RequireNewDecls
// fix: unsafe
// expect: 1
// An include in a conditional block that ends after the code gets no fix.
#if defined USE_UPDATER
#include <updater>
int g_value;
#endif
