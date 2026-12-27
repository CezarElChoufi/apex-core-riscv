/* Text input and output through the serial port. */

#ifndef CONSOLE_H
#define CONSOLE_H

#include <stdarg.h>

void put_char(char c);

/* Supports %d %u %x %c %s and %%, with an optional width such as %8u or %08x.
 * A minus sign (%-8s) pads on the right. */
__attribute__((format(printf, 1, 2))) void print(const char *format, ...);
void print_list(const char *format, va_list args);

/* The next character typed, or -1 if there is none. */
int poll_char(void);

/* Waits for a character. */
char get_char(void);

#endif
