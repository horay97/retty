use retty_app::panel::{Block, Metrics, Row, Scene, Target, about, confirmation, listing, menu, step};
use retty_app::status::Palette;
use retty_terminal::{Color, Flags, Rgb};
use retty_tests::term::T;

use crate::support::Suite;

const METRICS: Metrics = Metrics { cell: (10, 20), line: 1, scale: 1.0 };
const AREA: [u32; 4] = [0, 0, 1000, 800];

fn draw(block: &Block) -> T {
    let mut t = T::new(block.size.1, block.size.0);
    t.feed(&block.bytes);
    t
}

fn line(t: &T, row: usize) -> String {
    (0..t.columns()).map(|column| t.text(t.at(column, row))).collect::<String>().trim_end().to_owned()
}

fn color(rgb: Rgb) -> Color {
    Color::Rgb(rgb.r, rgb.g, rgb.b)
}

fn filled(scene: &Scene, rgb: Rgb) -> Vec<[u32; 4]> {
    scene.fills.iter().filter(|(_, fill)| *fill == [rgb.r, rgb.g, rgb.b, u8::MAX]).map(|(rect, _)| *rect).collect()
}

fn menu_rows() -> Vec<Row> {
    vec![
        Row::Item { label: "Copy".into(), hint: "Cmd+C".into(), enabled: false },
        Row::item("Paste", "Cmd+V"),
        Row::Separator,
        Row::item("Close Pane", "Cmd+W"),
    ]
}

fn help_rows(count: usize) -> Vec<Row> {
    let mut rows = vec![Row::Heading("PREFIX (`) then…".into())];
    rows.extend((1..count).map(|index| Row::binding(format!("k{index}"), format!("does {index}"))));
    rows
}

pub fn register(suite: &mut Suite) {
    suite.area("panel", |suite| {
        suite.test("confirmation-centers-the-warning-and-buttons-over-a-backdrop", || {
            let palette = Palette::NEUTRAL;
            let scene =
                confirmation("Close window?", "sleep is still running.", "Close", None, AREA, METRICS, &palette);
            assert_eq!(scene.fills[0], (AREA, [0, 0, 0, 0xa0]));
            let [x, y, w, h] = scene.rect;
            assert_eq!((2 * x + w, 2 * y + h), (1000, 800));
            let texts: Vec<_> = scene.blocks.iter().map(|block| line(&draw(block), 0)).collect();
            assert_eq!(texts, ["Close window? sleep is still running.", "Cancel", "Close"]);
            assert_eq!(scene.target_at(x + 20, y + h - 20), Some(Target::Cancel));
            assert_eq!(scene.target_at(x + w - 20, y + h - 20), Some(Target::Confirm));
            assert_eq!(scene.target_at(x + w / 2, y + h - 20), None);
            assert_eq!(scene.target_at(x - 1, y), None);
            assert_eq!(draw(&scene.blocks[2]).at(0, 0).fg, color(palette.danger));
        });

        suite.test("quit-fits-a-narrow-window-and-highlights-only-the-hovered-button", || {
            let palette = Palette::NEUTRAL;
            let scene = confirmation(
                "Quit retty?",
                "2 processes are still running.",
                "Quit",
                Some(Target::Confirm),
                [0, 0, 360, 240],
                METRICS,
                &palette,
            );
            assert!(scene.rect[2] <= 360);
            let texts: Vec<_> = scene.blocks.iter().map(|block| line(&draw(block), 0)).collect();
            assert_eq!(texts, ["Quit retty?", "2 processes are still running.", "Cancel", "Quit"]);
            assert_eq!(filled(&scene, palette.danger_hover).len(), 1);
            assert!(filled(&scene, palette.hover).is_empty());
            for (target, [x, y, w, h]) in scene.targets.iter().copied() {
                assert_eq!(scene.target_at(x + w / 2, y + h / 2), Some(target));
                assert!(x + w <= 360 && y + h <= 240);
            }
        });

        suite.test("menu-sizes-to-labels-hints-and-separators", || {
            let scene = menu(&menu_rows(), None, (100, 50), AREA, METRICS, &Palette::NEUTRAL);
            assert_eq!(scene.rect, [100, 50, (10 + 3 + 5) * 10 + 10 + 2, 3 * 20 + 8 + 2]);
            assert_eq!(scene.blocks.len(), 2);
            assert_eq!(scene.blocks[0].origin, (106, 51));
            assert_eq!(scene.blocks[1].origin, (106, 51 + 40 + 8));
            let t = draw(&scene.blocks[0]);
            assert_eq!(line(&t, 0), format!("{:13}Cmd+C", "Copy"));
            assert_eq!(line(&t, 1), format!("{:13}Cmd+V", "Paste"));
            assert_eq!(t.at(0, 0).fg, color(Palette::NEUTRAL.flag_dim));
            assert_eq!(t.at(0, 1).fg, color(Palette::NEUTRAL.body));
            assert_eq!(t.at(15, 1).fg, color(Palette::NEUTRAL.flag_dim));
            assert_eq!(t.at(0, 1).bg, Color::Default);
            assert_eq!(filled(&scene, Palette::NEUTRAL.border)[1], [106, 51 + 40 + 3, 180, 1]);
        });

        suite.test("menu-lights-only-the-hovered-enabled-row", || {
            let palette = Palette::NEUTRAL;
            let scene = menu(&menu_rows(), None, (0, 0), AREA, METRICS, &palette);
            assert!(filled(&scene, palette.hover).is_empty());
            let scene = menu(&menu_rows(), Some(1), (0, 0), AREA, METRICS, &palette);
            assert_eq!(filled(&scene, palette.hover), vec![[1, 21, scene.rect[2] - 2, 20]]);
            let scene = menu(&menu_rows(), Some(0), (0, 0), AREA, METRICS, &palette);
            assert!(filled(&scene, palette.hover).is_empty());
        });

        suite.test("menu-rows-are-hit-across-the-width", || {
            let scene = menu(&menu_rows(), None, (0, 0), AREA, METRICS, &Palette::NEUTRAL);
            assert_eq!(scene.target_at(0, 1), Some(Target::Row(0)));
            assert_eq!(scene.target_at(scene.rect[2] - 1, 30), Some(Target::Row(1)));
            assert_eq!(scene.target_at(50, 45), None);
            assert_eq!(scene.target_at(50, 55), Some(Target::Row(3)));
        });

        suite.test("menu-moves-in-to-fit", || {
            let scene = menu(&menu_rows(), None, (990, 790), AREA, METRICS, &Palette::NEUTRAL);
            assert_eq!([scene.rect[0] + scene.rect[2], scene.rect[1] + scene.rect[3]], [1000, 800]);
            let scene = menu(&menu_rows(), None, (0, 0), [20, 30, 1000, 800], METRICS, &Palette::NEUTRAL);
            assert_eq!(&scene.rect[..2], &[20, 30]);
        });

        suite.test("listing-centers-over-a-backdrop", || {
            let palette = Palette::NEUTRAL;
            let rows = help_rows(4);
            let (scene, listing_state) = listing("Keybindings", &rows, 0, AREA, METRICS, &palette);
            assert_eq!(scene.fills[0], (AREA, [0, 0, 0, 0xa0]));
            let columns = 6 + 1 + 20;
            let height = 2 * (20 + 5) + 4 * 20 + 20;
            assert_eq!(scene.rect, [(1000 - (columns * 10 + 40)) / 2, (800 - height) / 2, columns * 10 + 40, height]);
            assert_eq!((listing_state.offset, listing_state.last), (0, 0));
            let title = draw(&scene.blocks[0]);
            assert_eq!(line(&title, 0), "Keybindings");
            assert_eq!(title.at(0, 0).fg, color(palette.bright));
            assert!(!title.at(0, 0).flags.intersects(Flags::BOLD | Flags::ITALIC));
            let list = draw(&scene.blocks[1]);
            assert_eq!(line(&list, 0), "PREFIX (`) then…");
            assert_eq!(list.at(0, 0).fg, color(palette.accent));
            assert_eq!(line(&list, 1), format!(" {:7}does 1", "k1"));
            assert_eq!(list.at(1, 1).fg, color(palette.flag));
            assert_eq!(list.at(8, 1).fg, color(palette.body));
            let footer = draw(&scene.blocks[2]);
            assert_eq!(line(&footer, 0), "Press any key to dismiss");
            assert_eq!(footer.at(0, 0).fg, color(palette.flag_dim));
        });

        suite.test("long-listing-scrolls-with-markers", || {
            let rows = help_rows(60);
            let (scene, state) = listing("Keybindings", &rows, 0, AREA, METRICS, &Palette::NEUTRAL);
            assert_eq!(scene.rect[3], 800 - 40);
            let list = 800 - 40 - 20 - 50;
            assert_eq!(state.page, (list / 20) as usize);
            assert_eq!(state.last, 60 - state.page);
            let footer = draw(&scene.blocks[2]);
            assert!(line(&footer, 0).starts_with("↑↓ scroll · any other key to dismiss"));
            assert!(line(&footer, 0).ends_with('▼'));
            assert!(!line(&draw(&scene.blocks[0]), 0).ends_with('▲'));
            assert_eq!(scene.blocks[1].clip[3], list);
            let (scene, state) = listing("Keybindings", &rows, 1000, AREA, METRICS, &Palette::NEUTRAL);
            assert_eq!(state.offset, state.last);
            assert!(line(&draw(&scene.blocks[0]), 0).ends_with('▲'));
            assert!(!line(&draw(&scene.blocks[2]), 0).ends_with('▼'));
            let first = format!(" {:7}does {}", format!("k{}", state.offset), state.offset);
            assert_eq!(line(&draw(&scene.blocks[1]), 0), first);
        });

        suite.test("listing-key-column-fits-the-longest-key", || {
            let rows = vec![Row::binding("⌥⌘ 1 – 9", "Select tab"), Row::binding("c", "New tab")];
            let (scene, _) = listing("Keybindings", &rows, 0, AREA, METRICS, &Palette::NEUTRAL);
            let list = draw(&scene.blocks[1]);
            assert_eq!(line(&list, 0), " ⌥⌘ 1 – 9 Select tab");
            assert_eq!(line(&list, 1), " c        New tab");
        });

        suite.test("about-shows-the-logo-when-there-is-room", || {
            let scene = about("v1.0", None, AREA, METRICS, &Palette::NEUTRAL);
            assert_eq!(scene.rect, [(1000 - 560) / 2, (800 - 480) / 2, 560, 480]);
            let logo = scene.logo.expect("a logo");
            assert_eq!((logo[2], logo[3]), (256, 256));
            assert_eq!(logo[0] + logo[2] / 2, 500);
            let scene = about("v1.0", None, [0, 0, 1000, 300], METRICS, &Palette::NEUTRAL);
            assert_eq!(scene.logo, None);
        });

        suite.test("about-centers-its-lines-and-lights-links", || {
            let palette = Palette::NEUTRAL;
            let scene = about("v1.0", None, AREA, METRICS, &palette);
            let texts: Vec<String> = scene.blocks.iter().map(|block| line(&draw(block), 0)).collect();
            assert_eq!(
                texts,
                [
                    "retty",
                    "Close",
                    "v1.0",
                    "A horay97 & AI production",
                    "inspired by",
                    "cool-retro-term and the yat project",
                    "github.com/Swordfish90/cool-retro-term",
                    "github.com/jorgen/yat",
                ]
            );
            let title_width = texts[0].len() as u32 * METRICS.cell.0;
            assert_eq!(scene.blocks[0].origin.0 + title_width / 2, AREA[2] / 2);
            let link = scene.targets.iter().find(|(target, _)| *target == Target::Link(1)).unwrap().1;
            assert_eq!(scene.target_at(link[0] + 1, link[1] + 1), Some(Target::Link(1)));
            let plain = draw(&scene.blocks[7]);
            assert_eq!(plain.at(0, 0).fg, color(palette.body));
            assert!(!plain.at(0, 0).flags.intersects(Flags::UNDERLINE));
            let scene = about("v1.0", Some(Target::Link(1)), AREA, METRICS, &palette);
            let lit = draw(&scene.blocks[7]);
            assert_eq!(lit.at(0, 0).fg, color(palette.bright));
            assert!(lit.at(0, 0).flags.intersects(Flags::UNDERLINE));
        });

        suite.test("about-close-button-sits-bottom-right", || {
            let palette = Palette::NEUTRAL;
            let scene = about("v1.0", None, AREA, METRICS, &palette);
            let [x, y, width, height] = scene.rect;
            let button = scene.targets.iter().find(|(target, _)| *target == Target::Close).unwrap().1;
            assert_eq!(button, [x + width - 10 - 70, y + height - 10 - 20, 70, 20]);
            assert!(!filled(&scene, palette.hover).contains(&[button[0] + 1, button[1] + 1, 68, 18]));
            let scene = about("v1.0", Some(Target::Close), AREA, METRICS, &palette);
            assert!(filled(&scene, palette.hover).contains(&[button[0] + 1, button[1] + 1, 68, 18]));
        });

        suite.test("steps-skip-separators-and-disabled-items", || {
            let rows = menu_rows();
            assert_eq!(step(&rows, None, 1), Some(1));
            assert_eq!(step(&rows, Some(1), 1), Some(3));
            assert_eq!(step(&rows, Some(3), 1), Some(1));
            assert_eq!(step(&rows, Some(1), -1), Some(3));
            assert_eq!(step(&[Row::Separator], None, 1), None);
        });

        suite.test("every-action-has-a-name-a-label-and-help", || {
            let mut seen = std::collections::BTreeSet::new();
            for action in retty_model::Action::ALL {
                assert!(seen.insert(action), "{action:?} twice");
                assert!(!action.label().is_empty());
                assert!(!action.help().is_empty());
                let text = toml::to_string(&std::collections::BTreeMap::from([("a", action)])).unwrap();
                let back: std::collections::BTreeMap<String, retty_model::Action> = toml::from_str(&text).unwrap();
                assert_eq!(back["a"], action);
            }
        });
    });
}
