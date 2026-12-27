/* Sieve of Eratosthenes: byte stores with growing strides. */

#define LIMIT 100000

static unsigned char composite[LIMIT];

int main(void)
{
    int count = 0;

    for (int i = 2; i < LIMIT; i++) {
        if (composite[i])
            continue;
        count++;
        for (int j = 2 * i; j < LIMIT; j += i)
            composite[j] = 1;
    }
    return count == 9592 ? 0 : 1; /* the known number of primes below 100000 */
}
