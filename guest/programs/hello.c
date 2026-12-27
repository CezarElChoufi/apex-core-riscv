/* The first words spoken by a program inside APEX. */

#include "console.h"

int main(void)
{
    print("Hello from inside APEX!\n");
    print("%d + %d = %d, and in hexadecimal %08x\n", -5, 12, -5 + 12, -5);
    print("[%5d] [%-5d] [%05d] [%-6s] %c%%\n", -42, 42, -42, "abc", 'z');
    return 0;
}
