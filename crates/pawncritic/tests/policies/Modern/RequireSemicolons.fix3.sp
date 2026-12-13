// policy: Modern::RequireSemicolons
// fix: unsafe
// expect: 1
/* A block comment that ends on the line
   of the first code gets no fix. */ int g_value;
