/* Matrix multiplication, checked with Freivalds' method: if C = A * B then
 * C * v must equal A * (B * v) for any vector v. */

#define N 48

static int a[N][N], b[N][N], c[N][N];

int main(void)
{
    for (int i = 0; i < N; i++)
        for (int j = 0; j < N; j++) {
            a[i][j] = (i * 7 + j * 13) % 101 - 50;
            b[i][j] = (i * 11 + j * 3) % 97 - 48;
        }

    for (int i = 0; i < N; i++)
        for (int j = 0; j < N; j++) {
            int sum = 0;
            for (int k = 0; k < N; k++)
                sum += a[i][k] * b[k][j];
            c[i][j] = sum;
        }

    int bv[N];
    for (int i = 0; i < N; i++) {
        bv[i] = 0;
        for (int j = 0; j < N; j++)
            bv[i] += b[i][j] * (j + 1);
    }
    for (int i = 0; i < N; i++) {
        int left = 0, right = 0;
        for (int j = 0; j < N; j++) {
            left += c[i][j] * (j + 1);
            right += a[i][j] * bv[j];
        }
        if (left != right)
            return 1;
    }
    return 0;
}
