/* Sleeps between timer interrupts and counts them.
 *
 * The main loop does nothing but sleep. All the work happens because a device
 * interrupted it, which is how an operating system stays in control. */

#include "board.h"
#include "console.h"

#define INTERVAL (TICKS_PER_SECOND / 100) /* 10 ms */
#define COUNT 5

static volatile unsigned ticks;
static uint64_t next;

/* The compiler saves every register this function uses and returns with MRET. */
__attribute__((interrupt("machine"), aligned(4))) static void on_interrupt(void)
{
    if (csr_read(mcause) != MCAUSE_TIMER)
        return;
    ticks++;
    next += INTERVAL; /* relative to the last one, so delays do not add up */
    timer_set(next);
}

int main(void)
{
    uint64_t start = clock_now();
    unsigned seen = 0;

    csr_write(mtvec, on_interrupt);
    next = start + INTERVAL;
    timer_set(next);
    csr_set(mie, MIE_MTIE);
    csr_set(mstatus, MSTATUS_MIE);

    while (seen < COUNT) {
        wait_for_interrupt();
        while (seen < ticks)
            print("tick %u\n", ++seen);
    }
    csr_clear(mstatus, MSTATUS_MIE);
    return clock_now() - start >= COUNT * INTERVAL ? 0 : 1;
}
