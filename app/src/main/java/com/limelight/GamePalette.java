package com.limelight;

import com.limelight.binding.input.AutomaticMouse;
import com.limelight.binding.input.KeyboardShortcuts;
import com.limelight.binding.input.StreamHotkeys;
import com.limelight.preferences.StreamHotkeysActivity;
import com.limelight.ui.CommandPalette;
import com.limelight.ui.StreamMenuModel;

import java.util.ArrayList;
import java.util.List;

/**
 * What the stream's command palette lists ({@link CommandPalette}): the stream hotkeys this stream can run, with the
 * user's chords and their state now, minus the palette itself, then the keys it can send to the PC. Each runs the code
 * its own trigger runs: a hotkey's {@link GameKeyboardInput#runStreamAction}, a shortcut's
 * {@link GameKeyboardInput#sendMenuShortcut}, once the palette has closed and the stream has its input again.
 */
final class GamePalette {
    private GamePalette() { }

    static List<CommandPalette.Entry> entries(Game game) {
        List<CommandPalette.Entry> list = new ArrayList<>();
        for (StreamMenuModel.Hotkey hotkey : game.keyboardInput.streamHotkeys()) {
            String id = hotkey.id;
            if (StreamHotkeys.PALETTE.equals(id) || !game.keyboardInput.streamActionAvailable(id)) continue;
            int label;
            try {
                label = StreamHotkeysActivity.actionLabel(id);
            } catch (IllegalArgumentException unknown) {
                // A hotkey a newer table added that this app has no words or action for.
                continue;
            }
            String[] caps = null;
            String keywords = id.replace('_', ' ');
            if (hotkey.chord != null) {
                caps = new String[hotkey.chord.caps.length];
                for (int i = 0; i < caps.length; i++) caps[i] = StreamHotkeys.capLabel(game, hotkey.chord.caps[i]);
                keywords += " " + hotkey.chord.label;
            }
            list.add(new CommandPalette.Entry(id, false, icon(id), game.getString(label), keywords, state(game, id), caps,
                    () -> game.keyboardInput.runStreamAction(id)));
        }
        if (game.conn != null && game.conn.canSendInput()) {
            list.addAll(CommandPalette.pcEntries(game, KeyboardShortcuts.load(game),
                    keys -> game.keyboardInput.sendMenuShortcut(keys)));
        }
        return list;
    }

    private static int icon(String id) {
        switch (id) {
            case StreamHotkeys.STREAM_MENU: return R.drawable.ic_menu_button;
            case StreamHotkeys.QUIT: return R.drawable.ic_stream_leave;
            case StreamHotkeys.CAPTURE: return R.drawable.ic_lock;
            case StreamHotkeys.OVERLAY: return R.drawable.ic_overlay;
            case StreamHotkeys.SEND_CLIPBOARD: return R.drawable.ic_clipboard_send;
            case StreamHotkeys.FETCH_CLIPBOARD: return R.drawable.ic_clipboard_receive;
            case StreamHotkeys.PC_KEYBOARD: return R.drawable.ic_keyboard_keys;
            case StreamHotkeys.MOUSE_MODE_LOCK: return R.drawable.ic_lock;
            default: return R.drawable.ic_mouse_pointer;
        }
    }

    // The short state a row shows: the overlay, the PC keyboard and the cursor on or off, the mouse mode in use.
    private static String state(Game game, String id) {
        switch (id) {
            case StreamHotkeys.OVERLAY: return onOff(game, game.prefConfig.enablePerfOverlay);
            case StreamHotkeys.PC_KEYBOARD: return onOff(game, game.keyboardInput.isPcKeyboardVisible());
            case StreamHotkeys.CURSOR: return onOff(game, game.cursorVisible);
            case StreamHotkeys.MOUSE_MODE: {
                if (game.trackpadPointer == null) return null;
                int mode = AutomaticMouse.mode(game.trackpadPointer.mouseDecision());
                String[] names = game.getResources().getStringArray(R.array.mouse_mode_names);
                if (mode == AutomaticMouse.MODE_RELATIVE) return names[0];
                if (mode == AutomaticMouse.MODE_ABSOLUTE) return names[1];
                return null;
            }
            default: return null;
        }
    }

    private static String onOff(Game game, boolean on) {
        return game.getString(on ? R.string.native_on : R.string.native_off);
    }
}
