#include <stdint.h>

enum Color { RED, GREEN = 4, BLUE };
typedef int8_t Level;
typedef uint8_t Flag;
typedef uint16_t Port;
typedef int64_t Big;

enum Color next(enum Color c) { return c == RED ? GREEN : c == GREEN ? BLUE : RED; }
Level flip(Level l) { return (Level)-l; }
Flag high(void) { return 200; }
Port port(Port p, int32_t pad, Flag f) { return (Port)(p + pad + f); }
Big big(Big b) { return -b; }

/* Calls back into Paco, through its exported name and through a pointer. */
extern enum Color paco_next(enum Color c, int32_t steps);
int through_name(enum Color c) { return paco_next(c, 1); }
int through_pointer(enum Color (*f)(enum Color), enum Color c) { return f(f(c)); }
typedef Level (*LevelFn)(Level);
LevelFn flipper(void) { return flip; }
