/* Digit sums by repeated division, and the division corner cases RISC-V
 * defines. Written with assembly for those, since C leaves them undefined. */

static unsigned digit_sum(unsigned n)
{
    unsigned sum = 0;

    for (; n != 0; n /= 10)
        sum += n % 10;
    return sum;
}

static int divide(int a, int b)
{
    int q;

    __asm__("div %0, %1, %2" : "=r"(q) : "r"(a), "r"(b));
    return q;
}

int main(void)
{
    unsigned total = 0;

    for (unsigned n = 0; n < 10000; n++)
        total += digit_sum(n);
    if (total != 180000) /* 4 digits, average 4.5, 10000 numbers */
        return 1;
    if (divide(5, 0) != -1)
        return 2;
    if (divide(-2147483647 - 1, -1) != -2147483647 - 1)
        return 3;
    return 0;
}
