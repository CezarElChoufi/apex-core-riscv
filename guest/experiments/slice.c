/* The programs for the time-slice experiment. They replace programs.c, so the
 * kernel being measured is exactly the one in APEX OS. */

#include "kernel.h"

#define TASKS     2
#define MAX_KIB   16
#define ALL_READS (2 * 1024 * 1024) /* per task, whatever the size of its data */

/* Every task has data of its own. Both start at a multiple of 16 KiB, so in the
 * cache they compete for the same places. */
static uint32_t data[TASKS][MAX_KIB * 1024 / 4] __attribute__((aligned(MAX_KIB * 1024)));

static int kib;

/* Reads its data from beginning to end, again and again. */
static void walk(int task)
{
    int words = kib * 1024 / 4;
    const volatile uint32_t *mine = data[task];

    for (int round = 0; round < ALL_READS / words; round++)
        for (int i = 0; i < words; i++)
            (void)mine[i];
}

/* Runs both tasks to the end, then switches the machine off. The lab measures
 * from the first instruction of this function. */
static void pair(int size)
{
    int tasks[TASKS];

    kib = size;
    for (int i = 0; i < TASKS; i++)
        tasks[i] = task_spawn("walk", walk, i);
    for (int i = 0; i < TASKS; i++)
        task_wait(tasks[i]);
    power_off(0);
}

const struct program programs[] = {
    {"pair", "two tasks, each reading N KiB again and again", pair},
};

const int program_count = sizeof programs / sizeof *programs;
