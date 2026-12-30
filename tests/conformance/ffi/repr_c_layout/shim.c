#include <stdint.h>
struct P { uint8_t a; uint64_t b; uint8_t c; };
enum Color { RED, GREEN = 4, BLUE };
uint64_t read_b(const struct P *p) { return p->b; }
uint8_t read_c(const struct P *p) { return p->c; }
int next(enum Color c) { return c == GREEN ? BLUE : RED; }
