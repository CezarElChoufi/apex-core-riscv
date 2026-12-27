/* The shell: reads a line, finds the command, runs it. It is an ordinary task
 * and gets everything it shows from system calls. */

#include "board.h"
#include "kernel.h"

#define LINE_SIZE 80
#define MAX_WORDS 8

/* Tells `apex console` that this program repeats what is typed. */
const char console_echo = 1;

extern char bss_end[]; /* from the linker script */
extern char stack_top[];

static bool equal(const char *a, const char *b)
{
    while (*a && *a == *b)
        a++, b++;
    return *a == *b;
}

/* Reads a number that is not negative. Returns false if it is not one. */
static bool parse(const char *text, int *value)
{
    uint32_t n = 0;

    if (!*text)
        return false;
    for (; *text; text++) {
        uint32_t digit = (uint32_t)(*text - '0');
        if (digit > 9 || n > (INT32_MAX - digit) / 10)
            return false;
        n = n * 10 + digit;
    }
    *value = (int)n;
    return true;
}

/* ---- Built-in commands -------------------------------------------------- */

static void help(int count, char **words);

static void echo(int count, char **words)
{
    for (int i = 1; i < count; i++)
        say(i + 1 < count ? "%s " : "%s", words[i]);
    say("\n");
}

static void tasks(int count, char **words)
{
    static const char *const states[] = {
        [TASK_READY] = "ready",           [TASK_RUNNING] = "running",
        [TASK_SLEEPING] = "sleeping",     [TASK_WAITING_TASK] = "wait: task",
        [TASK_WAITING_INPUT] = "wait: key", [TASK_WAITING_LOCK] = "wait: lock",
    };
    struct task_info info;

    (void)count, (void)words;
    say("%3s  %-8s %-11s %8s %9s %6s\n", "id", "name", "state", "cpu ms", "switches", "stack");
    for (int slot = 0; slot < MAX_TASKS; slot++)
        if (task_info(slot, &info))
            say("%3d  %-8s %-11s %8u %9u %6u\n", info.id, info.name, states[info.state],
                info.cpu_ms, info.switches, info.stack_used);
}

static void kill(int count, char **words)
{
    int id;

    if (count != 2 || !parse(words[1], &id))
        say("usage: kill ID (see tasks)\n");
    else if (!task_kill(id))
        say("cannot stop task %d\n", id);
}

static void uptime(int count, char **words)
{
    uint32_t ms = uptime_ms();

    (void)count, (void)words;
    say("%u.%03u seconds\n", ms / 1000, ms % 1000);
}

static void memory(int count, char **words)
{
    uint32_t start = 0x80000000;

    (void)count, (void)words;
    say("system        %08x to %08x, %u KiB\n", start, (uint32_t)stack_top,
        ((uint32_t)stack_top - start) / 1024);
    say("task stacks   %u of %u bytes each\n", MAX_TASKS, STACK_SIZE);
    say("kernel stack  %u bytes\n", (uint32_t)(stack_top - bss_end) & ~15u);
}

static void set_slice(int count, char **words)
{
    int us = 0;

    if (count > 2 || (count == 2 && (!parse(words[1], &us) || us < 100 || us > 1000000))) {
        say("usage: slice [MICROSECONDS], from 100 to 1000000\n");
        return;
    }
    say("each task runs for up to %u microseconds\n", time_slice((uint32_t)us));
}

static void clear(int count, char **words)
{
    (void)count, (void)words;
    say("\033[2J\033[H"); /* erase the screen, go to the top left */
}

static void shutdown(int count, char **words)
{
    (void)count, (void)words;
    say("Goodbye.\n");
    power_off(0);
}

static const struct {
    const char *name;
    const char *help;
    void (*run)(int count, char **words);
} commands[] = {
    {"help", "show this list", help},
    {"echo", "repeat the words that follow", echo},
    {"tasks", "list all tasks", tasks},
    {"kill", "stop task ID", kill},
    {"uptime", "time since the machine started", uptime},
    {"memory", "show how memory is used", memory},
    {"slice", "show or set how long a task runs before the next", set_slice},
    {"clear", "clear the screen", clear},
    {"shutdown", "switch the machine off", shutdown},
};

#define COMMAND_COUNT (int)(sizeof commands / sizeof *commands)

static void help(int count, char **words)
{
    (void)count, (void)words;
    say("Commands:\n");
    for (int i = 0; i < COMMAND_COUNT; i++)
        say("  %-9s %s\n", commands[i].name, commands[i].help);
    say("Programs (add a number N, and & to run in the background):\n");
    for (int i = 0; i < program_count; i++)
        say("  %-9s %s\n", programs[i].name, programs[i].help);
}

/* ---- Reading and running a line ----------------------------------------- */

/* Shows characters as they are typed. Returns false for Ctrl-D on an empty
 * line. */
static bool read_line(char *line)
{
    static char previous;
    int length = 0;

    for (;;) {
        char c = read_char();
        bool second_half = c == '\n' && previous == '\r'; /* Windows sends both */
        previous = c;

        if (second_half)
            continue;
        if (c == '\r' || c == '\n') {
            say("\n");
            line[length] = '\0';
            return true;
        }
        if (c == CTRL_D && length == 0) {
            say("\n");
            return false;
        }
        if (c == CTRL_C) { /* forget this line */
            say("^C\n");
            line[0] = '\0';
            return true;
        }
        if (c == '\033') { /* an arrow or function key: skip all of it */
            if (read_char() == '[')
                while ((c = read_char()) < '@')
                    ;
        } else if ((c == '\b' || c == 127) && length > 0) {
            length--;
            say("\b \b");
        } else if (c >= ' ' && c < 127 && length < LINE_SIZE - 1) {
            line[length++] = c;
            say("%c", c);
        }
    }
}

static int split(char *line, char **words)
{
    int count = 0;

    while (count < MAX_WORDS) {
        while (*line == ' ')
            *line++ = '\0';
        if (!*line)
            break;
        words[count++] = line;
        while (*line && *line != ' ')
            line++;
    }
    return count;
}

static void start(const struct program *program, int count, char **words)
{
    int argument = 0;
    bool background = equal(words[count - 1], "&");

    if (background)
        count--;
    if (count > 2 || (count == 2 && !parse(words[1], &argument))) {
        say("usage: %s [N] [&]\n", program->name);
        return;
    }
    int id = task_spawn(program->name, program->entry, argument);
    if (id < 0) {
        say("too many tasks\n");
    } else if (background) {
        say("task %d started\n", id);
    } else {
        set_foreground(id);
        task_wait(id);
    }
}

static void execute(int count, char **words)
{
    for (int i = 0; i < COMMAND_COUNT; i++) {
        if (equal(words[0], commands[i].name)) {
            commands[i].run(count, words);
            return;
        }
    }
    for (int i = 0; i < program_count; i++) {
        if (equal(words[0], programs[i].name)) {
            start(&programs[i], count, words);
            return;
        }
    }
    say("%s: no such command; try help\n", words[0]);
}

void shell(int argument)
{
    char line[LINE_SIZE];
    char *words[MAX_WORDS];

    (void)argument;
    for (;;) {
        say("apex> ");
        if (!read_line(line))
            shutdown(0, 0);
        int count = split(line, words);
        if (count > 0)
            execute(count, words);
    }
}
