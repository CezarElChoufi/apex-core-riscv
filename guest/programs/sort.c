/* Quicksort over pseudo-random numbers, then a check that nothing was lost. */

#define COUNT 5000

static unsigned values[COUNT];

static void sort(unsigned *a, int low, int high)
{
    while (low < high) {
        unsigned pivot = a[low + (high - low) / 2];
        int i = low, j = high;

        while (i <= j) {
            while (a[i] < pivot)
                i++;
            while (a[j] > pivot)
                j--;
            if (i <= j) {
                unsigned t = a[i];
                a[i++] = a[j];
                a[j--] = t;
            }
        }
        sort(a, low, j);
        low = i;
    }
}

int main(void)
{
    unsigned x = 12345, before = 0, after = 0;

    for (int i = 0; i < COUNT; i++) {
        x = x * 1103515245u + 12345u;
        values[i] = x;
        before += x;
    }
    sort(values, 0, COUNT - 1);
    for (int i = 0; i < COUNT; i++) {
        if (i > 0 && values[i - 1] > values[i])
            return 1; /* out of order */
        after += values[i];
    }
    return before == after ? 0 : 2;
}
