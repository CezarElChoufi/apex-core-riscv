#include "console.h"
#include "board.h"

#include <stdbool.h>

void put_char(char c)
{
    if (c == '\n')
        put_char('\r'); /* a terminal needs both to start a new line */
    while (!(UART_STATUS & UART_OUTPUT_READY))
        ;
    UART_DATA = (uint8_t)c;
}

int poll_char(void)
{
    return UART_STATUS & UART_INPUT_READY ? UART_DATA : -1;
}

char get_char(void)
{
    int c;

    do
        c = poll_char();
    while (c < 0);
    return (char)c;
}

static void put_padded(const char *text, int length, int width, char pad, bool left)
{
    for (int i = length; !left && i < width; i++)
        put_char(pad);
    for (int i = 0; i < length; i++)
        put_char(text[i]);
    for (int i = length; left && i < width; i++)
        put_char(' ');
}

static void put_number(uint32_t value, uint32_t base, bool negative, int width, char pad, bool left)
{
    char text[11]; /* a sign and up to ten digits */
    int start = sizeof text;

    do {
        text[--start] = "0123456789abcdef"[value % base];
        value /= base;
    } while (value != 0);
    if (negative && pad == '0') {
        put_char('-'); /* the sign goes before the zeros */
        width--;
    } else if (negative) {
        text[--start] = '-';
    }
    put_padded(text + start, (int)sizeof text - start, width, pad, left);
}

void print(const char *format, ...)
{
    va_list args;

    va_start(args, format);
    print_list(format, args);
    va_end(args);
}

void print_list(const char *format, va_list args)
{
    for (const char *p = format; *p != '\0'; p++) {
        if (*p != '%') {
            put_char(*p);
            continue;
        }
        bool left = p[1] == '-';
        if (left)
            p++;
        char pad = !left && p[1] == '0' ? '0' : ' ';
        int width = 0;
        while (p[1] >= '0' && p[1] <= '9')
            width = width * 10 + (*++p - '0');

        switch (*++p) {
        case 'd': {
            int n = va_arg(args, int);
            put_number(n < 0 ? 0u - (uint32_t)n : (uint32_t)n, 10, n < 0, width, pad, left);
            break;
        }
        case 'u':
            put_number(va_arg(args, uint32_t), 10, false, width, pad, left);
            break;
        case 'x':
            put_number(va_arg(args, uint32_t), 16, false, width, pad, left);
            break;
        case 'c':
            put_char((char)va_arg(args, int));
            break;
        case 's': {
            const char *text = va_arg(args, const char *);
            int length = 0;
            while (text[length] != '\0')
                length++;
            put_padded(text, length, width, ' ', left);
            break;
        }
        case '%':
            put_char('%');
            break;
        default: /* a mistake in the format: stop before reading further */
            return;
        }
    }
}
