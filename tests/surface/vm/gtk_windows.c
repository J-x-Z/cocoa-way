#include "gtk_fixture.h"
#if CW_AUDIO
#include "pcm.h"
#endif
typedef struct _GtkClipboard GtkClipboard;
extern char *getenv(const char *);
extern int strcmp(const char *, const char *);
extern void *gdk_atom_intern_static_string(const char *);
extern GtkClipboard *gtk_clipboard_get(void *);
extern void gtk_clipboard_set_text(GtkClipboard *, const char *, int);
extern char *gtk_clipboard_wait_for_text(GtkClipboard *);
static GtkClipboard *clipboard;
typedef struct _GdkPixbuf GdkPixbuf;
extern void gtk_clipboard_set_image(GtkClipboard *, GdkPixbuf *);
extern GdkPixbuf *gtk_clipboard_wait_for_image(GtkClipboard *);
extern GdkPixbuf *gdk_pixbuf_new(int, int, int, int, int);
extern int gdk_pixbuf_get_width(const GdkPixbuf *);
extern int gdk_pixbuf_get_height(const GdkPixbuf *);
extern int gdk_pixbuf_get_n_channels(const GdkPixbuf *);
extern int gdk_pixbuf_get_rowstride(const GdkPixbuf *);
extern unsigned char *gdk_pixbuf_get_pixels(const GdkPixbuf *);
static int png;

/* Deliberately span multiple wire chunks. Compare straight alpha, not the
   encoder's filters or PNG metadata. See png_clip.rs for the host peer. */
static void image_transfer(int send)
{
    GdkPixbuf *image = send ? gdk_pixbuf_new(0, 1, 8, 257, 113)
                            : gtk_clipboard_wait_for_image(clipboard);
    if (!image || gdk_pixbuf_get_width(image) != 257 || gdk_pixbuf_get_height(image) != 113 ||
        gdk_pixbuf_get_n_channels(image) != 4 || gdk_pixbuf_get_rowstride(image) < 257 * 4)
        exit(9);
    unsigned s = send ? 12345 : 54321;
    for (int y = 0; y < 113; ++y) {
        unsigned char *p = gdk_pixbuf_get_pixels(image) + y * gdk_pixbuf_get_rowstride(image);
        for (int x = 0; x < 257; ++x) {
            s = s * 1664525u + 1013904223u;
            unsigned char pixel[] = {s >> 24, s >> 16, s >> 8, ((x+y)&1) ? 128 : 255};
            for (int i = 0; i < 4; ++i, ++p) {
                if (send) *p = pixel[i];
                else if (*p != pixel[i]) exit(10);
            }
        }
    }
    if (send) gtk_clipboard_set_image(clipboard, image);
    g_object_unref(image);
}

enum Step { PRESS_A, RELEASE_A, PRESS_B, RELEASE_B, CLOSE_B, CLOSE_A, DONE };
static enum Step next = PRESS_A;

struct Window {
    unsigned key;
    enum Step press, close;
    int painted;
};

static int draw(GtkWidget *widget, cairo_t *cr, struct Window *window)
{
    (void)widget;
    int changed = next > window->press;
    if (window->key == 'a')
        cairo_set_source_rgb(cr, !changed, 0, changed);
    else
        cairo_set_source_rgb(cr, changed, 1, 0);
    cairo_paint(cr);
    window->painted = 1;
    return 1;
}

static void check_key(GdkEvent *event, struct Window *window, enum Step expected)
{
    unsigned key;
    if (next != expected || !gdk_event_get_keyval(event, &key) || key != window->key)
        exit(2);
    ++next;
}

static int press(GtkWidget *widget, GdkEvent *event, struct Window *window)
{
    check_key(event, window, window->press);
    if (!window->painted)
        exit(3);
    if (getenv("CW_QA_INTERRUPT")) {
        extern int dprintf(int, const char *, ...);
        dprintf(2, "CW_GTK_INTERRUPTED a\n");
        exit(77);
    }
    window->painted = 0;
#if CW_AUDIO
    play_silence(window->key);
#endif
    if (clipboard && window->key == 'a') {
        if (png) image_transfer(1);
        else gtk_clipboard_set_text(clipboard, "A: \u4f60\u597d\nGuest", -1);
    }
    gtk_widget_queue_draw(widget);
    return 1;
}

static int release(GtkWidget *widget, GdkEvent *event, struct Window *window)
{
    (void)widget;
    check_key(event, window, window->press + 1);
    return 1;
}

static int delete_event(GtkWidget *widget, GdkEvent *event, struct Window *window)
{
    (void)event;
    if (next != window->close)
        exit(4);
    if (!window->painted)
        exit(3);
    /* Only close B if the host offer reached the real GTK data device. */
    if (png && window->key == 'b') {
        image_transfer(0);
    } else if (clipboard && window->key == 'b') {
        char *text = gtk_clipboard_wait_for_text(clipboard);
        if (!text || strcmp(text, "B: \u4e16\u754c\nMac"))
            exit(7);
    }
    ++next;
    gtk_widget_destroy(widget);
    gdk_display_flush(gdk_display_get_default());
    if (next == DONE)
        gtk_main_quit();
    return 1;
}

static void show(struct Window *window, const char *title, int width, int height)
{
    GtkWidget *widget = gtk_window_new(0); /* GTK_WINDOW_TOPLEVEL */
    gtk_window_set_title(widget, title);
    gtk_window_set_decorated(widget, 0);
    gtk_window_set_resizable(widget, 0);
    gtk_widget_set_size_request(widget, width, height);
    gtk_widget_set_app_paintable(widget, 1);
    g_signal_connect_data(widget, "draw", (Callback)draw, window, 0, 0);
    g_signal_connect_data(widget, "key-press-event", (Callback)press, window, 0, 0);
    g_signal_connect_data(widget, "key-release-event", (Callback)release, window, 0, 0);
    g_signal_connect_data(widget, "delete-event", (Callback)delete_event, window, 0, 0);
    gtk_widget_show(widget);
    /* Distinguish the two clients of the same seat by color AND hotspot.
       The fixture never grabs the host pointer or synthesizes a desktop event. */
    int first = window->key == 'a';
    cairo_surface_t *icon = cairo_image_surface_create(0, 17, 13); /* ARGB32 */
    cairo_t *cr = cairo_create(icon);
    cairo_set_source_rgb(cr, first, !first, 1);
    cairo_paint(cr);
    cairo_destroy(cr);
    GdkCursor *cursor = gdk_cursor_new_from_surface(gdk_display_get_default(), icon,
                                                    first ? 1 : 5, first ? 3 : 7);
    if (!cursor) exit(6);
    gdk_window_set_cursor(gtk_widget_get_window(widget), cursor);
    g_object_unref(cursor);
    cairo_surface_destroy(icon);
}

int main(int argc, char **argv)
{
    struct Window a = {'a', PRESS_A, CLOSE_A, 0};
    struct Window b = {'b', PRESS_B, CLOSE_B, 0};
    gtk_init(&argc, &argv);
    png = getenv("CW_GTK_PNG") != 0;
    if (png || getenv("CW_GTK_TEXT")) {
        clipboard = gtk_clipboard_get(gdk_atom_intern_static_string("CLIPBOARD"));
        if (!clipboard) exit(8);
    }
    show(&a, "GTK A", 480, 300);
    show(&b, "GTK B", 360, 240);
    gtk_main();
    return next == DONE ? 0 : 5;
}
