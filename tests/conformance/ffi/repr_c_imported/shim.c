#include <stdint.h>
struct Event { uint8_t kind; int64_t at; };
int64_t event_at(const struct Event *e) { return e->at * 10 + e->kind; }
uint8_t event_kind(const struct Event *e) { return e->kind; }
