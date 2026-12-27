/* Recursive Fibonacci: deep call chains, so mostly stack traffic. */

static int fibonacci(int n)
{
    return n < 2 ? n : fibonacci(n - 1) + fibonacci(n - 2);
}

int main(void)
{
    volatile int n = 22; /* volatile keeps the compiler from solving it */
    return fibonacci(n) == 17711 ? 0 : 1;
}
