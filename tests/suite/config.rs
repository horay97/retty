use std::path::Path;

use retty_config::{
    BundledFont, CursorShape, DateFormat, Error, FONTS, FontSource, Profile, Rasterization, Scheme,
    ScrollbarVisibility, Settings, Store,
};
use retty_model::Action;
use retty_terminal::{ColorSlot, Rgb};

use crate::fixtures::TempDir;
use crate::support::Suite;

fn close(value: f32, expected: f32) -> bool {
    (value - expected).abs() < 1e-4
}

pub fn register(suite: &mut Suite) {
    suite.area("config", |suite| {
        suite.test("builtin-profiles", || {
            let names: Vec<_> = Profile::builtins().map(|(name, _)| name).collect();
            assert_eq!(names.len(), 17);
            assert_eq!(names[0], "Amber");
            assert_eq!(names[16], "Simple");
            let amber = Profile::builtin("amber").unwrap();
            assert_eq!(amber.colors.font, Rgb::new(0xff, 0x81, 0x00));
            assert_eq!((amber.font.name.as_str(), amber.font.source), ("TERMINESS_SCALED", FontSource::Bundled));
            assert_eq!(amber.font.rasterization, Rasterization::None);
            assert_eq!((amber.screen.frame_shininess, amber.screen.curvature), (30, 20));
            assert!(amber.custom_colors(), "no scheme, so tinted grey levels");
            let simple = Profile::builtin("Simple").unwrap();
            assert_eq!(
                (simple.font.rasterization, simple.font.name.as_str()),
                (Rasterization::Modern, "JETBRAINS_MONO")
            );
        });

        suite.test("builtin-fonts-suit-their-rasterization", || {
            for (name, profile) in Profile::builtins() {
                let font = BundledFont::find(&profile.font.name).unwrap_or_else(|| panic!("{name}"));
                assert_eq!(BundledFont::for_profile(&profile.font.name, profile.font.rasterization), font, "{name}");
            }
            let modern = BundledFont::for_profile("TERMINESS_SCALED", Rasterization::Modern);
            assert_eq!(modern.name, "TERMINESS");
        });

        suite.test("bundled-font-files-exist", || {
            let fonts = Path::new(env!("CARGO_MANIFEST_DIR")).join("../assets/fonts");
            for font in FONTS {
                assert!(fonts.join(font.path).is_file(), "{}", font.path);
                if let Some(fallback) = font.fallback {
                    assert!(BundledFont::find(fallback).is_some(), "{fallback}");
                }
            }
        });

        suite.test("font-resolution", || {
            let jetbrains = BundledFont::find("JETBRAINS_MONO").unwrap();
            let resolved = jetbrains.resolve(24, 100, 10, jetbrains.base_width);
            assert_eq!((resolved.pixel_size, resolved.line_spacing, resolved.screen_scaling), (24.0, 2.0, 1.0));
            let terminess = BundledFont::find("TERMINESS_SCALED").unwrap();
            let resolved = terminess.resolve(24, 125, 10, 0.8);
            assert_eq!((resolved.pixel_size, resolved.line_spacing, resolved.screen_scaling), (12.0, 1.0, 2.0));
            assert!(close(resolved.font_width, 1.0) && resolved.low_resolution);
            let pet = BundledFont::find("COMMODORE_PET_SCALED").unwrap();
            assert!(close(pet.resolve(24, 100, 10, 0.5).screen_scaling, 26.0 / 9.0));
            assert!(close(pet.measured_width(8.0, 8.0), 0.5));
            assert!(close(pet.measured_width(0.0, 8.0), 0.5));
            assert!(close(pet.measured_width(40.0, 4.0), 2.0));
        });

        suite.test("font-size-in-pixels", || {
            let mut settings = Settings::default();
            assert_eq!(settings.font_size, 16);
            for size in Settings::FONT_SIZE {
                settings.font_size = size;
                let (saved, problems) = Settings::parse(&settings.to_toml());
                assert!(problems.is_empty(), "{problems:?}");
                assert_eq!(saved.font_size, size);
                let font = BundledFont::SYSTEM.resolve(saved.font_size, 100, 0, 1.0);
                assert_eq!(font.pixel_size, f32::from(size));
            }
            for text in ["font-size = 5", "font-size = 61", "font-size = 12.5", "font-scaling = 1.5"] {
                let (settings, problems) = Settings::parse(text);
                assert_eq!(settings.font_size, 16);
                assert_eq!(problems.len(), 1, "{text}");
            }
        });

        suite.test("profile-units", || {
            let amber = Profile::builtin("Amber").unwrap();
            assert_eq!((amber.screen.margin, amber.screen.radius), (13, 16));
            assert!(close(amber.margin_pixels(), 13.0 + (1.0 - std::f32::consts::FRAC_1_SQRT_2) * 16.0));
            assert_eq!(Profile::builtin("Simple").unwrap().margin_pixels(), 0.0);
            let text =
                "[font]\nwidth = 150\nline-spacing = 0\n[screen]\nmargin = 40\nradius = 120\n[effects]\nbloom = 100";
            let (profile, problems) = Profile::parse(text).unwrap();
            assert!(problems.is_empty(), "{problems:?}");
            assert_eq!((profile.font.width, profile.font.line_spacing), (150, 0));
            assert_eq!((profile.screen.margin, profile.screen.radius, profile.effects.bloom), (40, 120, 100));
            let bad =
                "[font]\nwidth = 49\nline-spacing = 101\n[screen]\nmargin = 41\nradius = 121\n[effects]\nbloom = 0.6";
            let (profile, problems) = Profile::parse(bad).unwrap();
            assert_eq!(problems.len(), 5);
            assert_eq!(profile, Profile::default());
        });

        suite.test("quality-percentages", || {
            let text = "[performance]\ntexture-quality = 25\nbloom-quality = 100\nburn-in-quality = 24\n";
            let (settings, problems) = Settings::parse(text);
            assert_eq!(problems.len(), 1);
            let perf = &settings.performance;
            assert_eq!((perf.texture_quality, perf.bloom_quality, perf.burn_in_quality), (25, 100, 50));
            assert_eq!(Settings::parse(&settings.to_toml()), (settings, Vec::new()));
        });

        suite.test("color-schemes", || {
            assert_eq!(Scheme::names().count(), 41);
            assert_eq!(Scheme::names().collect::<std::collections::HashSet<_>>().len(), 41, "unique names");
            for name in Scheme::names() {
                assert!(Scheme::bundled(name).is_some(), "{name}");
            }
            let scheme = Scheme::bundled("retty").unwrap();
            let slots: Vec<_> = scheme.slots().collect();
            assert_eq!(slots.len(), 18);
            assert!(slots.contains(&(ColorSlot::Foreground, Rgb::new(255, 255, 255))));
            assert!(slots.contains(&(ColorSlot::Indexed(1), Rgb::new(255, 43, 43))));
            assert!(slots.contains(&(ColorSlot::Indexed(8), Rgb::new(106, 106, 106))));
        });

        suite.test("settings-read-sections", || {
            let text = "profile = \"Amber\"\nfont-size = 36\n\n[terminal]\ncursor-shape = \"bar\"\n\
                        command = \"htop\"\n\n[status-bar]\ndate = \"2026-12-31\"\n\n[keys]\nprefix = \"a\"\n\n\
                        [keys.shortcuts]\nnew-tab = \"Ctrl+T\"\n";
            let (settings, problems) = Settings::parse(text);
            assert!(problems.is_empty(), "{problems:?}");
            assert_eq!((settings.profile.as_str(), settings.font_size), ("Amber", 36));
            assert_eq!(settings.terminal.cursor_shape, CursorShape::Bar);
            assert_eq!(settings.terminal.command.as_deref(), Some("htop"));
            assert_eq!(settings.status_bar.date, DateFormat::Iso);
            assert_eq!(settings.keys.prefix, 'a');
            assert_eq!(settings.keys.action(&"Ctrl+T".parse().unwrap()), Some(Action::NewTab));
            assert_eq!(settings.terminal.scrollback_lines, 10_000, "left out, so the default");
        });

        suite.test("classic-tabs-preserve-status-bar", || {
            assert!(Settings::default().status_bar.classic_tabs);
            let (mut settings, problems) = Settings::parse("[status-bar]\nposition = \"top\"\n");
            assert!(problems.is_empty());
            assert!(settings.status_bar.classic_tabs);
            assert!(!settings.to_toml().contains("classic-tabs"));
            settings.status_bar.classic_tabs = false;
            let saved = settings.to_toml();
            assert!(saved.contains("classic-tabs = false"));
            assert_eq!(Settings::parse(&saved), (settings, Vec::new()));
        });

        suite.test("settings-scrollbar-visibility", || {
            let mut settings = Settings::default();
            assert_eq!(settings.terminal.scrollbar_visibility, ScrollbarVisibility::Automatic);
            for (mode, name) in [(ScrollbarVisibility::Always, "always"), (ScrollbarVisibility::Hidden, "hidden")] {
                settings.terminal.scrollbar_visibility = mode;
                let text = settings.to_toml();
                assert_eq!(text, format!("[terminal]\nscrollbar-visibility = \"{name}\"\n"));
                assert_eq!(Settings::parse(&text), (settings.clone(), Vec::new()));
            }
            let (settings, problems) = Settings::parse("[terminal]\nscrollbar-visibility = \"invalid\"\n");
            assert_eq!(settings.terminal.scrollbar_visibility, ScrollbarVisibility::Automatic);
            assert_eq!(problems.len(), 1);
        });

        suite.test("settings-hide-pointer-while-typing", || {
            let mut settings = Settings::default();
            assert!(!settings.terminal.hide_pointer_while_typing);
            settings.terminal.hide_pointer_while_typing = true;
            let text = settings.to_toml();
            assert_eq!(text, "[terminal]\nhide-pointer-while-typing = true\n");
            assert_eq!(Settings::parse(&text), (settings, Vec::new()));
        });

        suite.test("settings-keep-what-is-valid", || {
            let text = "font-size = 99\nshade = 1\n\n[terminal]\nscrollback-lines = 500\n\
                        cursor-shape = \"triangle\"\n\n[keys]\nprefix = \"ab\"\n";
            let (settings, problems) = Settings::parse(text);
            assert_eq!(settings.terminal.scrollback_lines, 500);
            assert_eq!(settings.font_size, 16);
            assert_eq!(settings.terminal.cursor_shape, CursorShape::Block);
            assert_eq!(settings.keys.prefix, '`');
            assert_eq!(problems.len(), 4, "{problems:?}");
            assert!(problems.iter().any(|problem| problem == "shade: unknown setting"), "{problems:?}");
            assert!(problems.iter().any(|problem| problem.starts_with("terminal.cursor-shape:")), "{problems:?}");
            let (defaults, problems) = Settings::parse("not toml [");
            assert_eq!((defaults, problems.len()), (Settings::default(), 1));
        });

        suite.test("settings-save-only-changes", || {
            assert_eq!(Settings::default().to_toml(), "");
            let mut settings = Settings::default();
            settings.terminal.cursor_shape = CursorShape::Underline;
            settings.appearance.insert(
                "effects".into(),
                toml::Value::Table(toml::Table::from_iter([("bloom".to_owned(), toml::Value::Integer(75))])),
            );
            let text = settings.to_toml();
            assert_eq!(text, "[appearance.effects]\nbloom = 75\n\n[terminal]\ncursor-shape = \"underline\"\n");
            assert_eq!(Settings::parse(&text), (settings, Vec::new()));
        });

        suite.test("settings-prefix-bindings", || {
            let defaults = Settings::default();
            assert!(defaults.keys.prefix_bound().any(|binding| binding == ('c', Action::NewTab)));
            let text = "[keys.prefix-bindings]\nnew-tab = \"t\"\nsplit-right = \"\"\nwarp = \"w\"\nfind = \"ab\"\n";
            let (settings, problems) = Settings::parse(text);
            let bound: Vec<_> = settings.keys.prefix_bound().collect();
            assert!(bound.contains(&('t', Action::NewTab)) && bound.contains(&('v', Action::SplitDown)));
            assert!(!bound.iter().any(|(_, action)| *action == Action::SplitRight), "unbound");
            assert_eq!(bound.len(), defaults.keys.prefix_bound().count() - 1);
            assert_eq!(problems.len(), 2, "{problems:?}");
            assert!(problems.iter().any(|problem| problem.starts_with("keys.prefix-bindings.find:")), "{problems:?}");
            let saved = settings.to_toml();
            assert_eq!(saved, "[keys.prefix-bindings]\nnew-tab = \"t\"\nsplit-right = \"\"\n");
            assert_eq!(Settings::parse(&saved), (settings, Vec::new()));
        });

        suite.test("settings-shortcuts", || {
            let defaults = Settings::default();
            let new_tab = if cfg!(target_os = "macos") { "Super+T" } else { "Ctrl+Shift+T" };
            assert_eq!(defaults.keys.action(&new_tab.parse().unwrap()), Some(Action::NewTab));
            assert_eq!(defaults.keys.action(&"Ctrl+T".parse().unwrap()), None);
            let text = "[keys.shortcuts]\nnew-tab = \"\"\nsplit-left = \"ctrl+alt+left\"\nfind = \"Hyper+F\"\n";
            let (settings, problems) = Settings::parse(text);
            assert_eq!(settings.keys.action(&new_tab.parse().unwrap()), None, "unbound");
            assert_eq!(settings.keys.action(&"Ctrl+Alt+Left".parse().unwrap()), Some(Action::SplitLeft));
            assert_eq!(settings.keys.shortcuts[&Action::Find], defaults.keys.shortcuts[&Action::Find]);
            assert_eq!(problems.len(), 1, "{problems:?}");
            assert!(problems[0].starts_with("keys.shortcuts.find:"), "{problems:?}");
            let saved = settings.to_toml();
            assert_eq!(saved, "[keys.shortcuts]\nnew-tab = \"\"\nsplit-left = \"Ctrl+Alt+Left\"\n");
            assert_eq!(Settings::parse(&saved), (settings, Vec::new()));
        });

        suite.test("appearance-changes-apply-over-the-profile", || {
            let text = "[appearance.effects]\nbloom = 75\nglow = 1\n\n[appearance.colors]\nscheme = \"Nord\"\n\
                        contrast = 101\n";
            let (settings, problems) = Settings::parse(text);
            assert!(problems.is_empty(), "the profile checks them: {problems:?}");
            let amber = Profile::builtin("Amber").unwrap();
            let (appearance, problems) = settings.appearance_over(amber);
            assert_eq!(appearance.effects.bloom, 75);
            assert_eq!(appearance.colors.scheme.as_deref(), Some("Nord"));
            assert_eq!(appearance.colors.contrast, amber.colors.contrast);
            assert_eq!(appearance.screen, amber.screen);
            assert_eq!(problems.len(), 2, "{problems:?}");
            assert!(problems.iter().all(|problem| problem.starts_with("appearance.")), "{problems:?}");
        });

        suite.test("appearance-keeps-only-changes", || {
            let amber = Profile::builtin("Amber").unwrap();
            let mut edited = amber.clone();
            edited.effects.bloom = 90;
            edited.font.width = 120;
            let mut settings = Settings::default();
            settings.set_appearance(amber, &edited);
            let text = settings.appearance.to_string();
            assert!(text.contains("bloom") && text.contains("width"), "{text}");
            assert!(!text.contains("contrast") && !text.contains("margin"), "{text}");
            assert_eq!(settings.appearance_over(amber), (edited, Vec::new()));
            settings.set_appearance(amber, amber);
            assert!(settings.appearance.is_empty(), "no changes leave nothing");
            let (saved, problems) = Settings::parse(&settings.to_toml());
            assert!(problems.is_empty() && saved.appearance.is_empty());
        });

        suite.test("appearance-removes-a-scheme", || {
            let nord = Profile {
                colors: retty_config::Colors { scheme: Some("Nord".into()), ..Default::default() },
                ..Default::default()
            };
            let mut tinted = nord.clone();
            tinted.colors.scheme = None;
            let mut settings = Settings::default();
            settings.set_appearance(&nord, &tinted);
            let (saved, problems) = Settings::parse(&settings.to_toml());
            assert!(problems.is_empty(), "{problems:?}");
            let (appearance, problems) = saved.appearance_over(&nord);
            assert!(problems.is_empty(), "{problems:?}");
            assert_eq!(appearance, tinted);
            assert!(appearance.custom_colors());
        });

        suite.test("profile-scheme-names", || {
            let (profile, problems) = Profile::parse("[colors]\nscheme = \"retty\"\n").unwrap();
            assert!(profile.custom_colors() && problems.len() == 1, "the tinted palette is no scheme");
            let (profile, _) = Profile::parse("[colors]\nscheme = \"Dracula\"\n").unwrap();
            assert_eq!(profile.scheme(), Scheme::bundled("Dracula").unwrap());
            assert_eq!(Profile::default().scheme(), Scheme::bundled("retty").unwrap());
        });

        suite.test("profiles-round-trip", || {
            for (name, profile) in Profile::builtins() {
                assert_eq!(Profile::parse(&profile.to_toml()).unwrap(), (profile.clone(), Vec::new()), "{name}");
            }
        });

        suite.test("store-settings", || {
            let dir = TempDir::new("store-settings");
            let store = Store::new(dir.0.join("retty"));
            assert_eq!(store.load(), (Settings::default(), Vec::new()), "no file yet");
            let settings = Settings { profile: "Commodore 64".into(), ..Settings::default() };
            store.save(&settings).unwrap();
            assert_eq!(std::fs::read_to_string(store.settings_path()).unwrap(), "profile = \"Commodore 64\"\n");
            assert_eq!(store.load(), (settings, Vec::new()));
            assert_eq!(std::fs::read_dir(store.dir()).unwrap().count(), 1, "no temporary file left");
        });

        suite.test("store-profiles", || {
            let dir = TempDir::new("store-profiles");
            let store = Store::new(&dir.0);
            let mut mine = Profile::builtin("Amber").unwrap().clone();
            mine.effects.bloom = 90;
            store.save_profile("mine", &mine).unwrap();
            assert_eq!(store.profile("mine").unwrap(), (mine.clone(), Vec::new()));
            assert_eq!(store.profile("SIMPLE").unwrap().0, *Profile::builtin("Simple").unwrap());
            let names: Vec<_> =
                store.profile_names().into_iter().map(|profile| (profile.name, profile.builtin)).collect();
            assert_eq!(names.len(), 18);
            assert!(names.contains(&("mine".to_owned(), false)));
            let position = |name: &str| names.iter().position(|(n, _)| n == name).unwrap();
            assert!(position("Ghost Terminal") < position("mine") && position("mine") < position("Monochrome Green"));

            assert!(matches!(store.save_profile("simple", &mine), Err(Error::Builtin(_))));
            for name in ["", " mine", "a/b", ".hidden", "two\nlines"] {
                assert!(matches!(store.save_profile(name, &mine), Err(Error::InvalidName(_))), "{name:?}");
            }
            let file = dir.0.join("shared.toml");
            store.export_profile("mine", &file).unwrap();
            assert_eq!(store.import_profile(&file, "copy").unwrap(), Vec::<String>::new());
            assert_eq!(store.profile("copy").unwrap().0, mine);
            std::fs::write(&file, "[effects]\nbloom = 101\njitter = 50\n").unwrap();
            assert_eq!(store.import_profile(&file, "partial").unwrap().len(), 1);
            assert_eq!(store.profile("partial").unwrap().0.effects.jitter, 50);
            std::fs::write(&file, "[effects").unwrap();
            assert!(matches!(store.import_profile(&file, "broken"), Err(Error::Parse(_))));

            store.remove_profile("mine").unwrap();
            assert!(matches!(store.profile("mine"), Err(Error::NotFound(_))));
            assert!(matches!(store.remove_profile("mine"), Err(Error::NotFound(_))));
            assert!(matches!(store.remove_profile("Simple"), Err(Error::Builtin(_))));
        });

        suite.test("color-scheme-fallbacks", || {
            let scheme = Scheme::parse("[Foreground]\nColor=1,2,3\n[Color1]\nColor=10, 20, 30\n[Color2]\nColor=bad\n");
            let slot = |slot| scheme.slots().find(|(s, _)| *s == slot).unwrap().1;
            assert_eq!(scheme.foreground(), Rgb::new(1, 2, 3));
            assert_eq!(scheme.background(), Rgb::new(0xff, 0xff, 0xff), "the default");
            assert_eq!(slot(ColorSlot::Indexed(1)), Rgb::new(10, 20, 30));
            assert_eq!(slot(ColorSlot::Indexed(9)), Rgb::new(10, 20, 30), "intense falls back to plain");
            assert_eq!(slot(ColorSlot::Indexed(2)), Rgb::new(0x18, 0xb2, 0x18), "unparsable takes the default");
        });
    });
}
