/* The kernel: tasks, scheduling, system calls and faults.
 *
 * All of this runs inside a trap, with interrupts switched off. Nothing can
 * interrupt it halfway, so the kernel's own data needs no locks. The price is
 * that everything here must be short.
 *
 * Tasks always run with interrupts on. There is only machine mode, so a task
 * could overwrite the kernel if it tried; see docs/os-design.md. */

#include "kernel.h"
#include "board.h"
#include "console.h"

#include <stdarg.h>
#include <stddef.h>

#define DEFAULT_SLICE (TICKS_PER_SECOND / 100) /* 10 ms */
#define TICKS_PER_MS  (TICKS_PER_SECOND / 1000)
#define TICKS_PER_US  (TICKS_PER_SECOND / 1000000)

#define STACK_WORDS  (STACK_SIZE / 4)
#define GUARD_WORDS  4
#define STACK_FILL   0xa5a5a5a5u
#define INPUT_BUFFER 128

/* Register numbers in a frame. */
enum { PC = 0, RA = 1, SP = 2, A0 = 10, A1 = 11, A2 = 12, A7 = 17 };

struct task {
    uint32_t frame[32]; /* must come first: entry.S works with this address */
    int id;
    int parent;
    const char *name;
    enum task_state state;
    uint32_t waiting_for; /* a task id or the address of a lock */
    uint64_t wake_at;
    struct mutex *held;
    uint64_t run_time;
    uint32_t switches;
};

/* APEX Studio shows who has the processor by watching the variable `current`.
 * These positions are part of that interface; see docs/os-design.md. */
_Static_assert(offsetof(struct task, id) == 128, "debug interface");
_Static_assert(offsetof(struct task, name) == 136, "debug interface");

enum system_call {
    SYS_SPAWN,
    SYS_EXIT,
    SYS_YIELD,
    SYS_SLEEP,
    SYS_WAIT,
    SYS_KILL,
    SYS_INFO,
    SYS_FOREGROUND,
    SYS_READ,
    SYS_LOCK,
    SYS_UNLOCK,
    SYS_SLICE,
};

void trap_entry(void);
_Noreturn void resume(uint32_t *frame);

static struct task tasks[MAX_TASKS];
static uint32_t stacks[MAX_TASKS][STACK_WORDS] __attribute__((aligned(16)));
static struct task *current;
static int next_id;
static int foreground;

static uint32_t slice = DEFAULT_SLICE;
static uint64_t next_tick;
static uint64_t resumed_at; /* when the current task last got the processor */

static char input[INPUT_BUFFER];
static unsigned input_start, input_count;

/* ---- Helpers ------------------------------------------------------------ */

/* This processor has no 64-bit division, and there is no library that would
 * provide one. This is long division, one binary digit at a time. */
static uint64_t divide(uint64_t n, uint32_t by)
{
    uint64_t quotient = 0, remainder = 0;

    for (int bit = 63; bit >= 0; bit--) {
        remainder = remainder << 1 | (n >> bit & 1);
        if (remainder >= by) {
            remainder -= by;
            quotient |= 1ull << bit;
        }
    }
    return quotient;
}

_Noreturn void power_off(uint32_t exit_code)
{
    EXIT_DEVICE = exit_code == 0 ? EXIT_SUCCESS : exit_code << 16 | EXIT_FAILURE;
    for (;;)
        ;
}

/* The kernel itself is broken. Carrying on could only make things worse. */
static _Noreturn void panic(const char *why)
{
    print("\nkernel panic: %s\n", why);
    print("task %d (%s), pc %08x, mcause %08x, mtval %08x\n", current ? current->id : -1,
          current ? current->name : "none", csr_read(mepc), csr_read(mcause), csr_read(mtval));
    power_off(1);
}

static int slot_of(const struct task *task)
{
    return (int)(task - tasks);
}

static struct task *find(int id)
{
    for (int i = 0; i < MAX_TASKS; i++)
        if (tasks[i].state != TASK_FREE && tasks[i].id == id)
            return &tasks[i];
    return 0;
}

/* ---- Tasks -------------------------------------------------------------- */

static int spawn(const char *name, uint32_t entry, uint32_t argument, int parent)
{
    int slot = 0;

    while (slot < MAX_TASKS && tasks[slot].state != TASK_FREE)
        slot++;
    if (slot == MAX_TASKS)
        return -1;

    /* A known pattern shows later how much of the stack was used. */
    for (int i = 0; i < STACK_WORDS; i++)
        stacks[slot][i] = STACK_FILL;

    struct task *task = &tasks[slot];
    for (int i = 0; i < 32; i++)
        task->frame[i] = 0;
    /* Make it look like a task that was interrupted just before calling its
     * entry function, which will return to task_exit. */
    task->frame[PC] = entry;
    task->frame[RA] = (uint32_t)task_exit;
    task->frame[SP] = (uint32_t)&stacks[slot][STACK_WORDS];
    task->frame[A0] = argument;
    task->id = next_id++;
    task->parent = parent;
    task->name = name;
    task->state = TASK_READY;
    task->held = 0;
    task->run_time = 0;
    task->switches = 0;
    return task->id;
}

static void give(struct mutex *mutex, struct task *task)
{
    mutex->owner = task;
    mutex->next_held = task->held;
    task->held = mutex;
}

/* Pass a lock on to the next task waiting for it, if any. Searching from the
 * old owner onwards means that everyone gets a turn. */
static void release(struct mutex *mutex)
{
    int slot = slot_of(mutex->owner);
    struct mutex **link = &mutex->owner->held;

    while (*link != mutex)
        link = &(*link)->next_held;
    *link = mutex->next_held;
    mutex->owner = 0;

    for (int i = 1; i <= MAX_TASKS; i++) {
        struct task *task = &tasks[(slot + i) % MAX_TASKS];
        if (task->state == TASK_WAITING_LOCK && task->waiting_for == (uint32_t)mutex) {
            task->state = TASK_READY;
            give(mutex, task);
            return;
        }
    }
}

/* Remove a task and everything that depends on it. */
static void end(struct task *task)
{
    int id = task->id;

    task->state = TASK_FREE;
    while (task->held)
        release(task->held);
    if (foreground == id)
        foreground = 0;
    for (int i = 0; i < MAX_TASKS; i++) {
        if (tasks[i].state == TASK_WAITING_TASK && tasks[i].waiting_for == (uint32_t)id)
            tasks[i].state = TASK_READY;
        if (tasks[i].state != TASK_FREE && tasks[i].parent == id && i != IDLE_TASK)
            end(&tasks[i]);
    }
}

static void check_stack(const struct task *task)
{
    const uint32_t *stack = stacks[slot_of(task)];

    for (int i = 0; i < GUARD_WORDS; i++)
        if (stack[i] != STACK_FILL)
            panic("a task used more stack than it has");
}

/* Round robin: the next ready task after the current one, in slot order. The
 * idle task runs only when nobody else can. */
static struct task *choose(void)
{
    int slot = slot_of(current);

    for (int i = 1; i <= MAX_TASKS; i++) {
        struct task *task = &tasks[(slot + i) % MAX_TASKS];
        if (task->state == TASK_READY && slot_of(task) != IDLE_TASK)
            return task;
    }
    return &tasks[IDLE_TASK];
}

static void idle(int argument)
{
    (void)argument;
    for (;;)
        wait_for_interrupt();
}

/* ---- Console input ------------------------------------------------------ */

/* Collect what was typed. If the buffer is full, the rest waits in the serial
 * port. */
static void poll_console(void)
{
    int c;

    while (input_count < INPUT_BUFFER && (c = poll_char()) >= 0) {
        if (c == CTRL_C && foreground != 0) {
            print("^C\n");
            end(find(foreground));
            continue;
        }
        input[(input_start + input_count++) % INPUT_BUFFER] = (char)c;
    }
    for (int i = 0; i < MAX_TASKS && input_count > 0; i++) {
        if (tasks[i].state == TASK_WAITING_INPUT) {
            tasks[i].frame[A0] = (uint8_t)input[input_start];
            tasks[i].state = TASK_READY;
            input_start = (input_start + 1) % INPUT_BUFFER;
            input_count--;
        }
    }
}

/* ---- Traps -------------------------------------------------------------- */

static bool get_info(uint32_t slot, struct task_info *info)
{
    if (slot >= MAX_TASKS || tasks[slot].state == TASK_FREE)
        return false;

    const struct task *task = &tasks[slot];
    int unused = 0;
    while (unused < STACK_WORDS && stacks[slot][unused] == STACK_FILL)
        unused++;

    info->id = task->id;
    info->parent = task->parent;
    info->name = task->name;
    info->state = task->state;
    info->cpu_ms = (uint32_t)divide(task->run_time, TICKS_PER_MS);
    info->switches = task->switches;
    info->stack_used = (uint32_t)(STACK_WORDS - unused) * 4;
    return true;
}

/* Stop the current task because of something it did. */
static void fault(const char *what)
{
    print("\n[task %d (%s) stopped: %s, address %08x, pc %08x]\n", current->id, current->name,
          what, csr_read(mtval), csr_read(mepc));
    if (current->id == IDLE_TASK || current->id == SHELL_TASK)
        panic("the system cannot run without this task");
    end(current);
}

static void block(enum task_state state, uint32_t waiting_for)
{
    current->state = state;
    current->waiting_for = waiting_for;
}

static void system_call(uint64_t now)
{
    uint32_t *frame = current->frame;
    uint32_t a = frame[A0], b = frame[A1], c = frame[A2];

    frame[PC] += 4; /* continue after the ECALL */
    switch (frame[A7]) {
    case SYS_SPAWN:
        frame[A0] = (uint32_t)spawn((const char *)a, b, c, current->id);
        break;
    case SYS_EXIT:
        end(current);
        break;
    case SYS_YIELD:
        current->state = TASK_READY;
        break;
    case SYS_SLEEP:
        block(TASK_SLEEPING, 0);
        current->wake_at = now + (uint64_t)a * TICKS_PER_MS;
        break;
    case SYS_WAIT:
        if (find((int)a) && (int)a != current->id)
            block(TASK_WAITING_TASK, a);
        break;
    case SYS_KILL: {
        struct task *task = find((int)a);
        frame[A0] = task && task->id != IDLE_TASK && task->id != SHELL_TASK;
        if (frame[A0])
            end(task);
        break;
    }
    case SYS_INFO:
        frame[A0] = get_info(a, (struct task_info *)b);
        break;
    case SYS_FOREGROUND:
        foreground = find((int)a) ? (int)a : 0;
        break;
    case SYS_READ:
        block(TASK_WAITING_INPUT, 0);
        poll_console();
        if (current->state == TASK_READY)
            current->state = TASK_RUNNING; /* a key was already there: carry on */
        break;
    case SYS_LOCK: {
        struct mutex *mutex = (struct mutex *)a;
        if (!mutex->owner)
            give(mutex, current);
        else if (mutex->owner != current)
            block(TASK_WAITING_LOCK, a);
        else
            fault("it already holds this lock");
        break;
    }
    case SYS_UNLOCK: {
        struct mutex *mutex = (struct mutex *)a;
        if (mutex->owner == current)
            release(mutex);
        else
            fault("it does not hold this lock");
        break;
    }
    case SYS_SLICE:
        if (a != 0) {
            slice = a * TICKS_PER_US;
            next_tick = now + slice;
            timer_set(next_tick);
        }
        frame[A0] = slice / TICKS_PER_US;
        break;
    default:
        fault("unknown system call");
    }
}

static void timer_interrupt(uint64_t now)
{
    next_tick += slice;
    if (next_tick <= now) /* we are late; do not try to catch up */
        next_tick = now + slice;
    timer_set(next_tick);

    poll_console();
    for (int i = 0; i < MAX_TASKS; i++)
        if (tasks[i].state == TASK_SLEEPING && tasks[i].wake_at <= now)
            tasks[i].state = TASK_READY;
    if (current->state == TASK_RUNNING)
        current->state = TASK_READY; /* its time is up */
}

static const char *const fault_names[] = {
    "jump to a misaligned address", "no program at this address", "illegal instruction",
    "breakpoint", "misaligned load", "load from an address where nothing exists",
    "misaligned store", "store to an address where nothing exists",
};

/* Called by entry.S with the frame of the interrupted task. Returns the frame
 * of the task to continue with, which need not be the same one. */
uint32_t *handle_trap(uint32_t *frame)
{
    uint32_t cause = csr_read(mcause);
    uint64_t now = clock_now();

    /* Interrupts are always on in a task. If they were off, the trap came
     * from the kernel itself. */
    if (!(csr_read(mstatus) & MSTATUS_MPIE) || frame != current->frame)
        panic("the kernel made a mistake");
    current->run_time += now - resumed_at;
    check_stack(current);

    if (cause == MCAUSE_TIMER)
        timer_interrupt(now);
    else if (cause == MCAUSE_ECALL)
        system_call(now);
    else if (cause < sizeof fault_names / sizeof *fault_names)
        fault(fault_names[cause]);
    else
        panic("unexpected trap");

    if (current->state != TASK_RUNNING) {
        current = choose();
        current->state = TASK_RUNNING;
        current->switches++;
    }
    resumed_at = clock_now();
    return current->frame;
}

_Noreturn void kernel_main(void)
{
    uint32_t misa = csr_read(misa);

    print("\nAPEX OS " APEX_OS_VERSION "\nArchitecture: RV32");
    for (const char *p = "IEMAFDCHSUV"; *p; p++)
        if (misa & 1u << (*p - 'A'))
            put_char(*p);
    print("\n");

    spawn("idle", (uint32_t)idle, 0, IDLE_TASK);
    spawn("shell", (uint32_t)shell, 0, IDLE_TASK);
    print("Boot complete.\n\n");

    current = &tasks[SHELL_TASK];
    current->state = TASK_RUNNING;
    current->switches = 1;
    resumed_at = clock_now();
    next_tick = resumed_at + slice;
    timer_set(next_tick);
    csr_set(mie, MIE_MTIE);
    /* What MRET restores when the first task starts: machine mode, and
     * interrupts on. */
    csr_set(mstatus, MSTATUS_MPP | MSTATUS_MPIE);
    resume(current->frame);
}

/* ---- The task's side of a system call ----------------------------------- */

static uint32_t call(enum system_call number, uint32_t a, uint32_t b, uint32_t c)
{
    register uint32_t a0 __asm__("a0") = a;
    register uint32_t a1 __asm__("a1") = b;
    register uint32_t a2 __asm__("a2") = c;
    register uint32_t a7 __asm__("a7") = number;

    __asm__ volatile("ecall" : "+r"(a0) : "r"(a1), "r"(a2), "r"(a7) : "memory");
    return a0;
}

int task_spawn(const char *name, void (*entry)(int), int argument)
{
    return (int)call(SYS_SPAWN, (uint32_t)name, (uint32_t)entry, (uint32_t)argument);
}

_Noreturn void task_exit(void)
{
    call(SYS_EXIT, 0, 0, 0);
    __builtin_unreachable();
}

void task_yield(void) { call(SYS_YIELD, 0, 0, 0); }
void task_sleep(uint32_t milliseconds) { call(SYS_SLEEP, milliseconds, 0, 0); }
void task_wait(int id) { call(SYS_WAIT, (uint32_t)id, 0, 0); }
bool task_kill(int id) { return call(SYS_KILL, (uint32_t)id, 0, 0); }
void set_foreground(int id) { call(SYS_FOREGROUND, (uint32_t)id, 0, 0); }
char read_char(void) { return (char)call(SYS_READ, 0, 0, 0); }
void mutex_lock(struct mutex *mutex) { call(SYS_LOCK, (uint32_t)mutex, 0, 0); }
void mutex_unlock(struct mutex *mutex) { call(SYS_UNLOCK, (uint32_t)mutex, 0, 0); }
uint32_t time_slice(uint32_t microseconds) { return call(SYS_SLICE, microseconds, 0, 0); }

bool task_info(int slot, struct task_info *info)
{
    return call(SYS_INFO, (uint32_t)slot, (uint32_t)info, 0);
}

void say(const char *format, ...)
{
    static struct mutex console;
    va_list args;

    va_start(args, format);
    mutex_lock(&console);
    print_list(format, args);
    mutex_unlock(&console);
    va_end(args);
}

uint32_t uptime_ms(void)
{
    return (uint32_t)divide(clock_now(), TICKS_PER_MS);
}
