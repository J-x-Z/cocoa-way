/* GTK owns the red toplevel and dispatches the shared Wayland connection. */
#include "gtk_fixture.h"

/* Runtime DSOs only: the generated Wayland request wrappers are header-only.
   Bind every new global at v1, including our own seat (no pointer.frame). */
typedef struct wl_proxy Proxy;
struct wl_interface;
extern const struct wl_interface wl_registry_interface, wl_compositor_interface,
    wl_subcompositor_interface, wl_shm_interface, wl_shm_pool_interface,
    wl_buffer_interface, wl_surface_interface, wl_subsurface_interface,
    wl_seat_interface, wl_pointer_interface;
extern Proxy *gdk_wayland_display_get_wl_display(GdkDisplay *);
extern Proxy *gdk_wayland_window_get_wl_surface(GdkWindow *);
extern int wl_display_roundtrip(Proxy *);
extern int wl_display_flush(Proxy *);
extern int wl_display_get_error(Proxy *);
extern unsigned wl_proxy_get_version(Proxy *);
extern Proxy *wl_proxy_marshal_flags(Proxy *, unsigned, const struct wl_interface *,
                                     unsigned, unsigned, ...);
extern int wl_proxy_add_listener(Proxy *, Callback *, void *);
extern void wl_proxy_destroy(Proxy *);
extern int strcmp(const char *, const char *);
extern int memfd_create(const char *, unsigned);
extern long write(int, const void *, unsigned long);
extern int close(int);

enum { WIDTH = 120, HEIGHT = 80, BYTES = WIDTH * HEIGHT * 4, BTN_LEFT = 0x110 };
enum Step { CHILD_DOWN, CHILD_UP, PARENT_DOWN, PARENT_UP, WAIT_CLOSE, FINISHED };
static enum Step step;
static Proxy *display, *compositor, *subcompositor, *shm, *seat, *pointer;
static Proxy *parent, *child, *role, *blue, *green, *focus;
static int local_x, local_y, painted;

static Proxy *required(Proxy *proxy)
{
    if (!proxy) exit(20);
    return proxy;
}

static void destroy(Proxy *proxy, unsigned opcode)
{
    wl_proxy_marshal_flags(proxy, opcode, 0, 1, 1 /* WL_MARSHAL_FLAG_DESTROY */);
}

static void commit(Proxy *surface)
{
    wl_proxy_marshal_flags(surface, 6, 0, wl_proxy_get_version(surface), 0);
}

static void show_child(Proxy *buffer, int x, int y)
{
    wl_proxy_marshal_flags(role, 1, 0, 1, 0, x, y);                    /* set_position */
    wl_proxy_marshal_flags(child, 1, 0, 1, 0, buffer, 0, 0);           /* attach */
    wl_proxy_marshal_flags(child, 2, 0, 1, 0, 0, 0, WIDTH, HEIGHT);   /* damage */
    commit(child); /* Default synchronized mode: wait for the parent's commit. */
}

static void make_buffers(void)
{
    /* Separate immutable ranges: no dependence on the timing of wl_buffer.release. */
    static unsigned pixels[2][WIDTH * HEIGHT];
    for (int i = 0; i < WIDTH * HEIGHT; ++i) {
        pixels[0][i] = 0xff0000ffu;
        pixels[1][i] = 0xff00ff00u;
    }
    int fd = memfd_create("gtk-subsurface", 1 /* MFD_CLOEXEC */);
    if (fd < 0 || write(fd, pixels, sizeof pixels) != 2 * BYTES) exit(21);
    Proxy *pool = required(wl_proxy_marshal_flags(shm, 0, &wl_shm_pool_interface,
                                                  1, 0, (void *)0, fd, 2 * BYTES));
    if (close(fd)) exit(21);
    blue = required(wl_proxy_marshal_flags(pool, 0, &wl_buffer_interface, 1, 0,
        (void *)0, 0, WIDTH, HEIGHT, WIDTH * 4, 0u /* ARGB8888 */));
    green = required(wl_proxy_marshal_flags(pool, 0, &wl_buffer_interface, 1, 0,
        (void *)0, BYTES, WIDTH, HEIGHT, WIDTH * 4, 0u));
    destroy(pool, 1);
}

static void motion(void *data, Proxy *p, unsigned time, int x, int y)
{
    (void)data; (void)p; (void)time;
    local_x = x;
    local_y = y;
}

static void enter(void *data, Proxy *p, unsigned serial, Proxy *surface, int x, int y)
{
    if (step == CHILD_UP || step == PARENT_UP) exit(22);
    focus = surface;
    motion(data, p, serial, x, y);
}

static void leave(void *data, Proxy *p, unsigned serial, Proxy *surface)
{
    (void)data; (void)p; (void)serial;
    if (step == CHILD_UP || step == PARENT_UP) exit(22);
    /* GTK can destroy the proxy while a final leave is already queued.
       libwayland then reports NULL, never a new parent or child. */
    if (surface != focus && !(step == FINISHED && !surface && focus == parent)) exit(32);
    focus = 0;
}

static int near(int fixed, int pixel)
{
    /* wl_fixed_t is signed 24.8. Do not round a fractional miss into range. */
    return fixed >= (pixel - 2) * 256 && fixed <= (pixel + 2) * 256;
}

static void button(void *data, Proxy *p, unsigned serial, unsigned time,
                   unsigned code, unsigned state)
{
    (void)data; (void)p; (void)serial; (void)time;
    int first = step == CHILD_DOWN || step == CHILD_UP;
    unsigned down = step == CHILD_DOWN || step == PARENT_DOWN;
    if (!painted || step >= WAIT_CLOSE || code != BTN_LEFT || state != down) exit(23);
    if (focus != (first ? child : parent)) exit(24);
    if (!near(local_x, first ? 60 : 140) || !near(local_y, first ? 40 : 100)) exit(25);
    ++step;
    if (down) return;
    if (first) {
        show_child(green, 250, 180);
    } else {
        destroy(role, 0);
        destroy(child, 0);
        destroy(blue, 0);
        destroy(green, 0);
    }
    commit(parent);
    if (wl_display_flush(display) < 0) exit(26);
}

static void axis(void *data, Proxy *p, unsigned time, unsigned which, int value)
{
    (void)data; (void)p; (void)time; (void)which; (void)value;
}

static void capabilities(void *data, Proxy *s, unsigned caps)
{
    (void)data;
    static Callback events[] = { (Callback)enter, (Callback)leave, (Callback)motion,
                                 (Callback)button, (Callback)axis };
    if (!(caps & 1)) exit(27);
    if (pointer) return;
    pointer = required(wl_proxy_marshal_flags(s, 0, &wl_pointer_interface, 1, 0, (void *)0));
    if (wl_proxy_add_listener(pointer, events, 0)) exit(27);
}

static void global(void *data, Proxy *registry, unsigned id, const char *name, unsigned version)
{
    (void)data;
    static Callback seat_events[] = { (Callback)capabilities };
    static const struct {
        const char *name;
        const struct wl_interface *interface;
        Proxy **slot;
    } globals[] = {
        { "wl_compositor", &wl_compositor_interface, &compositor },
        { "wl_subcompositor", &wl_subcompositor_interface, &subcompositor },
        { "wl_shm", &wl_shm_interface, &shm },
        { "wl_seat", &wl_seat_interface, &seat },
    };
    for (unsigned i = 0; i < sizeof globals / sizeof globals[0]; ++i) {
        Proxy **slot = globals[i].slot;
        if (*slot || strcmp(name, globals[i].name)) continue;
        if (!version) exit(28);
        *slot = required(wl_proxy_marshal_flags(registry, 0, globals[i].interface,
                                                1, 0, id, name, 1u, (void *)0));
        if (slot == &seat && wl_proxy_add_listener(seat, seat_events, 0)) exit(27);
    }
}

static void removed(void *data, Proxy *registry, unsigned id)
{
    (void)data; (void)registry; (void)id;
}

static void setup(void)
{
    static Callback events[] = { (Callback)global, (Callback)removed };
    display = required(gdk_wayland_display_get_wl_display(gdk_display_get_default()));
    Proxy *registry = required(wl_proxy_marshal_flags(display, 1, &wl_registry_interface,
        wl_proxy_get_version(display), 0, (void *)0));
    if (wl_proxy_add_listener(registry, events, 0) || wl_display_roundtrip(display) < 0)
        exit(28);
    wl_proxy_destroy(registry);
    if (!compositor || !subcompositor || !shm || !seat ||
        wl_display_roundtrip(display) < 0 || !pointer) exit(29);
    make_buffers();
}

static int draw(GtkWidget *window, cairo_t *cr, void *data)
{
    (void)window; (void)data;
    cairo_set_source_rgb(cr, 1, 0, 0);
    cairo_paint(cr);
    painted = 1;
    return 1;
}

static int close_window(GtkWidget *window, GdkEvent *event, void *data)
{
    (void)event; (void)data;
    if (step != WAIT_CLOSE) exit(30);
    gtk_widget_destroy(window);
    gdk_display_flush(gdk_display_get_default());
    if (wl_display_get_error(display) || wl_display_flush(display) < 0) exit(26);
    step = FINISHED;
    gtk_main_quit();
    return 1;
}

int main(int argc, char **argv)
{
    gtk_init(&argc, &argv);
    setup();
    GtkWidget *window = gtk_window_new(0);
    gtk_window_set_title(window, "GTK Subsurface");
    gtk_window_set_decorated(window, 0);
    gtk_window_set_resizable(window, 0);
    gtk_widget_set_size_request(window, 480, 300);
    gtk_widget_set_app_paintable(window, 1);
    g_signal_connect_data(window, "draw", (Callback)draw, 0, 0, 0);
    g_signal_connect_data(window, "delete-event", (Callback)close_window, 0, 0, 0);
    gtk_widget_show(window);
    parent = required(gdk_wayland_window_get_wl_surface(gtk_widget_get_window(window)));
    child = required(wl_proxy_marshal_flags(compositor, 0, &wl_surface_interface,
                                            1, 0, (void *)0));
    role = required(wl_proxy_marshal_flags(subcompositor, 1, &wl_subsurface_interface,
                                           1, 0, (void *)0, child, parent));
    show_child(blue, 80, 60);
    /* Let GTK commit the first parent buffer after its xdg configure. */
    gtk_widget_queue_draw(window);
    gtk_main();
    return step == FINISHED ? 0 : 31;
}
