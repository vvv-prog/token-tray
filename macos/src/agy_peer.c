#include <arpa/inet.h>
#include <libproc.h>
#include <string.h>
#include <sys/proc_info.h>

// Only send a local service token to the installed agy listening on loopback.
int agy_listens(int pid, uint16_t port, const char *expected) {
    char path[PROC_PIDPATHINFO_MAXSIZE];
    if (proc_pidpath(pid, path, sizeof path) <= 0 || strcmp(expected, path))
        return 0;
    struct proc_fdinfo fds[1024];
    int n = proc_pidinfo(pid, PROC_PIDLISTFDS, 0, fds, sizeof fds);
    for (int i = 0; i < n / (int)sizeof *fds; i++) {
        if (fds[i].proc_fdtype != PROX_FDTYPE_SOCKET)
            continue;
        struct socket_fdinfo s;
        if (proc_pidfdinfo(pid, fds[i].proc_fd, PROC_PIDFDSOCKETINFO, &s, sizeof s) != sizeof s ||
            s.psi.soi_kind != SOCKINFO_TCP)
            continue;
        const struct tcp_sockinfo *tcp = &s.psi.soi_proto.pri_tcp;
        const struct in_sockinfo *ip = &tcp->tcpsi_ini;
        if (tcp->tcpsi_state == TSI_S_LISTEN && ntohs((uint16_t)ip->insi_lport) == port &&
            ip->insi_laddr.ina_46.i46a_addr4.s_addr == htonl(INADDR_LOOPBACK))
            return 1;
    }
    return 0;
}
