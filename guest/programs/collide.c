/* Adds two arrays whose elements lie exactly 4096 bytes apart. In a
 * direct-mapped 4 KiB cache, a[i] and b[i] want the same place and keep
 * throwing each other out, although the cache is large enough for both. */

#define COUNT 256 /* 1 KiB each */

static struct {
    int a[COUNT];
    char gap[4096 - COUNT * sizeof(int)];
    int b[COUNT];
} data __attribute__((aligned(4096)));

int main(void)
{
    volatile int *a = data.a, *b = data.b;

    for (int i = 0; i < COUNT; i++) {
        a[i] = i;
        b[i] = 1;
    }
    for (int round = 0; round < 20; round++)
        for (int i = 0; i < COUNT; i++)
            a[i] = a[i] + b[i];
    for (int i = 0; i < COUNT; i++)
        if (a[i] != i + 20)
            return 1;
    return 0;
}
