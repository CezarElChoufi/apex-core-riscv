/* Device addresses and processor access for programs on the APEX board. */

#ifndef BOARD_H
#define BOARD_H

#include <stdint.h>

/* Storing one of these stops the machine. A failure carries an exit code in
 * its upper half. */
#define EXIT_DEVICE  (*(volatile uint32_t *)0x00100000)
#define EXIT_SUCCESS 0x5555u
#define EXIT_FAILURE 0x3333u

#define UART_DATA   (*(volatile uint8_t *)0x10000000)
#define UART_STATUS (*(volatile uint8_t *)0x10000005)
#define UART_INPUT_READY  0x01
#define UART_OUTPUT_READY 0x20

#define MSIP          (*(volatile uint32_t *)0x02000000)
#define MTIMECMP_LOW  (*(volatile uint32_t *)0x02004000)
#define MTIMECMP_HIGH (*(volatile uint32_t *)0x02004004)
#define MTIME_LOW     (*(volatile uint32_t *)0x0200bff8)
#define MTIME_HIGH    (*(volatile uint32_t *)0x0200bffc)

#define TICKS_PER_SECOND 10000000u

#define MSTATUS_MIE  (1u << 3) /* interrupts on */
#define MSTATUS_MPIE (1u << 7) /* interrupts were on before the trap */
#define MSTATUS_MPP  (3u << 11) /* privilege before the trap; 3 is machine mode */
#define MIE_MSIE     (1u << 3) /* software interrupt enabled */
#define MIE_MTIE     (1u << 7) /* timer interrupt enabled */

#define MCAUSE_ECALL    11u
#define MCAUSE_SOFTWARE 0x80000003u
#define MCAUSE_TIMER    0x80000007u

#define csr_read(name) \
    ({ uint32_t v_; __asm__ volatile("csrr %0, " #name : "=r"(v_)); v_; })
#define csr_write(name, value) \
    __asm__ volatile("csrw " #name ", %0" : : "r"((uint32_t)(value)) : "memory")
#define csr_set(name, bits) \
    __asm__ volatile("csrs " #name ", %0" : : "r"((uint32_t)(bits)) : "memory")
#define csr_clear(name, bits) \
    __asm__ volatile("csrc " #name ", %0" : : "r"((uint32_t)(bits)) : "memory")

static inline void wait_for_interrupt(void)
{
    __asm__ volatile("wfi" : : : "memory");
}

/* The clock is 64 bits wide but can only be read 32 bits at a time. If the
 * upper half changes in between, the two halves do not belong together. */
static inline uint64_t clock_now(void)
{
    uint32_t high, low;

    do {
        high = MTIME_HIGH;
        low = MTIME_LOW;
    } while (high != MTIME_HIGH);
    return (uint64_t)high << 32 | low;
}

/* Choose when the next timer interrupt happens. The first store makes sure
 * that no half-written value can lie in the past and fire at once. */
static inline void timer_set(uint64_t when)
{
    MTIMECMP_LOW = 0xffffffffu;
    MTIMECMP_HIGH = (uint32_t)(when >> 32);
    MTIMECMP_LOW = (uint32_t)when;
}

#endif
