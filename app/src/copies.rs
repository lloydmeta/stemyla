//! A copy: a stored song that the extension gave, with a key of the
//! extension.  Its stems can arrive after it opens.  This module has the
//! parts that need no browser: the key file, the check of a new copy, and
//! the fit of its peaks.  `store::copies` keeps the files.

use crate::extension::NewCopy;
use crate::store_meta::{Meta, fits_read_ahead, new_name, open_formats, planned_sources};

/// The first line of a key file.  Another layout uses another line.
const FIRST: &str = "stemyla-copy 1";
/// The last line of a key file, so a part of one is not read.
const LAST: &str = "end";

/// What the key file of a copy holds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Key {
    /// The key that the extension gave.
    pub key: String,
    /// The frames of the song, which each stem gets.
    pub frames: usize,
}

impl Key {
    pub fn to_text(&self) -> String {
        format!(
            "{FIRST}\nframes\t{}\nkey\t{}\n{LAST}\n",
            self.frames, self.key
        )
    }

    /// The key in the text of a key file.  `None` for each text that
    /// [`Self::to_text`] does not give: a session with a damaged key file
    /// is not a copy.
    pub fn parse(text: &str) -> Option<Self> {
        let mut lines = text.lines().skip(1);
        let frames = lines.next()?.strip_prefix("frames\t")?.parse().ok()?;
        let key = lines.next()?.strip_prefix("key\t")?.to_string();
        let read = Self { key, frames };
        (read.is_valid() && read.to_text() == text).then_some(read)
    }

    fn is_valid(&self) -> bool {
        self.frames > 0 && !self.key.is_empty() && !self.key.contains(char::is_control)
    }
}

/// The key and the `meta` of the session of `new`, or why there is none.
/// The stem `i` of `new` is the source `src/<i>.<extension>`.
pub fn planned(new: &NewCopy) -> Result<(Key, Meta), String> {
    let key = Key {
        key: new.key.clone(),
        frames: new.frames,
    };
    if !key.is_valid() {
        return Err("a copy needs a key of one line, and one frame or more".into());
    }
    let name = new_name(&new.title).ok_or("a copy needs a title")?;
    let mut files = Vec::with_capacity(new.stems.len());
    for (i, stem) in new.stems.iter().enumerate() {
        let (name, ext) = (&stem.name, &stem.extension);
        let file = format!("{name}.{ext}");
        let taken = new.stems[..i].iter().any(|other| other.name == *name);
        if taken || engine::song::stem_name(&file) != *name || !engine::song::is_stem(name) {
            return Err(format!("{name:?} is not the name of one stem"));
        }
        if !(1..=5).contains(&ext.len()) || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(format!("{ext:?} is not the extension of a file"));
        }
        if stem.peaks.is_empty() {
            return Err(format!("the stem {name} has no peaks"));
        }
        files.push((file, format!("{i}.{}", ext.to_ascii_lowercase())));
    }
    let meta = Meta {
        name,
        rate: engine::resample::SONG_RATE,
        files,
        ..Meta::default()
    };
    if !planned_sources(&meta)?.iter().any(|source| source.in_mix) {
        return Err("a copy needs a stem".into());
    }
    if !fits_read_ahead(&open_formats(&meta)) {
        return Err(format!("{} stems are too many", new.stems.len()));
    }
    Ok((key, meta))
}

/// `peaks` as `count` columns.  Each column holds the smallest and the
/// largest sample of each given column that it overlaps.  A value that is
/// not finite counts as silence.
pub fn fit_columns(peaks: &[(f32, f32)], count: usize) -> Vec<(f32, f32)> {
    let finite = |x: f32| if x.is_finite() { x } else { 0.0 };
    // `usize` has 32 bits in the browser.
    let (given, count) = (peaks.len() as u64, count as u64);
    (0..count)
        .map(|c| {
            let first = (c * given / count) as usize;
            let last = ((c + 1) * given).div_ceil(count) as usize;
            peaks[first..last]
                .iter()
                .map(|(low, high)| (finite(*low), finite(*high)))
                .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))
                .unwrap_or_default()
        })
        .collect()
}

/// A copy in browser storage, as the trim sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeptCopy {
    pub id: String,
    /// Its last use, in milliseconds since 1970.
    pub used: u64,
    pub bytes: u64,
    /// The trim cannot remove it.
    pub in_use: bool,
}

/// The copy of `copies` that the trim removes next, so that they fit in
/// `most` bytes: the one used least recently of those that are not in use.
/// `None` when they fit, or when each one is in use.
pub fn next_to_remove(copies: &[KeptCopy], most: u64) -> Option<usize> {
    let bytes = copies
        .iter()
        .fold(0, |sum: u64, c| sum.saturating_add(c.bytes));
    if bytes <= most {
        return None;
    }
    let unused = copies.iter().enumerate().filter(|(_, copy)| !copy.in_use);
    unused
        .min_by_key(|(_, copy)| (copy.used, &copy.id))
        .map(|(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::extension::CopyStem;

    fn key() -> Key {
        Key {
            key: "beachape/acme 1".into(),
            frames: 9_999_393,
        }
    }

    #[test]
    fn a_key_file_reads_back() {
        assert_eq!(
            key().to_text(),
            "stemyla-copy 1\nframes\t9999393\nkey\tbeachape/acme 1\nend\n"
        );
        assert_eq!(Key::parse(&key().to_text()), Some(key()));
    }

    /// Each part of a key file, and each file with one other byte, is no
    /// key.  A number in the key or the frames can still be another number.
    #[test]
    fn a_damaged_key_file_is_no_key() {
        let text = key().to_text();
        for end in 0..text.len() {
            assert_eq!(Key::parse(&text[..end]), None, "{end} bytes");
        }
        for at in 0..text.len() {
            let mut bytes = text.clone().into_bytes();
            bytes[at] = 0;
            let damaged = String::from_utf8(bytes).unwrap();
            assert_eq!(Key::parse(&damaged), None, "a 0 at byte {at}");
        }
        for other in [
            "".to_string(),
            "\n\n\n\n".into(),
            format!("{text}\n"),
            format!(" {text}"),
            text.replace("copy 1", "copy 2"),
            text.replace("\n", "\r\n"),
            text.replace("9999393", "0"),
            text.replace("9999393", "+9999393"),
            text.replace("9999393", "-1"),
            text.replace("beachape/acme 1", ""),
            text.replace("beachape/acme 1", "a\tb"),
            text.replace("frames", "key"),
        ] {
            assert_eq!(Key::parse(&other), None, "{other:?}");
        }
    }

    fn stem(name: &str) -> CopyStem {
        CopyStem {
            name: name.into(),
            extension: "flac".into(),
            peaks: vec![(-0.5, 0.5)],
        }
    }

    fn new(stems: Vec<CopyStem>) -> NewCopy {
        NewCopy {
            key: "acme".into(),
            title: "lloyd".into(),
            frames: 10,
            stems,
        }
    }

    #[test]
    fn a_new_copy_has_a_file_line_for_each_stem() {
        let mut stems = vec![stem("bass"), stem("drums")];
        stems[1].extension = "MP3".into();
        let (key, meta) = planned(&new(stems)).unwrap();
        assert_eq!((key.key.as_str(), key.frames), ("acme", 10));
        assert_eq!(
            meta.to_text(),
            "name\tlloyd\nrate\t44100\nfile\tbass.flac\t0.flac\nfile\tdrums.MP3\t1.mp3\n"
        );
    }

    #[test]
    fn a_copy_that_cannot_be_is_refused() {
        let bass = || vec![stem("bass")];
        let with = |change: &dyn Fn(&mut NewCopy)| {
            let mut copy = new(bass());
            change(&mut copy);
            planned(&copy).map(|_| ())
        };
        assert_eq!(with(&|_| ()), Ok(()));
        type Change<'a> = &'a dyn Fn(&mut NewCopy);
        let cases: [(&str, Change<'_>); 13] = [
            ("no key", &|c| c.key.clear()),
            ("a key of two lines", &|c| c.key = "a\nb".into()),
            ("no frame", &|c| c.frames = 0),
            ("no title", &|c| c.title = " ".into()),
            ("no stem", &|c| c.stems.clear()),
            ("a name twice", &|c| c.stems.push(stem("bass"))),
            ("a name that is not a stem", &|c| {
                c.stems[0].name = "mix".into()
            }),
            ("a name in capitals", &|c| c.stems[0].name = "Bass".into()),
            ("a path", &|c| c.stems[0].name = "../bass".into()),
            ("no extension", &|c| c.stems[0].extension.clear()),
            ("a path as the extension", &|c| {
                c.stems[0].extension = "a/b".into();
            }),
            ("no peaks", &|c| c.stems[0].peaks.clear()),
            ("too many stems", &|c| {
                c.stems = (0..500).map(|i| stem(&format!("s{i}"))).collect();
            }),
        ];
        for (case, change) in cases {
            assert!(with(change).is_err(), "{case}");
        }
    }

    /// The ids that the trim removes from `copies`, in order.
    fn removed(mut copies: Vec<KeptCopy>, most: u64) -> Vec<String> {
        let mut ids = Vec::new();
        while let Some(i) = next_to_remove(&copies, most) {
            ids.push(copies.remove(i).id);
        }
        ids
    }

    #[test]
    fn the_trim_removes_the_least_recently_used_until_the_rest_fit() {
        let copy = |id: &str, used, bytes, in_use| KeptCopy {
            id: id.into(),
            used,
            bytes,
            in_use,
        };
        let copies = || {
            vec![
                copy("1", 40, 100, false),
                copy("2", 10, 100, true),
                copy("3", 30, 100, false),
                copy("4", 20, 100, false),
            ]
        };
        let none: [&str; 0] = [];
        assert_eq!(removed(copies(), 400), none, "they fit exactly");
        assert_eq!(removed(copies(), 399), ["4"]);
        assert_eq!(removed(copies(), 300), ["4"]);
        assert_eq!(removed(copies(), 299), ["4", "3"]);
        assert_eq!(removed(copies(), 100), ["4", "3", "1"]);
        assert_eq!(removed(copies(), 0), ["4", "3", "1"], "one is in use");
        assert_eq!(removed(Vec::new(), 0), none);
        // One use at the same time: the older session goes first.
        let same = vec![copy("6", 5, 10, false), copy("5", 5, 10, false)];
        assert_eq!(removed(same, 10), ["5"]);
        let large = vec![copy("7", 1, u64::MAX, false), copy("8", 2, 1, false)];
        assert_eq!(removed(large, 1), ["7"]);
    }

    /// The number of columns depends on the exact frames.
    #[test]
    fn peaks_of_a_shorter_file_fit_the_columns_of_the_song() {
        let count = engine::overview::column_count;
        let (given, want) = (count(9_998_336), count(9_999_393));
        assert_eq!((given, want), (4_096, 4_095));
        let peaks: Vec<(f32, f32)> = (0..given).map(|c| (-(c as f32), c as f32 + 0.5)).collect();
        let fitted = fit_columns(&peaks, want);
        assert_eq!(fitted.len(), want);
        for (c, (low, high)) in fitted.iter().enumerate() {
            // The column overlaps two of the given ones.
            assert_eq!((*low, *high), (-(c as f32 + 1.0), c as f32 + 1.5));
        }
    }

    #[test]
    fn peaks_fit_more_columns_and_fewer() {
        let peaks = [(-0.1, 0.1), (-0.4, 0.2), (-0.3, 0.5)];
        assert_eq!(fit_columns(&peaks, 3), peaks);
        assert_eq!(fit_columns(&peaks, 1), [(-0.4, 0.5)]);
        assert_eq!(
            fit_columns(&peaks, 6),
            [peaks[0], peaks[0], peaks[1], peaks[1], peaks[2], peaks[2]]
        );
        let odd = [(f32::NAN, 0.1), (f32::NEG_INFINITY, f32::INFINITY)];
        assert_eq!(fit_columns(&odd, 1), [(0.0, 0.1)]);
    }
}
