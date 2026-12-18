use std::collections::HashMap;
use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};

use super::Motion;
use super::image::{self, Image, MAX_DIMENSION, fits};
use super::placement::{Placement, Selector, Source};
use crate::codec::base64_decode;
use crate::terminal::Terminal;

const MAX_DATA: usize = 64 * 1024 * 1024;
const MAX_CONTROL: usize = 1024;
const FIRST_IMPLICIT_ID: u32 = 2_147_483_647;

/// A command's `key=value` pairs over the protocol's defaults.
#[derive(Debug, Clone, Copy)]
struct Keys {
    values: [i64; 128],
    given: u128,
}

impl Keys {
    fn parse(control: &str) -> Option<Self> {
        if control.len() > MAX_CONTROL {
            return None;
        }
        let mut values = [0; 128];
        for (key, value) in [(b'a', b't'), (b't', b'd'), (b'f', 32), (b'A', 255), (b'd', b'a')] {
            values[usize::from(key)] = i64::from(value);
        }
        let mut given = 0;
        for entry in control.split(',') {
            let bytes = entry.as_bytes();
            if bytes.len() < 3 || bytes[1] != b'=' || !bytes[0].is_ascii() {
                return None;
            }
            let key = bytes[0];
            let value = if matches!(key, b'a' | b'd' | b't' | b'o' | b'e') {
                if bytes.len() != 3 {
                    return None;
                }
                i64::from(bytes[2])
            } else if bytes[2].is_ascii_digit() || bytes[2] == b'-' {
                let number: i64 = entry[2..].parse().ok()?;
                let range = if matches!(key, b'z' | b'H' | b'V') {
                    i64::from(i32::MIN)..=i64::from(i32::MAX)
                } else {
                    0..=i64::from(u32::MAX)
                };
                range.contains(&number).then_some(number)?
            } else {
                return None;
            };
            values[usize::from(key)] = value;
            given |= 1 << key;
        }
        if values[usize::from(b'f')] == 0 {
            values[usize::from(b'f')] = 32;
        }
        Some(Self { values, given })
    }

    fn get(&self, key: u8) -> i64 {
        self.values[usize::from(key)]
    }

    fn id(&self, key: u8) -> u32 {
        self.get(key) as u32
    }

    fn byte(&self, key: u8) -> u8 {
        self.get(key) as u8
    }

    fn set(&mut self, key: u8, value: i64) {
        self.values[usize::from(key)] = value;
    }

    fn has(&self, key: u8) -> bool {
        self.given & (1 << key) != 0
    }
}

/// The identifiers a response names.
#[derive(Debug, Clone, Copy, Default)]
struct Ids {
    image: u32,
    number: u32,
    placement: u32,
}

impl Ids {
    fn of(keys: &Keys) -> Self {
        Self { image: keys.id(b'i'), number: keys.id(b'I'), placement: keys.id(b'p') }
    }
}

#[derive(Debug, Clone)]
struct Stored {
    image: Image,
    number: u32,
    implicit: bool,
}

/// A chunked transmission waiting for its last chunk.
#[derive(Debug, Clone)]
struct Loading {
    keys: Keys,
    data: Vec<u8>,
    id: u32,
    implicit: bool,
    ids: Ids,
}

impl Loading {
    /// The image this transmission replaces once it ends.
    fn replaces(&self) -> Option<u32> {
        (!self.implicit && self.ids.number == 0).then_some(self.id)
    }
}

/// Kitty image data and uploads, kept apart for each screen.
#[derive(Debug, Clone)]
pub(crate) struct Store {
    images: [HashMap<u32, Stored>; 2],
    order: Vec<(usize, u32)>,
    loading: [Option<Box<Loading>>; 2],
    implicit: [u32; 2],
}

impl Default for Store {
    fn default() -> Self {
        Self {
            images: Default::default(),
            order: Vec::new(),
            loading: Default::default(),
            implicit: [FIRST_IMPLICIT_ID; 2],
        }
    }
}

impl Store {
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }

    pub(crate) fn images(&self) -> impl Iterator<Item = &Image> {
        self.images.iter().flat_map(HashMap::values).map(|stored| &stored.image)
    }

    /// Forgets the oldest image. Returns its screen and id, unless only
    /// one image is left.
    pub(crate) fn evict_oldest(&mut self) -> Option<(usize, u32)> {
        if self.order.len() < 2 {
            return None;
        }
        let (screen, id) = self.order.remove(0);
        self.images[screen].remove(&id);
        Some((screen, id))
    }

    pub(crate) fn free(&mut self, screen: usize, id: u32) {
        if self.images[screen].remove(&id).is_some() {
            self.order.retain(|&entry| entry != (screen, id));
        }
    }

    fn store(&mut self, screen: usize, id: u32, stored: Stored) {
        self.order.retain(|&entry| entry != (screen, id));
        self.order.push((screen, id));
        self.images[screen].insert(id, stored);
    }

    fn by_number(&self, screen: usize, number: u32) -> Option<u32> {
        self.order
            .iter()
            .rev()
            .find(|&&(s, id)| s == screen && self.images[s].get(&id).is_some_and(|stored| stored.number == number))
            .map(|&(_, id)| id)
    }

    fn free_id(&self, screen: usize) -> u32 {
        (1..=u32::MAX).find(|id| !self.images[screen].contains_key(id)).expect("an unused id")
    }

    fn implicit_id(&mut self, screen: usize) -> u32 {
        let mut id = self.implicit[screen];
        while id == 0 || self.images[screen].contains_key(&id) {
            id = id.wrapping_add(1);
        }
        self.implicit[screen] = id.wrapping_add(1);
        id
    }

    pub(crate) fn ids(&self, screen: usize) -> impl Iterator<Item = u32> + '_ {
        self.images[screen].keys().copied()
    }
}

impl Terminal {
    /// An APC `G` command of the Kitty graphics protocol.
    pub(crate) fn kitty_graphics(&mut self, command: &str) {
        let (control, payload) = command.split_once(';').unwrap_or((command, ""));
        let Some(keys) = Keys::parse(control) else { return };
        let quiet = keys.get(b'q');
        if keys.id(b'i') > 0 && keys.id(b'I') > 0 {
            if quiet < 2 {
                self.kitty_reply(Ids::of(&keys), "EINVAL:Must not specify both image id and image number");
            }
            return;
        }
        match keys.byte(b'a') {
            b't' | b'T' => self.kitty_transmit(&keys, payload),
            b'q' => self.kitty_query(&keys, payload),
            b'p' => {
                let (ids, result) = self.kitty_display(&keys, None);
                self.kitty_respond(ids, quiet, result);
            }
            b'd' => {
                self.kitty_abandon();
                self.kitty_delete(&keys);
            }
            _ => {}
        }
    }

    fn kitty_reply(&mut self, ids: Ids, message: &str) {
        if ids.image == 0 && ids.number == 0 {
            return;
        }
        let mut reply = String::from("\x1b_G");
        let fields = [('i', ids.image), ('I', ids.number), ('p', ids.placement)];
        for (index, (key, value)) in fields.into_iter().filter(|&(_, value)| value > 0).enumerate() {
            let separator = if index > 0 { "," } else { "" };
            let _ = write!(reply, "{separator}{key}={value}");
        }
        let _ = write!(reply, ";{message}\x1b\\");
        self.reply(reply);
    }

    fn kitty_respond(&mut self, ids: Ids, quiet: i64, result: Result<(), &str>) {
        match result {
            Ok(()) if quiet == 0 => self.kitty_reply(ids, "OK"),
            Err(error) if quiet < 2 => self.kitty_reply(ids, error),
            _ => {}
        }
    }

    fn screen_index(&self) -> usize {
        usize::from(self.alternate)
    }

    /// Drops the chunked upload in progress, and the image it was replacing.
    fn kitty_abandon(&mut self) {
        let screen = self.screen_index();
        if let Some(loading) = self.graphics.kitty.loading[screen].take()
            && let Some(id) = loading.replaces()
        {
            self.kitty_free(id);
        }
    }

    fn kitty_free(&mut self, id: u32) {
        let screen = self.screen_index();
        self.screen_mut().placements.remove_image(id);
        self.graphics.kitty.free(screen, id);
    }

    fn kitty_transmit(&mut self, keys: &Keys, payload: &str) {
        let screen = self.screen_index();
        if self.graphics.kitty.loading[screen].is_some() {
            if keys.byte(b't') == b'd' {
                self.kitty_continue(keys, payload);
                return;
            }
            self.kitty_abandon();
        }
        let quiet = keys.get(b'q');
        let ids = Ids::of(keys);
        let direct = matches!(keys.byte(b'f'), 24 | 32);
        if direct && (keys.get(b's') > i64::from(MAX_DIMENSION) || keys.get(b'v') > i64::from(MAX_DIMENSION)) {
            self.kitty_respond(ids, quiet, Err("EINVAL:Invalid image dimensions"));
            return;
        }
        let explicit = ids.image;
        let fail = |terminal: &mut Self, ids: Ids, error: &str| {
            if explicit > 0 {
                terminal.kitty_free(explicit);
            }
            terminal.kitty_respond(ids, quiet, Err(error));
        };
        if let Err(error) = check(keys) {
            fail(self, ids, error);
            return;
        }
        let (id, implicit) = match (ids.image, ids.number) {
            (0, 0) => (self.graphics.kitty.implicit_id(screen), true),
            (0, _) => (self.graphics.kitty.free_id(screen), false),
            (id, _) => (id, false),
        };
        let ids = Ids { image: if implicit { 0 } else { id }, ..ids };
        let Some(data) = decode_payload(payload, 0) else {
            fail(self, ids, "EINVAL:Invalid image payload");
            return;
        };
        let loading = Loading { keys: *keys, data, id, implicit, ids };
        if keys.get(b'm') == 1 {
            self.graphics.kitty.loading[screen] = Some(Box::new(loading));
            return;
        }
        self.kitty_complete(loading, quiet);
    }

    fn kitty_continue(&mut self, keys: &Keys, payload: &str) {
        let screen = self.screen_index();
        let mut loading = self.graphics.kitty.loading[screen].take().expect("a load in progress");
        if keys.get(b'q') > 0 {
            loading.keys.set(b'q', keys.get(b'q'));
        }
        let quiet = loading.keys.get(b'q');
        let Some(data) = decode_payload(payload, loading.data.len()) else {
            let (ids, replaced) = (loading.ids, loading.replaces());
            self.graphics.kitty.loading[screen] = Some(loading);
            if let Some(id) = replaced {
                self.kitty_free(id);
            }
            self.kitty_respond(ids, quiet, Err("EINVAL:Invalid image payload"));
            return;
        };
        loading.data.extend_from_slice(&data);
        if keys.get(b'm') == 1 {
            self.graphics.kitty.loading[screen] = Some(loading);
            return;
        }
        self.kitty_complete(*loading, quiet);
    }

    fn kitty_complete(&mut self, loading: Loading, quiet: i64) {
        let screen = self.screen_index();
        let Loading { keys, data, id, implicit, ids } = loading;
        let replaced = (!implicit && ids.number == 0).then_some(id);
        if let Some(old) = replaced {
            self.kitty_free(old);
        }
        let image = match load(&keys, data) {
            Ok(image) => image,
            Err(error) => {
                self.kitty_respond(ids, quiet, Err(error));
                return;
            }
        };
        self.screen_mut().placements.remove_image(id);
        self.graphics.kitty.store(screen, id, Stored { image: image.clone(), number: ids.number, implicit });
        self.enforce_quota();
        if keys.byte(b'a') == b'T' {
            let mut keys = keys;
            keys.set(b'i', i64::from(id));
            keys.set(b'I', 0);
            let (_, result) = self.kitty_display(&keys, Some((id, image)));
            if !implicit {
                self.kitty_respond(Ids { image: id, ..ids }, quiet, result);
            }
        } else if !implicit {
            self.kitty_respond(Ids { image: id, ..ids }, quiet, Ok(()));
        }
    }

    fn kitty_query(&mut self, keys: &Keys, payload: &str) {
        let ids = Ids::of(keys);
        if ids.image == 0 {
            return;
        }
        let result = check(keys)
            .and_then(|()| decode_payload(payload, 0).ok_or("EINVAL:Invalid image payload"))
            .and_then(|data| load(keys, data))
            .map(drop);
        self.kitty_respond(ids, keys.get(b'q'), result);
    }

    /// Places an image: the one just transmitted, or a stored one.
    fn kitty_display(&mut self, keys: &Keys, image: Option<(u32, Image)>) -> (Ids, Result<(), &'static str>) {
        let screen = self.screen_index();
        let mut ids = Ids::of(keys);
        let found = image.or_else(|| {
            let id = if ids.image > 0 { ids.image } else { self.graphics.kitty.by_number(screen, ids.number)? };
            self.graphics.kitty.images[screen].get(&id).map(|stored| (id, stored.image.clone()))
        });
        let Some((id, mut image)) = found else {
            return (ids, Err("ENOENT:No such image"));
        };
        ids.image = id;
        let [x, y, width, height] = b"xywh".map(|key| keys.id(key));
        if x > 0 || y > 0 || width > 0 || height > 0 {
            if x >= image.width() || y >= image.height() {
                return (ids, Ok(()));
            }
            let width = if width > 0 { width } else { image.width() }.min(image.width() - x);
            let height = if height > 0 { height } else { image.height() }.min(image.height() - y);
            image = image.crop(x, y, width, height);
        }
        let mut placement = Placement::new(Source::Kitty, image);
        placement.id = id;
        placement.placement_id = (ids.placement > 0).then_some(ids.placement);
        placement.z = keys.get(b'z') as i32;
        placement.opacity = keys.get(b'A').min(255) as u8;
        placement.offset = (keys.id(b'X'), keys.id(b'Y'));
        placement.cells = (keys.id(b'c'), keys.id(b'r'));
        let motion = if keys.get(b'C') == 0 { Motion::After } else { Motion::None };
        if self.place(placement, None, motion, false) {
            self.enforce_quota();
        }
        (ids, Ok(()))
    }

    fn kitty_delete(&mut self, keys: &Keys) {
        let screen = self.screen_index();
        let free = keys.byte(b'd').is_ascii_uppercase();
        let mut id = keys.id(b'i');
        if id == 0 && keys.id(b'I') > 0 {
            id = self.graphics.kitty.by_number(screen, keys.id(b'I')).unwrap_or(0);
        }
        let placement = Some(keys.id(b'p')).filter(|&p| p > 0);
        let top = self.screen().top() as i64;
        let column = |key| usize::try_from(keys.get(key) - 1).unwrap_or(usize::MAX);
        let row = |key| top + keys.get(key) - 1;
        let cursor = &self.screen().cursor;
        let selector = match keys.byte(b'd').to_ascii_lowercase() {
            b'a' => Selector::Visible(top),
            b'i' | b'n' if id > 0 => Selector::Image { id, placement },
            b'c' => Selector::Cell {
                column: cursor.x + usize::from(cursor.pending_wrap),
                row: top + cursor.y as i64,
                z: None,
            },
            b'p' => Selector::Cell { column: column(b'x'), row: row(b'y'), z: None },
            b'q' => Selector::Cell { column: column(b'x'), row: row(b'y'), z: Some(keys.get(b'z') as i32) },
            b'x' => Selector::Column(column(b'x')),
            b'y' => Selector::Row(row(b'y')),
            b'z' => Selector::Z(keys.get(b'z') as i32),
            _ => return,
        };
        let store = &self.graphics.kitty.images[screen];
        let mut affected: Vec<u32> = self
            .screen()
            .placements
            .all()
            .iter()
            .filter(|p| p.source == Source::Kitty && (free || store.get(&p.id).is_some_and(|s| s.implicit)))
            .map(|p| p.id)
            .collect();
        if free && matches!(selector, Selector::Image { placement: None, .. }) {
            affected.push(id);
        }
        let placements = &mut self.screen_mut().placements;
        placements.remove(selector);
        affected.retain(|&id| !placements.contains(Source::Kitty, id));
        for id in affected {
            self.graphics.kitty.free(screen, id);
        }
    }
}

/// Checks the transmission medium, format and compression.
fn check(keys: &Keys) -> Result<(), &'static str> {
    if !matches!(keys.byte(b't'), b'd' | b'f') {
        return Err("ENOTSUPPORTED:Unsupported transmission medium");
    }
    if !matches!(keys.get(b'f'), 24 | 32 | 100) {
        return Err("EINVAL:Unsupported image format");
    }
    if !matches!(keys.byte(b'o'), 0 | b'z') {
        return Err("EINVAL:Unsupported compression");
    }
    Ok(())
}

fn decode_payload(payload: &str, held: usize) -> Option<Vec<u8>> {
    base64_decode(payload.as_bytes()).filter(|data| held + data.len() <= MAX_DATA)
}

/// Turns transmitted data into an image.
fn load(keys: &Keys, data: Vec<u8>) -> Result<Image, &'static str> {
    let data = if keys.byte(b't') == b'f' { read_file(keys, &data)? } else { data };
    let format = keys.get(b'f');
    let (width, height) = (keys.get(b's'), keys.get(b'v'));
    let pixels = if format == 100 {
        0
    } else {
        if width < 1 || height < 1 || !fits(width as u32, height as u32) {
            return Err("EINVAL:Invalid image dimensions");
        }
        (format / 8 * width * height) as usize
    };
    let data = if keys.byte(b'o') == b'z' {
        miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&data, MAX_DATA)
            .ok()
            .filter(|out| !out.is_empty())
            .ok_or("EINVAL:Invalid compressed image")?
    } else {
        data
    };
    if format == 100 {
        let (width, height) = image::png_size(&data).ok_or("EINVAL:Invalid PNG dimensions")?;
        if !fits(width, height) {
            return Err("EINVAL:Invalid PNG dimensions");
        }
        return image::decode_png(&data).ok_or("EINVAL:Cannot decode image");
    }
    if data.len() < pixels {
        return Err("EINVAL:Not enough image data");
    }
    let rgba = if format == 24 {
        data[..pixels].as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [r, g, b, 0xff]).collect()
    } else {
        let mut data = data;
        data.truncate(pixels);
        data
    };
    Ok(Image::new(width as u32, height as u32, rgba))
}

/// Reads a `t=f` transmission: a regular file outside the kernel's
/// pseudo-filesystems, or the part of it `O=` and `S=` select.
fn read_file(keys: &Keys, path: &[u8]) -> Result<Vec<u8>, &'static str> {
    const INVALID: &str = "EBADF:Invalid image file";
    if path.contains(&0) {
        return Err(INVALID);
    }
    let path = String::from_utf8_lossy(path);
    let canonical = std::fs::canonicalize(&*path).map_err(|_| INVALID)?;
    if ["/proc/", "/sys/", "/dev/"].iter().any(|prefix| canonical.starts_with(prefix)) {
        return Err(INVALID);
    }
    let unreadable = "EBADF:Image file is not readable";
    if !std::fs::metadata(&canonical).map_err(|_| unreadable)?.is_file() {
        return Err(unreadable);
    }
    let mut file = File::open(&canonical).map_err(|_| unreadable)?;
    let length = file.metadata().map_err(|_| unreadable)?.len() as i64;
    let offset = keys.get(b'O');
    let available = length - offset;
    let size = if keys.has(b'S') && keys.get(b'S') > 0 { keys.get(b'S') } else { available };
    if size < 1 || size > MAX_DATA as i64 || size > available {
        return Err("EINVAL:Invalid image file size");
    }
    file.seek(SeekFrom::Start(offset as u64)).map_err(|_| "EINVAL:Invalid image file size")?;
    let mut data = Vec::with_capacity(size as usize);
    file.take(size as u64).read_to_end(&mut data).map_err(|_| "EIO:Incomplete image file")?;
    if data.len() != size as usize {
        return Err("EIO:Incomplete image file");
    }
    Ok(data)
}
