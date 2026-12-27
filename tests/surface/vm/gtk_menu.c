/* Dismiss a GtkMenu at the edge, then reopen and select its item. */
#include "gtk_fixture.h"

extern void gtk_widget_add_events(GtkWidget *, int);
extern int gdk_event_get_button(const GdkEvent *, unsigned *);
extern GtkWidget *gtk_menu_new(void);
extern GtkWidget *gtk_menu_item_new_with_label(const char *);
extern void gtk_menu_shell_append(GtkWidget *, GtkWidget *);
extern void gtk_menu_attach_to_widget(GtkWidget *, GtkWidget *, void (*)(GtkWidget *, GtkWidget *));
extern void gtk_menu_popup_at_pointer(GtkWidget *, const GdkEvent *);

enum Stage { START, EDGE, BACK, OPEN, SELECTED, FINISHED };
static enum Stage stage;
static int painted;

static int draw(GtkWidget *widget, cairo_t *cr, void *unused)
{
    (void)widget;
    (void)unused;
    cairo_set_source_rgb(cr, stage == START || stage == EDGE, stage == SELECTED,
                         stage == BACK || stage == OPEN);
    cairo_paint(cr);
    painted = 1;
    return 1;
}

static void activate(GtkWidget *item, GtkWidget *window)
{
    (void)item;
    if (stage != OPEN) exit(12);
    stage = SELECTED;
    painted = 0;
    gtk_widget_queue_draw(window);
}

static void dismissed(GtkWidget *menu, GtkWidget *window)
{
    (void)menu;
    if (stage != EDGE) exit(15);
    stage = BACK;
    painted = 0;
    gtk_widget_queue_draw(window);
}

static int press(GtkWidget *window, GdkEvent *event, void *unused)
{
    (void)unused;
    unsigned button;
    if ((stage != START && stage != BACK) || !painted ||
        !gdk_event_get_button(event, &button) || button != 3)
        exit(11);
    stage = stage == START ? EDGE : OPEN;
    GtkWidget *menu = gtk_menu_new();
    GtkWidget *item = gtk_menu_item_new_with_label("Apply");
    gtk_widget_set_size_request(item, 132, 48);
    g_signal_connect_data(item, "activate", (Callback)activate, window, 0, 0);
    if (stage == EDGE)
        g_signal_connect_data(menu, "deactivate", (Callback)dismissed, window, 0, 0);
    gtk_menu_shell_append(menu, item);
    gtk_widget_show(item);
    gtk_menu_attach_to_widget(menu, window, 0);
    gtk_menu_popup_at_pointer(menu, event);
    return 1;
}

static int close_window(GtkWidget *window, GdkEvent *event, void *unused)
{
    (void)event;
    (void)unused;
    if (!painted || stage != SELECTED) exit(13);
    stage = FINISHED;
    gtk_widget_destroy(window);
    gdk_display_flush(gdk_display_get_default());
    gtk_main_quit();
    return 1;
}

int main(int argc, char **argv)
{
    gtk_init(&argc, &argv);
    GtkWidget *window = gtk_window_new(0);
    gtk_window_set_title(window, "GTK Menu");
    gtk_window_set_decorated(window, 0);
    gtk_window_set_resizable(window, 0);
    gtk_widget_set_size_request(window, 480, 300);
    gtk_widget_set_app_paintable(window, 1);
    gtk_widget_add_events(window, (1 << 8) | (1 << 9)); /* button press/release */
    g_signal_connect_data(window, "draw", (Callback)draw, 0, 0, 0);
    g_signal_connect_data(window, "button-press-event", (Callback)press, 0, 0, 0);
    g_signal_connect_data(window, "delete-event", (Callback)close_window, 0, 0, 0);
    gtk_widget_show(window);
    gtk_main();
    return stage == FINISHED ? 0 : 14;
}
