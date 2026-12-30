#include <stdint.h>
#include <stddef.h>

enum Kind { UNSET = -1, FILE_KIND = 7, DIR_KIND };
struct Inner { uint8_t tag; double x; };
struct Rec {
    uint8_t a;
    struct Inner inner;
    uint16_t b;
    enum Kind kind;
    _Bool ok;
    float f;
    int64_t *out;
};

int64_t rec_size(void) { return sizeof(struct Rec); }
int64_t rec_offsets(void) {
    return offsetof(struct Rec, inner) * 1000000 + offsetof(struct Rec, b) * 10000
        + offsetof(struct Rec, kind) * 100 + offsetof(struct Rec, f);
}

/* Reads and overwrites every field. */
double exchange(struct Rec *r) {
    double sum = r->a + r->inner.tag + r->inner.x + r->b + r->kind + r->ok + r->f + *r->out;
    r->a = 10;
    r->inner.tag = 20;
    r->inner.x = 30.5;
    r->b = 40;
    r->kind = DIR_KIND;
    r->ok = 0;
    r->f = 50.25f;
    *r->out = 60;
    return sum;
}

/* Walks an array with C's stride. */
double sum_array(struct Inner *items, int64_t n) {
    double sum = 0;
    for (int64_t i = 0; i < n; i++) {
        sum += items[i].tag * items[i].x;
        items[i].tag = (uint8_t)(items[i].tag + 1);
    }
    return sum;
}

struct Pair { int32_t x, y; };
void fill_pair(struct Pair *p) { p->x = 111; p->y = 222; }
