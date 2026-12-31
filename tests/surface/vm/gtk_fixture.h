/* Linux/AArch64 GTK 3 fixture. Only the runtime DSOs are in the guest cache. */
typedef struct _GtkWidget GtkWidget;
typedef union _GdkEvent GdkEvent;
typedef struct _GdkDisplay GdkDisplay;
typedef struct _GdkCursor GdkCursor;
typedef struct _GdkWindow GdkWindow;
typedef struct _cairo_surface cairo_surface_t;
typedef struct _cairo cairo_t;
typedef void (*Callback)(void);

extern void gtk_init(int *, char ***);
extern GtkWidget *gtk_window_new(int);
extern void gtk_window_set_title(GtkWidget *, const char *);
extern void gtk_window_set_decorated(GtkWidget *, int);
extern void gtk_window_set_resizable(GtkWidget *, int);
extern void gtk_widget_set_size_request(GtkWidget *, int, int);
extern void gtk_widget_set_app_paintable(GtkWidget *, int);
extern void gtk_widget_show(GtkWidget *);
extern GdkWindow *gtk_widget_get_window(GtkWidget *);
extern void gtk_widget_queue_draw(GtkWidget *);
extern void gtk_widget_destroy(GtkWidget *);
extern void gtk_main(void);
extern void gtk_main_quit(void);
extern unsigned long g_signal_connect_data(void *, const char *, Callback, void *,
                                           void (*)(void *, void *), unsigned);
extern int gdk_event_get_keyval(const GdkEvent *, unsigned *);
extern GdkDisplay *gdk_display_get_default(void);
extern void gdk_display_flush(GdkDisplay *);
extern GdkCursor *gdk_cursor_new_from_surface(GdkDisplay *, cairo_surface_t *, double, double);
extern void gdk_window_set_cursor(GdkWindow *, GdkCursor *);
extern void g_object_unref(void *);
extern cairo_surface_t *cairo_image_surface_create(int, int, int);
extern cairo_t *cairo_create(cairo_surface_t *);
extern void cairo_surface_destroy(cairo_surface_t *);
extern void cairo_destroy(cairo_t *);
extern void cairo_set_source_rgb(cairo_t *, double, double, double);
extern void cairo_paint(cairo_t *);
extern _Noreturn void exit(int);

/* Pass the kernel stack and the loader's fini hook (incoming x0) to glibc. */
__asm__(".text\n"
        ".globl _start\n"
        ".type _start, %function\n"
        "_start:\n"
        "mov x29, xzr\n"
        "mov x30, xzr\n"
        "mov x5, x0\n"
        "adrp x0, main\n"
        "add x0, x0, :lo12:main\n"
        "ldr x1, [sp]\n"
        "add x2, sp, #8\n"
        "mov x3, xzr\n"
        "mov x4, xzr\n"
        "mov x6, sp\n"
        "bl __libc_start_main\n"
        "brk #0\n"
        ".size _start, .-_start\n");
