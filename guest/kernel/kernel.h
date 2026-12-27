/* What the kernel offers to tasks. */

#ifndef KERNEL_H
#define KERNEL_H

#include <stdbool.h>
#include <stdint.h>

#define APEX_OS_VERSION "0.1"

#define MAX_TASKS  16
#define STACK_SIZE 4096
#define MAX_NAME   12

/* Tasks with a fixed role. Neither can be stopped. */
#define IDLE_TASK  0
#define SHELL_TASK 1

/* Characters with a meaning of their own. */
#define CTRL_C 3
#define CTRL_D 4

enum task_state {
    TASK_FREE, /* this slot is not in use */
    TASK_READY,
    TASK_RUNNING,
    TASK_SLEEPING,
    TASK_WAITING_TASK,
    TASK_WAITING_INPUT,
    TASK_WAITING_LOCK,
};

struct task_info {
    int id;
    int parent;
    const char *name;
    enum task_state state;
    uint32_t cpu_ms;
    uint32_t switches;    /* times it was given the processor */
    uint32_t stack_used;  /* the most it ever used, in bytes */
};

/* A lock that one task can hold at a time. Starts out as all zeros. */
struct mutex {
    struct task *owner;
    struct mutex *next_held; /* the owner's other locks */
};

/* System calls. Each one enters the kernel through ECALL. */

/* Starts entry(argument) as a new task. Returns its id, or -1 if there is no
 * free slot. The new task ends when entry returns, or when its parent ends. */
int task_spawn(const char *name, void (*entry)(int), int argument);
_Noreturn void task_exit(void);
/* Lets other tasks run first. */
void task_yield(void);
void task_sleep(uint32_t milliseconds);
/* Returns when the task has ended; at once if there is no such task. */
void task_wait(int id);
/* Returns false if there is no such task or it must not be stopped. */
bool task_kill(int id);
/* Fills in *info. Returns false if the slot (0 to MAX_TASKS - 1) is free. */
bool task_info(int slot, struct task_info *info);
/* The task that Ctrl-C stops, or 0 for none. */
void set_foreground(int id);
/* Waits for a key. */
char read_char(void);
void mutex_lock(struct mutex *mutex);
void mutex_unlock(struct mutex *mutex);
/* How long a task may run before the next one gets a turn. Returns the value
 * in use; 0 changes nothing. */
uint32_t time_slice(uint32_t microseconds);

/* Not system calls. */

/* Like print, but text from different tasks does not get mixed up. */
__attribute__((format(printf, 1, 2))) void say(const char *format, ...);
uint32_t uptime_ms(void);
_Noreturn void power_off(uint32_t exit_code);

void shell(int argument);

struct program {
    const char *name;
    const char *help;
    void (*entry)(int argument);
};

extern const struct program programs[];
extern const int program_count;

#endif
