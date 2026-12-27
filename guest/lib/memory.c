/* The compiler may turn plain C, such as copying a structure, into calls to
 * these functions, so they must exist even without a C library. */

#include <stddef.h>

void *memcpy(void *restrict to, const void *restrict from, size_t size)
{
    char *t = to;
    const char *f = from;

    while (size--)
        *t++ = *f++;
    return to;
}

void *memset(void *to, int value, size_t size)
{
    char *t = to;

    while (size--)
        *t++ = (char)value;
    return to;
}
