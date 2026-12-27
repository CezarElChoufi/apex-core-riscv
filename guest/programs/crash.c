/* Reads from an address where nothing exists. The start-up code turns the
 * exception into exit code 105: 100 plus cause 5, a load access fault. */

int main(void)
{
    return *(volatile int *)0x90000000;
}
