use crate::charset::Charsets;
use crate::colors::ColorStack;
use crate::event::Event;
use crate::modes::{Modes, Mouse};
use crate::prompt::Prompts;
use crate::resize::PromptRedraw;
use crate::screen::{Pen, Protection};
use crate::terminal::{CursorStyle, Margins, PromptClick, Terminal};

impl Terminal {
    /// RIS: back to the power-on state, keeping the scrollback.
    pub(crate) fn full_reset(&mut self) {
        self.reset(false);
        self.color_stack = ColorStack::default();
        self.working_directory = None;
    }

    /// DECSTR.
    pub(crate) fn soft_reset(&mut self) {
        self.reset(true);
    }

    fn reset(&mut self, soft: bool) {
        if self.synchronized {
            self.synchronized = false;
            self.events.push(Event::SynchronizedOutput(false));
        }
        self.modes.remove(
            Modes::MOUSE_SHIFT_CAPTURE
                | Modes::COLOR_SCHEME_REPORTS
                | Modes::RESIZE_REPORTS
                | Modes::VISIBILITY_REPORTS
                | Modes::PASTE_EVENTS
                | Modes::FOCUS_EVENTS
                | Modes::LEFT_RIGHT_MARGINS
                | Modes::GRAPHEME_CLUSTERS
                | Modes::ORIGIN
                | Modes::INSERT
                | Modes::KEYBOARD_LOCKED
                | Modes::REVERSE_WRAP
                | Modes::REVERSE_WRAP_EXTENDED,
        );
        self.modes.insert(Modes::WRAP | Modes::CURSOR_VISIBLE);
        self.modify_other_keys = 0;
        self.checksum = self.default_checksum;
        if soft {
            self.modes.remove(Modes::CURSOR_KEYS | Modes::APP_KEYPAD);
        } else {
            self.switch_screen(false);
            self.graphics.kitty.clear();
            if self.modes.contains(Modes::COLUMNS_132 | Modes::ALLOW_132) {
                self.set_columns_mode(false);
            }
            self.modes = Modes::default();
            self.mouse = Mouse::default();
            self.saved_modes.clear();
            self.prompt_redraw = PromptRedraw::All;
            self.prompt_click = PromptClick::None;
            self.prompt_input_to_eol = false;
            self.last_printed = None;
            self.reset_tabs();
        }
        let (lines, columns) = (self.lines(), self.columns());
        self.margins = Margins { top: 0, bottom: lines - 1, left: 0, right: columns - 1 };
        for index in 0..2 {
            let screen = &mut self.screens[index];
            screen.charsets = Charsets::default();
            screen.keyboard_flags = vec![0];
            screen.pointer_shapes.clear();
            screen.protection = Protection::Off;
            let link = screen.cursor.pen.link.take();
            screen.cursor.pen = Pen { link: if soft { link } else { None }, ..Pen::default() };
            screen.cursor.pen.update_extra(&mut self.extras);
            if !soft {
                screen.selection = None;
                screen.erase_rows(0..lines, false);
                screen.cursor.x = 0;
                screen.cursor.y = 0;
                screen.cursor.pending_wrap = false;
                screen.prompts = Prompts::default();
                screen.placements.clear();
            }
            screen.save_cursor(false);
            if let Some(saved) = &mut screen.saved {
                saved.x = 0;
                saved.y = 0;
                saved.pending_wrap = false;
            }
        }
        self.cursor_style = CursorStyle::default();
        self.colors.reset_all();
    }

    /// DECCOLM: switches between 80 and 132 columns, clearing the screen.
    pub(crate) fn set_columns_mode(&mut self, wide: bool) {
        self.modes.set(Modes::COLUMNS_132, wide);
        let lines = self.lines();
        self.resize_screens(lines, if wide { 132 } else { 80 }, false);
        let lines = self.lines();
        self.screen_mut().erase_rows(0..lines, false);
        self.margins = Margins { top: 0, bottom: lines - 1, left: 0, right: self.columns() - 1 };
        self.set_cursor(1, 1);
    }
}
