/**
 * The command palette over a stream: a search field over the stream actions that have a keyboard shortcut, run with a
 * tap, A, Select or Enter (nightjar-policy's {@code palette}: ranking and the recent list, through
 * {@link StreamMenuModel}). Its rows are the stream hotkeys and, under Send to the PC, the built-in chords and the
 * user's saved shortcuts; each row has its icon, its name, a short state where there is one, and its keys as caps
 * while a physical keyboard is attached. With no query the last ones run come first, under Recent.
 *
 * <p>It stands on the Control Center's glass and frame ({@link ControlCenterSurface}, {@link ControlCenterFrame}): a
 * sheet from the bottom on an upright phone, dragged down to close, and a centred panel everywhere else. B, Esc and
 * Back close it and the stream gets its input back. On a TV the soft keyboard does not open by itself: the focus starts
 * on the first row and the field takes it when the user moves up to it or types. {@link Results} draws the same rows into
 * the Control Center's page for the palette's In the Control Center style ({@link StreamMenu#setPaletteSearch}).
 */
package com.limelight.ui;

import android.app.Activity;
import android.app.Dialog;
import android.content.Context;
import android.content.SharedPreferences;
import android.content.res.Resources;
import android.text.Editable;
import android.text.InputType;
import android.text.TextWatcher;
import android.view.Gravity;
import android.view.KeyEvent;
import android.view.View;
import android.view.ViewGroup;
import android.view.Window;
import android.view.WindowManager;
import android.view.inputmethod.EditorInfo;
import android.widget.EditText;
import android.widget.ImageView;
import android.widget.LinearLayout;
import android.widget.TextView;

import androidx.appcompat.content.res.AppCompatResources;
import androidx.core.view.ViewCompat;
import androidx.core.view.WindowCompat;
import androidx.core.widget.NestedScrollView;

import com.google.android.material.color.MaterialColors;
import com.limelight.LimeLog;
import com.limelight.R;
import com.limelight.binding.input.KeyboardShortcuts;

import java.util.ArrayList;
import java.util.List;
import java.util.Locale;
import java.util.function.Consumer;
import java.util.function.Predicate;

public final class CommandPalette extends Dialog implements ControlCenterFrame.Listener {
    /** The palette's widest, as a centred panel. */
    private static final int MAX_WIDTH_DP = 560;

    /** One action the palette lists. */
    public static final class Entry {
        /** Stable, for the recent list: a stream hotkey's id, {@code builtin:<id>} or {@code shortcut:<id>}. */
        public final String id;
        /** Under Send to the PC rather than Stream. */
        public final boolean pc;
        public final int icon;
        public final String label;
        /** Other words it is found by, not shown. */
        public final String keywords;
        /** A short state (On, Off, Captured); null for none. */
        public final String state;
        /** Its keys as each cap reads; null without a chord. */
        public final String[] caps;
        /** What it does; it runs once the palette has closed. */
        public final Runnable run;

        public Entry(String id, boolean pc, int icon, String label, String keywords, String state, String[] caps, Runnable run) {
            this.id = id;
            this.pc = pc;
            this.icon = icon;
            this.label = label;
            this.keywords = keywords == null ? "" : keywords;
            this.state = state;
            this.caps = caps;
            this.run = run;
        }
    }

    /**
     * The Send to the PC rows: the user's saved shortcuts, then the built-ins not saved under a name of their own, as the
     * Control Center's shortcuts page lists them; {@code send} presses the keys on the PC.
     */
    public static List<Entry> pcEntries(Context context, List<KeyboardShortcuts.Shortcut> saved, Consumer<int[]> send) {
        List<Entry> list = new ArrayList<>();
        List<String[]> keys = new ArrayList<>();
        for (KeyboardShortcuts.Shortcut shortcut : saved) {
            int[] chord = shortcut.keys();
            keys.add(StreamMenuShortcutsPage.names(chord));
            String text = StreamMenuShortcutsPage.chordText(chord);
            list.add(new Entry("shortcut:" + shortcut.id, true, R.drawable.ic_keyboard, shortcut.name, text,
                    null, text.split(" \\+ "), () -> send.accept(chord)));
        }
        try {
            for (StreamMenuModel.BuiltIn builtIn : StreamMenuModel.builtIns(keys)) {
                int[] chord = KeyboardShortcuts.parseChord(String.join("+", builtIn.keys));
                list.add(new Entry("builtin:" + builtIn.id, true, R.drawable.ic_keyboard,
                        context.getString(StreamMenuCatalog.builtInLabel(builtIn.id)), builtIn.label, null,
                        builtIn.label.split(" \\+ "), () -> send.accept(chord)));
            }
        } catch (StreamMenuModel.Refused | IllegalArgumentException e) {
            LimeLog.warning("Command palette: no built-in shortcuts: " + e.getMessage());
        }
        return list;
    }

    /** A physical keyboard is attached: the rows show their keys. */
    public static boolean keyboardAttached() {
        return StreamMenuHint.hasKeyboard();
    }

    /**
     * The palette's rows for a query, drawn into a column: under Recent (no query only), Stream and Send to the PC, or a
     * line saying nothing matches. Running one remembers it, then hands it to {@code run}, which closes what shows it.
     */
    static final class Results {
        private static final String PREFS = "command_palette", KEY_RECENT = "recent";
        private final Context context;
        private final List<Entry> entries;
        private final boolean caps, television;
        private final Consumer<Entry> run;
        private final SharedPreferences store;
        private final int spacing;
        private View first;
        private Entry best;

        Results(Context context, List<Entry> entries, boolean caps, Consumer<Entry> run) {
            this.context = context;
            this.entries = new ArrayList<>(entries);
            this.caps = caps;
            this.run = run;
            television = ControlCenterCards.television(context);
            store = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE);
            spacing = Math.round(8 * context.getResources().getDisplayMetrics().density);
        }

        /** The first row shown, for the focus; null when nothing matches. */
        View first() {
            return first;
        }

        /** Runs the best match, as Enter in the field does. */
        void runBest() {
            if (best != null) choose(best);
        }

        private List<String> recent() {
            String saved = store.getString(KEY_RECENT, "");
            List<String> list = new ArrayList<>();
            for (String id : saved.split("\n")) if (!id.isEmpty()) list.add(id);
            return list;
        }

        private int[] rank(String query, List<String> recent) {
            List<String> ids = new ArrayList<>(), labels = new ArrayList<>(), keywords = new ArrayList<>();
            for (Entry entry : entries) {
                ids.add(entry.id);
                labels.add(entry.label);
                keywords.add(entry.keywords);
            }
            try {
                return StreamMenuModel.paletteRank(query, ids, labels, keywords, recent);
            } catch (StreamMenuModel.Refused e) {
                // Without the model the palette still finds: every row whose words hold the query, in order.
                LimeLog.warning("Command palette: the model failed: " + e.getMessage());
                String q = query.toLowerCase(Locale.ROOT);
                List<Integer> found = new ArrayList<>();
                for (int i = 0; i < entries.size(); i++) {
                    Entry entry = entries.get(i);
                    if ((entry.label + " " + entry.keywords).toLowerCase(Locale.ROOT).contains(q)) found.add(i);
                }
                int[] order = new int[found.size()];
                for (int i = 0; i < order.length; i++) order[i] = found.get(i);
                return order;
            }
        }

        void show(LinearLayout into, String query) {
            into.removeAllViews();
            first = null;
            best = null;
            String q = query.trim();
            List<String> recent = recent();
            int[] order = rank(q, recent);
            if (order.length == 0) {
                TextView empty = ActionSheetRows.addNote(context, into, context.getString(R.string.palette_empty, q), false, spacing);
                empty.setPadding(spacing * 2, spacing * 2, spacing * 2, spacing * 2);
                return;
            }
            List<Entry> recentShown = new ArrayList<>();
            if (q.isEmpty()) {
                for (String id : recent) {
                    for (Entry entry : entries) if (entry.id.equals(id) && !recentShown.contains(entry)) recentShown.add(entry);
                }
                group(into, R.string.palette_group_recent, recentShown);
            }
            List<Entry> stream = new ArrayList<>(), pc = new ArrayList<>();
            for (int index : order) {
                Entry entry = entries.get(index);
                if (recentShown.contains(entry)) continue;
                (entry.pc ? pc : stream).add(entry);
            }
            group(into, R.string.palette_group_stream, stream);
            group(into, R.string.palette_group_pc, pc);
            best = entries.get(order[0]);
        }

        private void group(LinearLayout into, int title, List<Entry> list) {
            if (list.isEmpty()) return;
            into.addView(ActionSheetRows.sectionHeading(context, context.getText(title), spacing, !television));
            for (Entry entry : list) {
                View row = row(entry);
                into.addView(row, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT,
                        LinearLayout.LayoutParams.WRAP_CONTENT));
                if (first == null) first = row;
            }
        }

        // The icon on its flat tile, the name, its state in the quiet colour, then its keys as caps.
        private View row(Entry entry) {
            Resources res = context.getResources();
            int onSurface = MaterialColors.getColor(context, com.google.android.material.R.attr.colorOnSurface, 0);
            int quiet = MaterialColors.getColor(context, com.google.android.material.R.attr.colorOnSurfaceVariant, 0);
            LinearLayout row = new LinearLayout(context);
            row.setOrientation(LinearLayout.HORIZONTAL);
            row.setGravity(Gravity.CENTER_VERTICAL);
            row.setMinimumHeight(res.getDimensionPixelSize(R.dimen.nj_size_touch_min));
            row.setPaddingRelative(spacing, spacing / 2, spacing * 2, spacing / 2);
            row.setBackground(new GlassControlDrawable(context, GlassControlDrawable.Kind.ROW, res.getDimension(R.dimen.nj_radius_control)));
            if (television) row.setStateListAnimator(Motion.rowFocus(context));
            row.setFocusable(true);
            row.setClickable(true);

            ImageView icon = new ImageView(context);
            icon.setImageDrawable(AppCompatResources.getDrawable(context, entry.icon));
            icon.setImageTintList(android.content.res.ColorStateList.valueOf(quiet));
            icon.setBackground(new GlassControlDrawable(context, GlassControlDrawable.Kind.GROUP, res.getDimension(R.dimen.nj_radius_control)));
            int tile = spacing * 4, inset = spacing - spacing / 4;
            icon.setPadding(inset, inset, inset, inset);
            LinearLayout.LayoutParams iconParams = new LinearLayout.LayoutParams(tile, tile);
            iconParams.setMarginEnd(spacing * 3 / 2);
            row.addView(icon, iconParams);

            TextView label = new TextView(context);
            label.setText(entry.label);
            label.setTextAppearance(context, R.style.TextAppearance_Nightjar_Body);
            if (!television) label.setTextSize(android.util.TypedValue.COMPLEX_UNIT_SP, 13.5f);
            label.setTextColor(onSurface);
            label.setMaxLines(2);
            label.setEllipsize(android.text.TextUtils.TruncateAt.END);
            row.addView(label, new LinearLayout.LayoutParams(0, LinearLayout.LayoutParams.WRAP_CONTENT, 1));

            StringBuilder said = new StringBuilder(entry.label);
            if (entry.state != null) {
                TextView state = new TextView(context);
                state.setText(entry.state);
                state.setTextAppearance(context, R.style.TextAppearance_Nightjar_Caption);
                state.setTextColor(quiet);
                state.setSingleLine(true);
                LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT,
                        LinearLayout.LayoutParams.WRAP_CONTENT);
                params.setMarginStart(spacing);
                row.addView(state, params);
                said.append(", ").append(entry.state);
            }
            if (caps && entry.caps != null && entry.caps.length > 0) {
                TextView keys = new TextView(context);
                keys.setText(KeyCaps.mark(context, String.join(" ", entry.caps), entry.caps));
                keys.setTextAppearance(context, R.style.TextAppearance_Nightjar_Caption);
                keys.setTextColor(quiet);
                keys.setSingleLine(true);
                LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(LinearLayout.LayoutParams.WRAP_CONTENT,
                        LinearLayout.LayoutParams.WRAP_CONTENT);
                params.setMarginStart(spacing * 2);
                row.addView(keys, params);
                said.append(", ").append(String.join(" ", entry.caps));
            }
            row.setContentDescription(said);
            row.setOnClickListener(view -> {
                Haptics.feedback(view, Haptics.Event.CONFIRM);
                choose(entry);
            });
            return row;
        }

        private void choose(Entry entry) {
            List<String> recent = recent();
            try {
                recent = StreamMenuModel.paletteRemember(recent, entry.id);
            } catch (StreamMenuModel.Refused e) {
                LimeLog.warning("Command palette: the recent list failed: " + e.getMessage());
            }
            store.edit().putString(KEY_RECENT, String.join("\n", recent)).apply();
            run.accept(entry);
        }
    }

    private final Context context;
    private final boolean television;
    private final int spacing;
    private final LinearLayout panel, column, list;
    private final EditText field;
    private final NestedScrollView scroll;
    private final ControlCenterSurface.Glass glass;
    private final ControlCenterSurface surface;
    private final ControlCenterFrame frame;
    private final Results results;
    private final Predicate<KeyEvent> closeKey;
    private final DpadEchoFilter dpadEchoes = new DpadEchoFilter();
    private boolean sheet, swallowBack, closeKeyDown;

    /**
     * {@code entries} in the order they are listed with no query; {@code run} closes the palette and runs the chosen one
     * once the stream has its input again. {@code closeKey} says whether a key down is one that opens the palette (its
     * hotkey, Ctrl+K): pressed in it, it closes it.
     */
    public CommandPalette(Activity owner, List<Entry> entries, Consumer<Entry> run, Predicate<KeyEvent> closeKey) {
        super(AppTheme.wrapControlCenter(owner, R.style.ControlCenterWindow), R.style.ControlCenterWindow);
        this.closeKey = closeKey;
        setOwnerActivity(owner);
        context = getContext();
        AppTheme.applyOverlays(owner, context.getTheme());
        television = ControlCenterCards.television(context);
        Resources res = context.getResources();
        spacing = Math.round(8 * res.getDisplayMetrics().density);
        int edge = res.getDimensionPixelSize(R.dimen.stream_menu_edge);
        Window window = getWindow();
        window.requestFeature(Window.FEATURE_NO_TITLE);
        window.clearFlags(WindowManager.LayoutParams.FLAG_DIM_BEHIND);
        window.setLayout(ViewGroup.LayoutParams.MATCH_PARENT, ViewGroup.LayoutParams.MATCH_PARENT);
        window.setWindowAnimations(Motion.reduced(context) ? 0 : R.style.TvSheetAnimation);
        WindowCompat.setDecorFitsSystemWindows(window, false);
        window.setStatusBarColor(android.graphics.Color.TRANSPARENT);
        window.setNavigationBarColor(android.graphics.Color.TRANSPARENT);
        // A TV's keyboard covers the screen: the field opens it only when the user goes to it.
        window.setSoftInputMode(WindowManager.LayoutParams.SOFT_INPUT_ADJUST_RESIZE | (television
                ? WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_HIDDEN : WindowManager.LayoutParams.SOFT_INPUT_STATE_ALWAYS_VISIBLE));
        if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.P) {
            WindowManager.LayoutParams params = window.getAttributes();
            params.layoutInDisplayCutoutMode = android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.R
                    ? WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS
                    : WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES;
            window.setAttributes(params);
        }

        glass = new ControlCenterSurface.Glass(context);
        panel = new LinearLayout(context);
        panel.setOrientation(LinearLayout.VERTICAL);
        panel.setBackground(glass);
        panel.setClipToOutline(true);
        ViewCompat.setAccessibilityPaneTitle(panel, context.getString(R.string.palette_title));
        column = new LinearLayout(context);
        column.setOrientation(LinearLayout.VERTICAL);
        field = searchField(context);
        LinearLayout.LayoutParams fieldParams = new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT);
        fieldParams.setMargins(edge, edge, edge, spacing);
        column.addView(field, fieldParams);
        list = new LinearLayout(context);
        list.setOrientation(LinearLayout.VERTICAL);
        list.setPadding(edge - spacing, 0, edge - spacing, edge);
        list.setClipToPadding(false);
        list.setClipChildren(false);
        scroll = new ActionSheet.StillScroll(context);
        scroll.setClipToPadding(false);
        scroll.setVerticalFadingEdgeEnabled(true);
        scroll.setFadingEdgeLength(spacing * 3);
        scroll.addView(list);
        column.addView(scroll, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        results = new Results(context, entries, keyboardAttached(), run);
        results.show(list, "");
        field.addTextChangedListener(new TextWatcher() {
            @Override public void beforeTextChanged(CharSequence s, int start, int count, int after) { }
            @Override public void onTextChanged(CharSequence s, int start, int before, int count) { }
            @Override public void afterTextChanged(Editable s) {
                results.show(list, s.toString());
                scroll.scrollTo(0, 0);
            }
        });
        field.setOnEditorActionListener((view, action, event) -> {
            results.runBest();
            return true;
        });

        frame = new ControlCenterFrame(context, panel, this);
        frame.setFollowsIme(true);
        setContentView(frame);
        surface = new ControlCenterSurface(owner, panel, glass);
        View decor = owner.getWindow().getDecorView();
        float density = res.getDisplayMetrics().density;
        android.content.res.Configuration config = res.getConfiguration();
        decide(decor.getWidth() > 0 ? decor.getWidth() : Math.round(config.screenWidthDp * density),
                decor.getHeight() > 0 ? decor.getHeight() : Math.round(config.screenHeightDp * density));
        assemble();
    }

    /** The search field as the palette and the Control Center's search show it. */
    static EditText searchField(Context context) {
        Resources res = context.getResources();
        int spacing = Math.round(8 * res.getDisplayMetrics().density);
        EditText field = new EditText(context);
        field.setHint(R.string.palette_search_hint);
        field.setSingleLine(true);
        field.setInputType(InputType.TYPE_CLASS_TEXT | InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS);
        field.setImeOptions(EditorInfo.IME_ACTION_GO | EditorInfo.IME_FLAG_NO_EXTRACT_UI | EditorInfo.IME_FLAG_NO_FULLSCREEN);
        field.setTextAppearance(context, R.style.TextAppearance_Nightjar_Body);
        field.setTextColor(MaterialColors.getColor(context, com.google.android.material.R.attr.colorOnSurface, 0));
        int quiet = MaterialColors.getColor(context, com.google.android.material.R.attr.colorOnSurfaceVariant, 0);
        field.setHintTextColor(quiet);
        field.setMinHeight(res.getDimensionPixelSize(R.dimen.nj_size_touch_min));
        field.setPaddingRelative(spacing * 3 / 2, spacing, spacing * 3 / 2, spacing);
        field.setBackground(new GlassControlDrawable(context, GlassControlDrawable.Kind.CONTROL, res.getDimension(R.dimen.nj_radius_control)));
        android.graphics.drawable.Drawable lens = AppCompatResources.getDrawable(context, R.drawable.ic_glass_search);
        if (lens != null) {
            lens = lens.mutate();
            lens.setTint(quiet);
            lens.setBounds(0, 0, spacing * 5 / 2, spacing * 5 / 2);
            field.setCompoundDrawablesRelative(lens, null, null, null);
            field.setCompoundDrawablePadding(spacing);
        }
        return field;
    }

    // A sheet on an upright phone, as the Control Center's placement says; a centred panel everywhere else.
    private boolean decide(int width, int height) {
        Resources res = context.getResources();
        float density = res.getDisplayMetrics().density;
        float widthDp = width / density, heightDp = height / density;
        boolean now = !television && ControlCenterModel.SHEET.equals(
                ControlCenterModel.placement(ViewportScaler.form(res.getConfiguration(), widthDp), widthDp, heightDp));
        boolean changed = now != sheet;
        sheet = now;
        return changed;
    }

    private void assemble() {
        Resources res = context.getResources();
        panel.removeAllViews();
        float r = res.getDimension(sheet ? R.dimen.nj_radius_sheet : R.dimen.nj_radius_panel);
        float[] radii = sheet ? new float[] {r, r, r, r, 0, 0, 0, 0} : new float[] {r, r, r, r, r, r, r, r};
        glass.setRadii(radii);
        if (sheet) ActionSheetRows.addGrabber(panel, context, spacing);
        // Centred, the frame gives the panel at most the room there is: it is as tall as its rows, and the list
        // (weighted) scrolls once they fill it.
        panel.addView(column, new LinearLayout.LayoutParams(LinearLayout.LayoutParams.MATCH_PARENT, 0, 1));
        frame.place(sheet, false, television, radii, scroll);
        frame.setCentered(sheet ? 0 : Math.round(MAX_WIDTH_DP * res.getDisplayMetrics().density));
    }

    /** Opened by holding Back: that Back's release must not close it again. */
    public void swallowBackRelease() {
        swallowBack = true;
    }

    /** The search field. */
    EditText field() {
        return field;
    }

    @Override
    public void show() {
        if (isShowing()) return;
        surface.open();
        try {
            super.show();
        } catch (RuntimeException e) {
            surface.close();
            throw e;
        }
        View start = television ? results.first() : field;
        if (start == null) start = field;
        start.requestFocus();
    }

    @Override
    protected void onStop() {
        super.onStop();
        surface.close();
    }

    @Override
    public void onBackPressed() {
        Haptics.feedback(panel, Haptics.Event.BACK);
        dismiss();
    }

    @Override
    public boolean dispatchKeyEvent(KeyEvent event) {
        int key = event.getKeyCode();
        boolean down = event.getAction() == KeyEvent.ACTION_DOWN, up = event.getAction() == KeyEvent.ACTION_UP;
        if (key == KeyEvent.KEYCODE_BACK && up && swallowBack) {
            swallowBack = false;
            return true;
        }
        if (down && event.getRepeatCount() == 0 && closeKey != null && closeKey.test(event)) {
            closeKeyDown = true;
            dismiss();
            return true;
        }
        if (closeKeyDown && up) return true;
        if ((key == KeyEvent.KEYCODE_ESCAPE && event.hasNoModifiers()) || key == KeyEvent.KEYCODE_BUTTON_B) {
            if (up && !event.isCanceled()) onBackPressed();
            return true;
        }
        // Typing on a row (a TV, or after the D-pad moved down) goes to the search.
        if (down && !field.hasFocus() && key != KeyEvent.KEYCODE_SPACE && !event.isCtrlPressed() && !event.isAltPressed()
                && !event.isMetaPressed() && Character.isLetterOrDigit(event.getUnicodeChar())) {
            field.requestFocus();
        }
        return dpadEchoes.drop(event) || super.dispatchKeyEvent(event);
    }

    @Override
    public void onOutsideTap() {
        cancel();
    }

    @Override
    public void onDraggedAway() {
        if (getWindow() != null) getWindow().setWindowAnimations(0);
        cancel();
    }

    @Override
    public void onSwipe(boolean forward) {
        // One page: nothing to step to.
    }

    @Override
    public void onPanelMoved() {
        if (surface != null) surface.place();
    }

    @Override
    public void onResized(int width, int height) {
        if (!decide(width, height)) return;
        panel.post(() -> {
            View focus = getCurrentFocus();
            surface.bake();
            assemble();
            if (focus != null && focus.isAttachedToWindow()) focus.requestFocus();
        });
    }
}
