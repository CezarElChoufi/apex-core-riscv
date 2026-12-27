/* Repeats every line in capital letters. Ends at Ctrl-D. */

#include "console.h"

#define END_OF_INPUT 4

int main(void)
{
    unsigned count = 0;

    print("Type something and press Enter. Ctrl-D ends the program.\n");
    for (;;) {
        char c = get_char();

        if (c == END_OF_INPUT)
            break;
        if (c >= 'a' && c <= 'z')
            c -= 'a' - 'A';
        put_char(c);
        count++;
    }
    print("%u characters\n", count);
    return 0;
}
