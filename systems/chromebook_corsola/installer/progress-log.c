/* GTK 2 module for Debian Installer's cdebconf progress box. */
#include <gtk/gtk.h>
#include <stdio.h>
#include <string.h>

#ifndef INSTALLER_LOG
#define INSTALLER_LOG "/var/log/syslog"
#endif

static gboolean expanded;

static gboolean group(char **fields, guint n)
{
    return g_strv_length(fields) > n && *fields[n];
}

/* Never copy arbitrary log text. Accept only known operations and fields,
 * excluding repository URLs, command lines, network and account details.
 * TillyOS maintainer scripts announce long steps as "TillyOS: <step>" in a
 * character set without '/', ':' or '@'. */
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
            "|Menu item '([a-z0-9-]+)' selected$"
            "|TillyOS: ([A-Za-z0-9][A-Za-z0-9 ,.()+_-]{0,119})$"
            "|update-initramfs: Generating /boot/initrd\\.img-([0-9][A-Za-z0-9.+_-]{0,99})$"
            "|Installing /lib/modules/[0-9][A-Za-z0-9.+_-]{0,99}/updates/dkms/([A-Za-z0-9_-]{1,64})\\.ko)",
            G_REGEX_RAW | G_REGEX_OPTIMIZE, 0, NULL);
    GMatchInfo *match;
    if (g_regex_match(events, line, 0, &match)) {
        char **fields = g_match_info_fetch_all(match);
        g_string_append_printf(out, "%s   ", fields[1]);
        if (group(fields, 2))
            g_string_append_printf(out, "%s %s", fields[2], fields[3]);
        else if (group(fields, 4))
            g_string_append(out, fields[4]);
        else if (group(fields, 5))
            g_string_append_printf(out, "%s #%s",
                !strcmp(fields[5], "Get") ? "Downloading" :
                !strcmp(fields[5], "Err") ? "Download error" : "Skipped", fields[6]);
        else if (group(fields, 7) || group(fields, 8))
            g_string_append_printf(out, "Running %s", group(fields, 7) ? fields[7] : fields[8]);
        else if (group(fields, 9))
            g_string_append(out, fields[9]);
        else if (group(fields, 10))
            g_string_append_printf(out, "Generating the initramfs for %s", fields[10]);
        else
            g_string_append_printf(out, "Installed kernel module %s", fields[11]);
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
    /* Inspect the byte just before the tail. A successful seek alone
     * doesn't mean the first line is a fragment. */
    gboolean clipped = FALSE;
    if (fseek(log, -limit - 1, SEEK_END) == 0)
        clipped = fgetc(log) != '\n';
    else
        rewind(log);
    char *data = g_malloc(limit);
    char *stop = data + fread(data, 1, limit, log);
    fclose(log);
    GString *out = g_string_new(NULL);
    char *end;
    for (char *line = data; (end = memchr(line, '\n', stop - line)); line = end + 1) {
        *end = '\0';
        if ((!clipped || line != data) && !memchr(line, '\0', end - line))
            append_event(out, line);
    }
    g_free(data);
    if (out->len)
        g_string_truncate(out, out->len - 1);
    else
        g_string_append(out, "Waiting for package or installer activity…");
    return g_string_free(out, FALSE);
}

struct activity {
    char *step;      /* latest event without its time */
    gint64 since;    /* when it first appeared, monotonic microseconds */
};

static void free_activity(gpointer data)
{
    struct activity *activity = data;
    g_free(activity->step);
    g_free(activity);
}

/* Show the latest step and how long it has been running, so a long DKMS
 * build or download is not mistaken for a hang, even with details closed. */
static void show_activity(GtkLabel *label, struct activity *activity, const char *text)
{
    const char *last = strrchr(text, '\n');
    last = last ? last + 1 : text;
    const char *step = strstr(last, "   ");
    step = step ? step + 3 : last;
    gint64 now = g_get_monotonic_time();
    if (g_strcmp0(step, activity->step)) {
        g_free(activity->step);
        activity->step = g_strdup(step);
        activity->since = now;
    }
    int seconds = (now - activity->since) / G_USEC_PER_SEC;
    char *shown = seconds < 20 ? g_strdup_printf("Latest step: %s", step) :
        seconds < 120 ? g_strdup_printf("Latest step: %s · started %d s ago", step, seconds) :
        g_strdup_printf("Latest step: %s · started %d min ago", step, seconds / 60);
    gtk_label_set_text(label, shown);
    g_free(shown);
}

static gboolean refresh(gpointer data)
{
    GtkTextView *view = GTK_TEXT_VIEW(data);
    GtkLabel *label = g_object_get_data(G_OBJECT(view), "activity");
    gboolean following = gtk_widget_get_mapped(GTK_WIDGET(view));
    if (following) {
        GtkAdjustment *scroll = gtk_text_view_get_vadjustment(view);
        following = gtk_adjustment_get_value(scroll) + gtk_adjustment_get_page_size(scroll)
            >= gtk_adjustment_get_upper(scroll) - 2; /* else reading earlier entries */
    }
    if (!following && !gtk_widget_get_mapped(GTK_WIDGET(label)))
        return TRUE;

    char *text = snapshot();
    show_activity(label, g_object_get_data(G_OBJECT(view), "steps"), text);
    if (following && g_strcmp0(text, g_object_get_data(G_OBJECT(view), "last-log"))) {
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

/* cdebconf packs the progress box without expanding it in a target box that
 * fills the window. Find that box: the first vertical box ancestor in which
 * the chain from the progress widgets is packed without expanding. */
static GtkWidget *space_box(GtkWidget *widget)
{
    for (GtkWidget *parent; (parent = gtk_widget_get_parent(widget)); widget = parent) {
        if (GTK_IS_VBOX(parent)) {
            gboolean expand;
            gtk_box_query_child_packing(GTK_BOX(parent), widget, &expand, NULL, NULL, NULL);
            if (!expand)
                return parent;
        }
    }
    return NULL;
}

/* Grow or shrink the open panel by the target box's unused height so the
 * details fill the screen down to the buttons. Converges in one step. */
static gboolean fit(gpointer data)
{
    GtkWidget *panel = data;
    g_object_set_data(G_OBJECT(panel), "fit-pending", NULL);
    /* The idle callback owns the expander, but cdebconf may already have
     * destroyed its child and the surrounding progress box. */
    GtkWidget *scroll = gtk_bin_get_child(GTK_BIN(panel));
    if (!scroll || !gtk_expander_get_expanded(GTK_EXPANDER(panel)) ||
        !gtk_widget_get_mapped(scroll))
        return FALSE;
    GtkWidget *box = gtk_widget_get_parent(panel);
    GtkWidget *space = box ? space_box(box) : NULL;
    if (!space)
        return FALSE;
    GtkRequisition wanted;
    GtkAllocation have;
    gtk_widget_size_request(space, &wanted);
    gtk_widget_get_allocation(space, &have);
    int height;
    gtk_widget_get_size_request(scroll, NULL, &height);
    int fitted = MAX(96, height + have.height - wanted.height);
    if (ABS(fitted - height) > 2)
        gtk_widget_set_size_request(scroll, -1, fitted);
    return FALSE;
}

static void queue_fit(GtkWidget *panel)
{
    if (g_object_get_data(G_OBJECT(panel), "fit-pending"))
        return;
    g_object_set_data(G_OBJECT(panel), "fit-pending", GINT_TO_POINTER(1));
    gdk_threads_add_idle_full(G_PRIORITY_DEFAULT_IDLE, fit, g_object_ref(panel), g_object_unref);
}

static void space_allocated(GtkWidget *space, GtkAllocation *allocation, gpointer panel)
{
    (void)space;
    (void)allocation;
    queue_fit(panel);
}

static void toggle(GtkExpander *panel, GParamSpec *spec, gpointer unused)
{
    (void)spec;
    (void)unused;
    expanded = gtk_expander_get_expanded(panel);
    gtk_expander_set_label(panel, expanded ? "Hide installation details" : "Show installation details");
    if (expanded)
        queue_fit(GTK_WIDGET(panel));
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
    GtkWidget *step = gtk_label_new(NULL);
    gtk_misc_set_alignment(GTK_MISC(step), 0, 0.5);
    gtk_label_set_ellipsize(GTK_LABEL(step), PANGO_ELLIPSIZE_END);
    /* The view keeps the label alive until its timer stops. */
    g_object_set_data_full(G_OBJECT(view), "activity", g_object_ref(step), g_object_unref);
    g_object_set_data_full(G_OBJECT(view), "steps", g_new0(struct activity, 1), free_activity);
    gtk_box_pack_start(GTK_BOX(box), step, FALSE, FALSE, 2);
    gtk_box_pack_start(GTK_BOX(box), panel, FALSE, TRUE, 4);
    GtkWidget *space = space_box(box);
    if (space)
        g_signal_connect_object(space, "size-allocate", G_CALLBACK(space_allocated), panel, 0);
    gtk_expander_set_expanded(GTK_EXPANDER(panel), expanded);
    toggle(GTK_EXPANDER(panel), NULL, NULL);
    g_signal_connect(panel, "notify::expanded", G_CALLBACK(toggle), NULL);
    guint timer = gdk_threads_add_timeout(1000, refresh, view);
    g_signal_connect(view, "destroy", G_CALLBACK(stop_refresh), GUINT_TO_POINTER(timer));
    gtk_widget_show_all(step);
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
