// No persistent helper. LaunchServices reuses a running copy.
#include <unistd.h>
int main(void) {
    execl("/usr/bin/open", "open", "/Applications/TokenTray.app", (char *)0);
    return 1;
}
