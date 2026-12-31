#include "render_context.h"
#include "render_server.h"
#include "virglrenderer.h"
#include "virgl_server.h"
#include <limits.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

#if !defined(ENABLE_NEPTUNE) || !defined(ENABLE_RENDER_SERVER_WORKER_PROCESS)
#error "Neptune display workers must be isolated processes"
#endif

/* Only accept the two argv layouts produced by the pinned launcher. The
 * upstream parser uses atoi and truncates names; neither can change which
 * process the owner is asked to authorize. */
static bool decimal(const char *s, unsigned minimum, unsigned limit)
{
    if (!*s || (*s=='0' && s[1])) return false;
    unsigned n=0;
    for (; *s; ++s) {
        unsigned v=(unsigned char)*s-'0';
        if (v>9 || n>(limit-v)/10) return false;
        n=n*10+v;
    }
    return n>=minimum;
}

int main(int argc, char **argv)
{
    struct render_context_args args={.ctx_fd=-1};
    const bool parent=argc==3 && !strcmp(argv[1],"--socket-fd") && decimal(argv[2],3,INT_MAX);
    if (!parent && !(argc==9 &&
        !strcmp(argv[1],"--worker-context-fd") && decimal(argv[2],3,INT_MAX) &&
        !strcmp(argv[3],"--worker-context-id") && decimal(argv[4],1,INT_MAX) &&
        !strcmp(argv[5],"--worker-context-init-flags") && decimal(argv[6],0,INT_MAX) &&
        !strcmp(argv[7],"--worker-context-name") && strlen(argv[8])<sizeof args.ctx_name))
        return EXIT_FAILURE;

    render_log_init();
    if (!cwn_virgl_owner_start(parent)) {
        render_log("cwn: %s channel or plan rejected",parent ? "server" : "worker");
        return EXIT_FAILURE;
    }
    if (!render_server_main(argc,argv,&args)) {
        /* virgl ends the parent loop with false even on clean stream EOF.
         * Require independent control and display receipts, never exit alone. */
        if (parent && cwn_virgl_client_drained() && cwn_virgl_displays_joined()) return EXIT_SUCCESS;
        render_log("cwn: %s stopped without a clean drain",parent ? "server" : "worker");
        return EXIT_FAILURE;
    }
    if (!args.valid) return parent ? EXIT_SUCCESS : EXIT_FAILURE;
    if (parent || args.ctx_fd<3 || strcmp(args.ctx_name,argv[8])) return EXIT_FAILURE;

    struct cwn_virgl_grant grant={0};
    struct cwn_session_result result={0};
    enum cwn_virgl_route route=cwn_virgl_owner_route(&args,&grant);
    int status=-1;
    switch (route) {
    case CWN_VIRGL_NORMAL:
        return render_context_main(&args) ? EXIT_SUCCESS : EXIT_FAILURE;
    case CWN_VIRGL_WINDOW:
        status=cwn_virgl_window(&args,&grant,&result);
        break;
    case CWN_VIRGL_DXMT:
#ifdef CW_NEPTUNE_DXMT
        status=cwn_virgl_dxmt_window(&args,&grant,&result);
#else
        close(args.ctx_fd);
#endif
        break;
    default:
        close(args.ctx_fd);
        return EXIT_FAILURE;
    }
    bool accepted=cwn_virgl_owner_finished(grant.user,status,&result);
    return status==1 && accepted ? EXIT_SUCCESS : EXIT_FAILURE;
}
