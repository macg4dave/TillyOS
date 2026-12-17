/* GTK 2 module for Debian Installer's cdebconf progress box. */
#include <gtk/gtk.h>
#include <stdio.h>
#include <string.h>

#ifndef INSTALLER_LOG
#define INSTALLER_LOG "/var/log/syslog"
#endif

static gboolean expanded;

/* Never copy arbitrary log text. Accept only known operations and fields,
 * excluding repository URLs, command lines, network and account details. */
static void append_event(GString *out, const char *line)
{
    static GRegex *events;
    if (!events)
        events = g_regex_new(
            "^[A-Z][a-z]{2} [ 0-9][0-9] ([0-9]{2}:[0-9]{2}:[0-9]{2}) "
            "(?:in-target|debootstrap|base-installer|finish-install|main-menu|pkgsel)"
            "(?:\\[[0-9]+\\])?: (?:info: |INFO: |I: )?"
            "(?:(Setting up|Unpacking|Configuring|Extracting|Retrieving|Validating|Processing triggers for) "
            "([a-z0-9][a-z0-9+.-]{1,99})(?=[: (\\r]|$)"
            "|(Fetched [0-9.,]+ [kMGT]?B(?: in (?:[0-9]+(?:h|min) )*[0-9]+s)?)"
            "|(Get|Err|Ign):([0-9]+) "
            "|Running /usr/lib/(?:finish-install|post-base-installer)\\.d/([a-zA-Z0-9.-]+)$"
            "|Menu item '([a-z0-9-]+)' selected$)",
            G_REGEX_RAW | G_REGEX_OPTIMIZE, 0, NULL);
    GMatchInfo *match;
    if (g_regex_match(events, line, 0, &match)) {
        char **fields = g_match_info_fetch_all(match);
        g_string_append_printf(out, "%s   ", fields[1]);
        if (*fields[2])
            g_string_append_printf(out, "%s %s", fields[2], fields[3]);
        else if (*fields[4])
            g_string_append(out, fields[4]);
        else if (*fields[5])
            g_string_append_printf(out, "%s #%s",
                !strcmp(fields[5], "Get") ? "Downloading" :
                !strcmp(fields[5], "Err") ? "Download error" : "Skipped", fields[6]);
        else
            g_string_append_printf(out, "Running %s", *fields[7] ? fields[7] : fields[8]);
        g_string_append_c(out, '\n');
        g_strfreev(fields);
    }
    g_match_info_free(match);
}

/* A bounded tail also handles a replaced or truncated syslog. Ignore partial
 * lines at both ends. Never open a pipe to a shell or write a second log. */
static char *snapshot(void)
{
    FILE *log = fopen(INSTALLER_LOG, "re");
    if (!log)
        return g_strdup("Waiting for the installer log…");
    const long limit = 65536;
    gboolean clipped = fseek(log, -limit, SEEK_END) == 0;
    if (!clipped)
        rewind(log);
    char *data = g_malloc(limit + 1);
    data[fread(data, 1, limit, log)] = '\0';
    fclose(log);
    GString *out = g_string_new(NULL);
    char *end;
    for (char *line = data; (end = strchr(line, '\n')); line = end + 1) {
        *end = '\0';
        if (!clipped || line != data)
            append_event(out, line);
    }
    g_free(data);
    if (out->len)
        g_string_truncate(out, out->len - 1);
    else
        g_string_append(out, "Waiting for package or installer activity…");
    return g_string_free(out, FALSE);
}

static gboolean refresh(gpointer data)
{
    GtkTextView *view = GTK_TEXT_VIEW(data);
    if (!gtk_widget_get_mapped(GTK_WIDGET(view)))
        return TRUE;
    GtkAdjustment *scroll = gtk_text_view_get_vadjustment(view);
    if (gtk_adjustment_get_value(scroll) + gtk_adjustment_get_page_size(scroll)
        < gtk_adjustment_get_upper(scroll) - 2)
        return TRUE; /* Reading earlier entries. Resume at the bottom. */

    char *text = snapshot();
    if (g_strcmp0(text, g_object_get_data(G_OBJECT(view), "last-log"))) {
        g_object_set_data_full(G_OBJECT(view), "last-log", text, g_free);
        GtkTextBuffer *buffer = gtk_text_view_get_buffer(view);
        gtk_text_buffer_set_text(buffer, text, -1);
        GtkTextIter end;
        gtk_text_buffer_get_end_iter(buffer, &end);
        gtk_text_buffer_place_cursor(buffer, &end);
        gtk_text_view_scroll_to_mark(view, gtk_text_buffer_get_insert(buffer), 0, FALSE, 0, 0);
    } else {
        g_free(text);
    }
    return TRUE;
}

static void stop_refresh(GtkWidget *widget, gpointer id)
{
    (void)widget;
    g_source_remove(GPOINTER_TO_UINT(id));
}

static void toggle(GtkExpander *panel, GParamSpec *spec, gpointer unused)
{
    (void)spec;
    (void)unused;
    expanded = gtk_expander_get_expanded(panel);
    gtk_expander_set_label(panel, expanded ? "Hide installation details" : "Show installation details");
}

static gboolean attach_panel(gpointer data)
{
    GtkWidget *bar = data;
    GtkWidget *box = gtk_widget_get_parent(bar);
    if (!GTK_IS_VBOX(box))
        return FALSE;
    /* cdebconf 0.280 progress.c packs a bar and a read-only entry. Leave
     * other screens alone, including a box already enhanced on a prior map. */
    GList *children = gtk_container_get_children(GTK_CONTAINER(box));
    GtkWidget *label = g_list_nth_data(children, 1);
    gboolean match = g_list_length(children) == 2 && children->data == bar &&
        GTK_IS_ENTRY(label) && !gtk_editable_get_editable(GTK_EDITABLE(label));
    g_list_free(children);
    if (!match)
        return FALSE;

    GtkWidget *panel = gtk_expander_new(NULL);
    GtkWidget *scroll = gtk_scrolled_window_new(NULL, NULL);
    GtkWidget *view = gtk_text_view_new();
    gtk_text_view_set_editable(GTK_TEXT_VIEW(view), FALSE);
    gtk_text_view_set_cursor_visible(GTK_TEXT_VIEW(view), FALSE);
    gtk_text_view_set_left_margin(GTK_TEXT_VIEW(view), 8);
    gtk_text_view_set_wrap_mode(GTK_TEXT_VIEW(view), GTK_WRAP_CHAR);
    PangoFontDescription *font = pango_font_description_from_string("Monospace 10");
    gtk_widget_modify_font(view, font);
    pango_font_description_free(font);
    GdkColor bg = {0, 0x1717, 0x1c1c, 0x2424}, fg = {0, 0xeaea, 0xeeee, 0xf5f5};
    gtk_widget_modify_base(view, GTK_STATE_NORMAL, &bg);
    gtk_widget_modify_text(view, GTK_STATE_NORMAL, &fg);
    gtk_scrolled_window_set_policy(GTK_SCROLLED_WINDOW(scroll), GTK_POLICY_NEVER, GTK_POLICY_AUTOMATIC);
    gtk_widget_set_size_request(scroll, -1, MIN(180, gdk_screen_height() / 4));
    gtk_container_add(GTK_CONTAINER(scroll), view);
    gtk_container_add(GTK_CONTAINER(panel), scroll);
    gtk_box_pack_start(GTK_BOX(box), panel, FALSE, TRUE, 4);
    gtk_expander_set_expanded(GTK_EXPANDER(panel), expanded);
    toggle(GTK_EXPANDER(panel), NULL, NULL);
    g_signal_connect(panel, "notify::expanded", G_CALLBACK(toggle), NULL);
    guint timer = gdk_threads_add_timeout(1000, refresh, view);
    g_signal_connect(view, "destroy", G_CALLBACK(stop_refresh), GUINT_TO_POINTER(timer));
    gtk_widget_show_all(panel);
    return FALSE;
}

static gboolean on_map(GSignalInvocationHint *hint, guint count, const GValue *args, gpointer data)
{
    (void)hint;
    (void)count;
    (void)data;
    GtkWidget *widget = g_value_get_object(args);
    if (GTK_IS_PROGRESS_BAR(widget))
        gdk_threads_add_idle_full(G_PRIORITY_DEFAULT_IDLE, attach_panel,
                                  g_object_ref(widget), g_object_unref);
    return TRUE;
}

G_MODULE_EXPORT void gtk_module_init(gint *argc, gchar ***argv)
{
    (void)argc;
    (void)argv;
    gpointer widget_class = g_type_class_ref(GTK_TYPE_WIDGET);
    g_signal_add_emission_hook(g_signal_lookup("map", GTK_TYPE_WIDGET), 0, on_map, NULL, NULL);
    g_type_class_unref(widget_class);
}
