/* Exercise the actual GTK module loader and cdebconf's progress layout. */
#include <gtk/gtk.h>
#include <string.h>

static void pump(int milliseconds)
{
    gint64 until = g_get_monotonic_time() + milliseconds * 1000;
    while (g_get_monotonic_time() < until) {
        while (gtk_events_pending())
            gtk_main_iteration();
        g_usleep(1000);
    }
}

int main(int argc, char **argv)
{
    gtk_init(&argc, &argv);
    for (int stage = 0; stage < 2; stage++) {
        /* window > outer box > expanding target box > centred progress box */
        GtkWidget *window = gtk_window_new(GTK_WINDOW_TOPLEVEL);
        gtk_window_set_default_size(GTK_WINDOW(window), 800, 600);
        GtkWidget *outer = gtk_vbox_new(FALSE, 0);
        GtkWidget *target = gtk_vbox_new(FALSE, 0);
        GtkWidget *centre = gtk_hbox_new(FALSE, 0);
        GtkWidget *column = gtk_vbox_new(FALSE, 0);
        GtkWidget *box = gtk_vbox_new(FALSE, 0);
        GtkWidget *label = gtk_entry_new();
        gtk_editable_set_editable(GTK_EDITABLE(label), FALSE);
        gtk_container_add(GTK_CONTAINER(window), outer);
        gtk_box_pack_start(GTK_BOX(outer), target, TRUE, TRUE, 6);
        gtk_box_pack_start(GTK_BOX(outer), gtk_button_new_with_label("Continue"), FALSE, FALSE, 6);
        gtk_box_pack_start(GTK_BOX(target), centre, FALSE, FALSE, 6);
        gtk_box_pack_start(GTK_BOX(centre), column, TRUE, TRUE, 12);
        gtk_box_pack_start(GTK_BOX(column), box, TRUE, TRUE, 0);
        gtk_box_pack_start(GTK_BOX(box), gtk_progress_bar_new(), FALSE, FALSE, 0);
        gtk_box_pack_start(GTK_BOX(box), label, FALSE, FALSE, 0);
        gtk_widget_show_all(window);
        pump(100);
        GList *children = gtk_container_get_children(GTK_CONTAINER(box));
        g_assert_cmpuint(g_list_length(children), ==, 4);
        GtkExpander *panel = GTK_EXPANDER(g_list_last(children)->data);
        GtkLabel *activity = GTK_LABEL(g_list_nth_data(children, 2));
        g_list_free(children);
        g_assert_cmpint(gtk_expander_get_expanded(panel), ==, stage);
        gtk_expander_set_expanded(panel, TRUE);
        GtkWidget *scroll = gtk_bin_get_child(GTK_BIN(panel));
        GtkTextView *view = GTK_TEXT_VIEW(gtk_bin_get_child(GTK_BIN(scroll)));
        GtkTextBuffer *buffer = gtk_text_view_get_buffer(view);
        g_assert(!gtk_text_view_get_editable(view));
        pump(200);
        /* The open panel takes the target box's spare height, down to the buttons. */
        GtkRequisition wanted;
        GtkAllocation have, details;
        gtk_widget_size_request(target, &wanted);
        gtk_widget_get_allocation(target, &have);
        gtk_widget_get_allocation(scroll, &details);
        g_assert_cmpint(details.height, >, 300);
        g_assert_cmpint(ABS(have.height - wanted.height), <=, 2);
        g_file_set_contents("syslog",
            "Dec 17 07:42:01 in-target: Setting up chrome:arm64 (123) ...\n"
            "Dec 17 07:42:02 in-target: Get:2 https://private.example/secret\n"
            "Dec 17 07:42:03 netcfg: secret\n"
            "Dec 17 07:42:04 in-target: Unpacking secret@host\n"
            "Dec 17 07:42:05 in-target: Unpacking incomplete", -1, NULL);
        pump(1150);
        char *text;
        g_object_get(buffer, "text", &text, NULL);
        g_assert_cmpstr(text, ==, "07:42:01   Setting up chrome\n07:42:02   Downloading #2");
        g_free(text);
        g_assert_cmpstr(gtk_label_get_text(activity), ==, "Latest step: Downloading #2");
        g_file_set_contents("syslog",
            "Dec 17 07:42:06 in-target: Fetched 142 MB in 5min 18s (300 kB/s)\n"
            "Dec 17 07:42:07 in-target: TillyOS: see https://private.example/secret\n"
            "Dec 17 07:42:07 in-target: TillyOS: mail user@example\n"
            "Dec 17 07:42:08 in-target: Installing /lib/modules/7.3.4+deb13-arm64/updates/dkms/ite-it6505.ko.xz\n"
            "Dec 17 07:42:09 in-target: update-initramfs: Generating /boot/initrd.img-7.3.4+deb13-arm64\n"
            "Dec 17 07:42:10 in-target: TillyOS: Building kernel fix 2 of 5 (tillyos-it6505), this can take a few minutes\n",
            -1, NULL);
        pump(1150);
        g_object_get(buffer, "text", &text, NULL);
        g_assert_cmpstr(text, ==, "07:42:06   Fetched 142 MB in 5min 18s\n"
            "07:42:08   Installed kernel module ite-it6505\n"
            "07:42:09   Generating the initramfs for 7.3.4+deb13-arm64\n"
            "07:42:10   Building kernel fix 2 of 5 (tillyos-it6505), this can take a few minutes");
        g_free(text);
        g_assert_cmpstr(gtk_label_get_text(activity), ==,
            "Latest step: Building kernel fix 2 of 5 (tillyos-it6505), this can take a few minutes");
        /* A complete event can start exactly at the 64 KiB boundary. A
         * broken binary line must not hide a later, complete event. */
        GString *tail = g_string_new("Dec 17 08:00:01 in-target: Unpacking geany\n");
        g_string_append_len(tail, "bad\0record\n", 11);
        g_string_append(tail, "Dec 17 08:00:02 in-target: Configuring xfce4\n");
        while (tail->len < 65536)
            g_string_append_c(tail, 'x');
        if (stage)
            g_string_prepend(tail, "older record\n");
        g_assert(g_file_set_contents("syslog", tail->str, tail->len, NULL));
        pump(1150);
        g_object_get(buffer, "text", &text, NULL);
        g_assert_cmpstr(text, ==, "08:00:01   Unpacking geany\n08:00:02   Configuring xfce4");
        g_free(text);
        /* The same bytes preceded by a non-newline are a fragment. */
        if (stage)
            g_string_erase(tail, 0, strlen("older record\n"));
        g_string_prepend_c(tail, 'x');
        g_assert(g_file_set_contents("syslog", tail->str, tail->len, NULL));
        g_string_free(tail, TRUE);
        pump(1150);
        g_object_get(buffer, "text", &text, NULL);
        g_assert_cmpstr(text, ==, "08:00:02   Configuring xfce4");
        g_free(text);
        /* cdebconf can finish the stage before a queued resize runs. */
        gtk_expander_set_expanded(panel, FALSE);
        gtk_expander_set_expanded(panel, TRUE);
        gtk_widget_destroy(window);
    }
    pump(1050); /* No timer should still reference either destroyed view. */
    return 0;
}
