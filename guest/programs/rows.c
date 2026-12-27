/* Adds up a matrix four times, walking along its rows. Neighbours in a row
 * are neighbours in memory, so one cache line serves several additions.
 * columns.c does the same work in the other order. */

#define N 64 /* 64 x 64 numbers of 4 bytes are 16 KiB */

static int table[N][N];

/* A function of its own, so that the lab can measure this part alone. */
__attribute__((noinline)) static int add_up(void)
{
    int sum = 0;

    for (int round = 0; round < 4; round++)
        for (int i = 0; i < N; i++)
            for (int j = 0; j < N; j++)
#ifdef BY_COLUMNS
                sum += *(volatile int *)&table[j][i];
#else
                sum += *(volatile int *)&table[i][j];
#endif
    return sum;
}

int main(void)
{
    for (int i = 0; i < N; i++)
        for (int j = 0; j < N; j++)
            table[i][j] = i - j + 1;
    return add_up() == 4 * N * N ? 0 : 1;
}
