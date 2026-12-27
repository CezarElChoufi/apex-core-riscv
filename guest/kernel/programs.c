/* Programs that can be started from the shell. Each runs as its own task. */

#include "board.h"
#include "kernel.h"

static void count(int limit)
{
    for (int i = 1; i <= (limit ? limit : 5); i++) {
        say("count %d\n", i);
        task_sleep(500);
    }
}

/* Plenty of calculation and no system calls until the end. */
static void primes(int limit)
{
    int found = 0;

    if (limit == 0)
        limit = 20000;
    for (int n = 2; n < limit; n++) {
        bool prime = true;
        for (int d = 2; d * d <= n && prime; d++)
            prime = n % d != 0;
        found += prime;
    }
    say("%d primes below %d\n", found, limit);
}

/* Never ends and never gives up the processor by itself. Without preemption,
 * this would freeze the system. */
static void spin(int argument)
{
    (void)argument;
    for (;;)
        __asm__ volatile("nop");
}

/* Two tasks add to the same counter. "counter = counter + 1" is a load, an
 * addition and a store. If the timer interrupts between the load and the
 * store, everything the other task added in the meantime is overwritten. */

#define BATCHES   500
#define PER_BATCH 1000

static volatile int counter;
static struct mutex counter_lock;

static void add(int use_lock)
{
    for (int i = 0; i < BATCHES; i++) {
        if (use_lock)
            mutex_lock(&counter_lock);
        for (int j = 0; j < PER_BATCH; j++)
            counter = counter + 1;
        if (use_lock)
            mutex_unlock(&counter_lock);
    }
}

static void race(int argument)
{
    (void)argument;
    for (int use_lock = 0; use_lock <= 1; use_lock++) {
        counter = 0;
        int first = task_spawn("adder", add, use_lock);
        int second = task_spawn("adder", add, use_lock);
        task_wait(first);
        task_wait(second);
        int lost = 2 * BATCHES * PER_BATCH - counter;
        say("%s lock: counted to %d, %d lost\n", use_lock ? "with a" : "without a", counter, lost);
    }
}

/* Two tasks fill their registers with different values and take turns. If a
 * switch loses or mixes up a register, one of them sees a wrong value. */

#define ROUNDS 1000

void yield_with_registers(uint32_t base, uint32_t seen[32]); /* registers.S */

static volatile int mistakes;

static void check_registers(int base)
{
    uint32_t seen[32];

    for (int round = 0; round < ROUNDS; round++) {
        yield_with_registers((uint32_t)base, seen);
        for (uint32_t n = 1; n < 32; n++)
            if (n != 2 && n != 17 && seen[n] != (uint32_t)base + n) /* sp and a7 */
                mistakes = mistakes + 1;
    }
}

static void registers(int argument)
{
    (void)argument;
    mistakes = 0;
    int first = task_spawn("checker", check_registers, 0x1000);
    int second = task_spawn("checker", check_registers, 0x2000);
    task_wait(first);
    task_wait(second);
    say("%d wrong values after %d task switches\n", mistakes, 2 * ROUNDS);
}

/* Calls itself far more often than the stack allows. Reading a volatile
 * variable after the call keeps the compiler from turning this into a loop. */
static int use_stack(int depth)
{
    volatile int kept = depth;

    if (depth == INT32_MAX)
        return 0;
    task_yield(); /* gives the kernel a chance to look at the stack */
    return use_stack(depth + 1) + kept;
}

static struct mutex crash_lock;

static void crash(int kind)
{
    if (kind == 1)
        __asm__ volatile(".word 0");
    if (kind == 2)
        say("%d\n", use_stack(0));
    if (kind == 3) {
        mutex_lock(&crash_lock);
        say("crashing with a lock in hand\n");
    }
    if (kind == 4)
        mutex_unlock(&crash_lock);
    say("%d\n", *(volatile int *)0x90000000);
}

const struct program programs[] = {
    {"count", "count to N, twice a second", count},
    {"primes", "count the prime numbers below N", primes},
    {"race", "two tasks share a counter, without and with a lock", race},
    {"registers", "check that switching tasks keeps every register", registers},
    {"spin", "loop for ever; stop it with Ctrl-C", spin},
    {"crash", "fail on purpose in one of five ways, 0 to 4", crash},
};

const int program_count = sizeof programs / sizeof *programs;
