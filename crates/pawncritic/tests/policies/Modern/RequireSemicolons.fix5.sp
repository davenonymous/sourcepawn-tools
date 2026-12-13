// policy: Modern::RequireSemicolons
// fix: unsafe
// expect: 1
/* A block comment that starts on an earlier line and runs into the line
   of the first code gets no fix, also behind another comment. */ /* x */ int g_value;
