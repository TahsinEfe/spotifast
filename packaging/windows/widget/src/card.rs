//! What the widget shows: the song Spotifast reports, as an Adaptive Card.

use base64::Engine;
use image::{Rgba, RgbaImage};
use serde_json::{Value, json};
use sha1::{Digest, Sha1};
use std::path::{Path, PathBuf};

type Rgb = [u8; 3];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Playing {
    NotRunning,
    Nothing,
    Song(Song),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Song {
    pub playing: bool,
    pub title: String,
    pub artist: String,
    pub art_url: String,
    pub saved: Option<bool>,
    pub volume: u8,
    pub shuffle: bool,
    pub repeat: Repeat,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Repeat {
    Off,
    All,
    One,
}

/// The widgets to choose from, by their ids in AppxManifest.xml.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    NowPlaying,
    AlbumCover,
    Controls,
    Devices,
}

impl Kind {
    pub fn from_id(id: &str) -> Self {
        match id {
            "AlbumCover" => Self::AlbumCover,
            "Controls" => Self::Controls,
            "Devices" => Self::Devices,
            _ => Self::NowPlaying,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Device {
    pub id: String,
    pub name: String,
    pub active: bool,
}

/// Reads the `devices` reply.
pub fn devices_from_reply(reply: &str) -> Vec<Device> {
    let list: Vec<Value> = reply
        .strip_prefix("devices ")
        .and_then(|json| serde_json::from_str(json).ok())
        .unwrap_or_default();
    list.iter()
        .filter_map(|device| {
            Some(Device {
                id: device["id"].as_str()?.to_owned(),
                name: device["name"].as_str()?.to_owned(),
                active: device["active"].as_bool().unwrap_or(false),
            })
        })
        .collect()
}

/// The request a press sends, or none for one no widget here makes.
pub fn request(verb: &str, data: &str) -> Option<String> {
    const PLAIN: [&str; 10] = [
        "previous",
        "playpause",
        "next",
        "save-toggle",
        "show",
        "shuffle",
        "repeat",
        "mute",
        "volume-by -10",
        "volume-by 10",
    ];
    if PLAIN.contains(&verb) {
        return Some(verb.to_owned());
    }
    let data: Value = serde_json::from_str(data).ok()?;
    let id = data["id"].as_str()?;
    let shaped = !id.is_empty()
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
    (verb == "transfer" && shaped).then(|| format!("transfer {id}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Small,
    Medium,
    Large,
}

impl Playing {
    /// Reads the `nowplaying` reply. The position is left out, so a playing
    /// song compares equal to itself a second later.
    pub fn from_reply(reply: &str) -> Self {
        let fields: Vec<&str> = reply
            .strip_prefix("now ")
            .unwrap_or_default()
            .split('\t')
            .collect();
        let field = |at: usize| fields.get(at).copied().unwrap_or_default().to_owned();
        match fields[0] {
            state @ ("playing" | "paused") => Self::Song(Song {
                playing: state == "playing",
                title: field(1),
                artist: field(2),
                art_url: field(9),
                saved: match field(10).as_str() {
                    "yes" => Some(true),
                    "no" => Some(false),
                    _ => None,
                },
                volume: field(6).parse().unwrap_or(0),
                shuffle: field(7) == "on",
                repeat: match field(8).as_str() {
                    "context" => Repeat::All,
                    "track" => Repeat::One,
                    _ => Repeat::Off,
                },
            }),
            _ => Self::Nothing,
        }
    }
}

/// Where Spotifast keeps the cover it downloaded from `url`.
pub fn cached_cover(cache: &Path, url: &str) -> PathBuf {
    let name: String = Sha1::digest(url.as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    cache.join("art").join(name)
}

/// The cover's most common vivid colour, weighed as Spotifast weighs it.
pub fn accent(cover: &[u8]) -> Option<Rgb> {
    let small = image::load_from_memory(cover)
        .ok()?
        .thumbnail(48, 48)
        .to_rgb8();
    let mut buckets = std::collections::BTreeMap::<Rgb, (u64, [u64; 3])>::new();
    for pixel in small.pixels() {
        let (max, min) = (
            f32::from(*pixel.0.iter().max()?),
            f32::from(*pixel.0.iter().min()?),
        );
        let saturation = if max == 0.0 { 0.0 } else { (max - min) / max };
        let lightness = (max + min) / 510.0;
        let weight = (1.0 + saturation * 6.0) * (1.0 - (lightness - 0.5).abs() * 1.4).max(0.05);
        let weight = (weight * 100.0) as u64;
        let bucket = buckets.entry(pixel.0.map(|c| c >> 4)).or_default();
        bucket.0 += weight;
        for (sum, channel) in bucket.1.iter_mut().zip(pixel.0) {
            *sum += u64::from(channel) * weight;
        }
    }
    let (weight, sums) = buckets.into_values().max_by_key(|(weight, _)| *weight)?;
    (weight > 0).then(|| sums.map(|sum| (sum / weight) as u8))
}

/// The song's colour blended into Spotifast's window colour, most at the top.
fn gradient(accent: Option<Rgb>, dark: bool) -> [Rgb; 2] {
    let window: Rgb = if dark {
        [0x0f, 0x11, 0x14]
    } else {
        [0xf8, 0xf9, 0xfb]
    };
    let Some(accent) = accent else {
        return [window; 2];
    };
    let channels = accent.map(f32::from);
    let max = channels.iter().copied().fold(0.0, f32::max);
    let min = channels.iter().copied().fold(255.0, f32::min);
    let target = if dark { 0.30 } else { 0.72 };
    let scale = target / ((max + min) / 510.0).max(0.01);
    let tint = channels.map(|c| (c * scale).min(255.0));
    [0.55, 0.2].map(|amount| {
        std::array::from_fn(|i| {
            (f32::from(window[i]) * (1.0 - amount) + tint[i] * amount).round() as u8
        })
    })
}

fn data_uri(image: &RgbaImage) -> String {
    let mut png = std::io::Cursor::new(Vec::new());
    image
        .write_to(&mut png, image::ImageFormat::Png)
        .expect("a PNG is written to memory");
    let encoded = base64::engine::general_purpose::STANDARD.encode(png.into_inner());
    format!("data:image/png;base64,{encoded}")
}

fn background([top, bottom]: [Rgb; 2]) -> RgbaImage {
    const SIDE: u32 = 128;
    RgbaImage::from_fn(SIDE, SIDE, |_, y| {
        let along = y as f32 / (SIDE - 1) as f32;
        let [r, g, b] = std::array::from_fn(|i| {
            (f32::from(top[i]) * (1.0 - along) + f32::from(bottom[i]) * along).round() as u8
        });
        Rgba([r, g, b, 255])
    })
}

/// Darkens a cover towards the bottom, so white text reads on any of them.
fn shade() -> RgbaImage {
    RgbaImage::from_fn(64, 64, |_, y| Rgba([0, 0, 0, (y * 210 / 63) as u8]))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Icon {
    Previous,
    Play,
    Pause,
    Next,
    Heart,
    HeartFilled,
    Shuffle,
    Repeat,
    RepeatOne,
    Minus,
    Plus,
}

impl Icon {
    /// Whether the icon covers this point of a square from -1 to 1.
    fn covers(self, x: f32, y: f32) -> bool {
        let right = |x: f32| (-0.6..=0.6).contains(&x) && y.abs() <= 0.7 * (0.6 - x) / 1.2;
        let skip = |x: f32| right(x + 0.1) || ((0.5..=0.68).contains(&x) && y.abs() <= 0.7);
        let heart = |scale: f32| {
            let (x, y) = (x * 1.35 / scale, (0.12 - y) * 1.35 / scale);
            let ring = x * x + y * y - 1.0;
            ring * ring * ring - x * x * y * y * y <= 0.0
        };
        let line = |a: [f32; 2], b: [f32; 2]| {
            let along = [b[0] - a[0], b[1] - a[1]];
            let length = along[0] * along[0] + along[1] * along[1];
            let t = (((x - a[0]) * along[0] + (y - a[1]) * along[1]) / length).clamp(0.0, 1.0);
            let off = [x - a[0] - along[0] * t, y - a[1] - along[1] * t];
            off[0] * off[0] + off[1] * off[1] <= 0.075 * 0.075
        };
        let tip = |at: [f32; 2], way: f32| {
            let along = (at[0] - x) * way;
            (0.0..=0.36).contains(&along) && (y - at[1]).abs() <= along * 0.72
        };
        let turn = || {
            line([-0.7, 0.0], [-0.7, -0.45])
                || line([-0.7, -0.45], [0.5, -0.45])
                || tip([0.82, -0.45], 1.0)
                || line([0.7, 0.0], [0.7, 0.45])
                || line([0.7, 0.45], [-0.5, 0.45])
                || tip([-0.82, 0.45], -1.0)
        };
        match self {
            Self::Play => right(x - 0.08),
            Self::Pause => (0.15..=0.5).contains(&x.abs()) && y.abs() <= 0.7,
            Self::Next => skip(x),
            Self::Previous => skip(-x),
            Self::HeartFilled => heart(1.0),
            Self::Heart => heart(1.0) && !heart(0.76),
            Self::Shuffle => [-1.0, 1.0].into_iter().any(|side| {
                line([-0.75, 0.42 * side], [-0.4, 0.42 * side])
                    || line([-0.4, 0.42 * side], [0.2, -0.42 * side])
                    || line([0.2, -0.42 * side], [0.5, -0.42 * side])
                    || tip([0.82, -0.42 * side], 1.0)
            }),
            Self::Repeat => turn(),
            Self::RepeatOne => {
                turn() || line([0.03, -0.2], [0.03, 0.2]) || line([-0.1, -0.1], [0.03, -0.2])
            }
            Self::Minus => line([-0.55, 0.0], [0.55, 0.0]),
            Self::Plus => line([-0.55, 0.0], [0.55, 0.0]) || line([0.0, -0.55], [0.0, 0.55]),
        }
    }

    fn draw(self, [r, g, b]: Rgb) -> RgbaImage {
        const SIDE: u32 = 64;
        const SAMPLES: u32 = 4;
        RgbaImage::from_fn(SIDE, SIDE, |px, py| {
            let at = |p: u32, s: u32| {
                (p as f32 + (s as f32 + 0.5) / SAMPLES as f32) / SIDE as f32 * 2.0 - 1.0
            };
            let covered = (0..SAMPLES * SAMPLES)
                .filter(|s| self.covers(at(px, s % SAMPLES), at(py, s / SAMPLES)))
                .count() as u32;
            Rgba([r, g, b, (covered * 255 / (SAMPLES * SAMPLES)) as u8])
        })
    }
}

/// The card's changing parts. Text from Spotify goes here and never into the
/// template, where `${` would be read as an expression.
pub fn data(playing: &Playing, devices: &[Device], accent: Option<Rgb>) -> Value {
    let theme = |dark: bool| {
        let ink = if dark {
            [0xf2, 0xf4, 0xf6]
        } else {
            [0x14, 0x17, 0x1a]
        };
        let green = if dark {
            [0x1e, 0xd7, 0x60]
        } else {
            [0x13, 0x8a, 0x3e]
        };
        let mut theme = json!({ "background": data_uri(&background(gradient(accent, dark))) });
        if let Playing::Song(song) = playing {
            let toggle = if song.playing {
                Icon::Pause
            } else {
                Icon::Play
            };
            theme["previous"] = data_uri(&Icon::Previous.draw(ink)).into();
            theme["toggle"] = data_uri(&toggle.draw(ink)).into();
            theme["next"] = data_uri(&Icon::Next.draw(ink)).into();
            theme["like"] = match song.saved {
                Some(true) => data_uri(&Icon::HeartFilled.draw(green)),
                _ => data_uri(&Icon::Heart.draw(ink)),
            }
            .into();
            let state = |icon: Icon, on: bool| data_uri(&icon.draw(if on { green } else { ink }));
            theme["shuffle"] = state(Icon::Shuffle, song.shuffle).into();
            theme["repeat"] = match song.repeat {
                Repeat::One => state(Icon::RepeatOne, true),
                repeat => state(Icon::Repeat, repeat == Repeat::All),
            }
            .into();
            theme["quieter"] = data_uri(&Icon::Minus.draw(ink)).into();
            theme["louder"] = data_uri(&Icon::Plus.draw(ink)).into();
        }
        theme
    };
    let mut data = json!({ "dark": theme(true), "light": theme(false) });
    if let Playing::Song(song) = playing {
        data["title"] = song.title.as_str().into();
        data["artist"] = song.artist.as_str().into();
        data["cover"] = song.art_url.as_str().into();
        data["volume"] = format!("{}%", song.volume).into();
        data["shade"] = data_uri(&shade()).into();
    }
    data["devices"] = devices
        .iter()
        .map(|device| json!({ "id": device.id, "name": device.name }))
        .collect();
    data
}

fn themed(name: &str) -> String {
    format!("${{if($host.hostTheme == 'light', light.{name}, dark.{name})}}")
}

fn button(icon: &str, label: &str, verb: &str, width: u32) -> Value {
    json!({
        "type": "Column",
        "width": "auto",
        "verticalContentAlignment": "Center",
        "items": [{
            "type": "Image",
            "url": themed(icon),
            "altText": label,
            "width": format!("{width}px"),
            "selectAction": { "type": "Action.Execute", "verb": verb, "title": label, "tooltip": label },
        }],
    })
}

fn row(buttons: Vec<Value>) -> Value {
    json!({
        "type": "ColumnSet", "horizontalAlignment": "Center", "spacing": "Medium", "columns": buttons,
    })
}

fn controls_body(song: &Song, size: Size) -> Vec<Value> {
    let toggle = if song.playing { "Pause" } else { "Play" };
    let main = row(vec![
        button("previous", "Previous", "previous", 36),
        button("toggle", toggle, "playpause", 52),
        button("next", "Next", "next", 36),
    ]);
    if size == Size::Small {
        return vec![main];
    }
    let mut modes = vec![
        button(
            "shuffle",
            if song.shuffle {
                "Turn shuffle off"
            } else {
                "Turn shuffle on"
            },
            "shuffle",
            28,
        ),
        button("repeat", "Change repeat", "repeat", 28),
    ];
    if let Some(saved) = song.saved {
        let label = if saved {
            "Remove from Liked Songs"
        } else {
            "Add to Liked Songs"
        };
        modes.insert(1, button("like", label, "save-toggle", 28));
    }
    let volume = row(vec![
        button("quieter", "Quieter", "volume-by -10", 28),
        json!({
            "type": "Column",
            "width": "60px",
            "verticalContentAlignment": "Center",
            "selectAction": { "type": "Action.Execute", "verb": "mute", "title": "Mute or unmute" },
            "items": [{ "type": "TextBlock", "text": "${volume}", "horizontalAlignment": "Center" }],
        }),
        button("louder", "Louder", "volume-by 10", 28),
    ]);
    vec![
        json!({
            "type": "TextBlock", "text": "${title}", "weight": "Bolder", "maxLines": 1, "horizontalAlignment": "Center",
        }),
        main,
        row(modes),
        volume,
    ]
}

fn device_rows(devices: &[Device], size: Size) -> Vec<Value> {
    if devices.is_empty() {
        return vec![json!({ "type": "TextBlock", "text": "Looking for devices", "wrap": true })];
    }
    let fits = match size {
        Size::Small => 2,
        Size::Medium => 5,
        Size::Large => 9,
    };
    devices
        .iter()
        .take(fits)
        .enumerate()
        .map(|(at, device)| {
            let mut items = vec![json!({
                "type": "TextBlock",
                "text": format!("${{devices[{at}].name}}"),
                "weight": if device.active { "Bolder" } else { "Default" },
                "maxLines": 1,
            })];
            if device.active && size != Size::Small {
                items.push(json!({
                    "type": "TextBlock", "text": "Playing here", "color": "Good", "size": "Small", "spacing": "None",
                }));
            }
            let mut row = json!({ "type": "Container", "spacing": "Small", "items": items });
            if !device.active {
                row["selectAction"] = json!({
                    "type": "Action.Execute",
                    "verb": "transfer",
                    "title": "Play here",
                    "data": { "id": format!("${{devices[{at}].id}}") },
                });
            }
            row
        })
        .collect()
}

pub fn template(kind: Kind, playing: &Playing, devices: &[Device], size: Size) -> Value {
    let text = |text: &str, bold: bool, align: &str| {
        json!({
            "type": "TextBlock",
            "text": text,
            "weight": if bold { "Bolder" } else { "Default" },
            "isSubtle": !bold,
            "spacing": "None",
            "maxLines": 1,
            "horizontalAlignment": align,
        })
    };
    let mut background = json!({ "url": themed("background"), "fillMode": "Cover" });
    let mut align = "Center";
    let body = match playing {
        Playing::Nothing | Playing::Song(_) if kind == Kind::Devices => {
            align = "Top";
            device_rows(devices, size)
        }
        Playing::NotRunning | Playing::Nothing => {
            let line = if *playing == Playing::Nothing {
                "Nothing is playing"
            } else {
                "Open Spotifast to see your song here"
            };
            vec![json!({
                "type": "TextBlock", "text": line, "wrap": true, "horizontalAlignment": "Center",
            })]
        }
        Playing::Song(song) if kind == Kind::AlbumCover => {
            if song.art_url.starts_with("https://") {
                background["url"] = "${cover}".into();
            }
            align = "Bottom";
            let line = |text: &str, bold: bool| {
                json!({
                    "type": "TextBlock",
                    "text": text,
                    "weight": if bold { "Bolder" } else { "Default" },
                    "size": if bold { "Medium" } else { "Default" },
                    "color": "Light",
                    "spacing": "None",
                    "maxLines": 1,
                })
            };
            vec![json!({
                "type": "Container",
                "bleed": true,
                "backgroundImage": { "url": "${shade}", "fillMode": "Cover" },
                "selectAction": { "type": "Action.Execute", "verb": "show", "title": "Open Spotifast" },
                "items": [line("${title}", true), line("${artist}", false)],
            })]
        }
        Playing::Song(song) if kind == Kind::Controls => controls_body(song, size),
        Playing::Song(song) => {
            let cover = |width: u32| {
                json!({
                    "type": "Image",
                    "url": "${cover}",
                    "altText": "Open Spotifast",
                    "width": format!("{width}px"),
                    "height": format!("{width}px"),
                    "horizontalAlignment": "Center",
                    "selectAction": { "type": "Action.Execute", "verb": "show", "title": "Open Spotifast" },
                })
            };
            let has_cover = song.art_url.starts_with("https://");
            let toggle = if song.playing { "Pause" } else { "Play" };
            let mut buttons = vec![
                button("previous", "Previous", "previous", 24),
                button("toggle", toggle, "playpause", 32),
                button("next", "Next", "next", 24),
            ];
            if size != Size::Small
                && let Some(saved) = song.saved
            {
                let label = if saved {
                    "Remove from Liked Songs"
                } else {
                    "Add to Liked Songs"
                };
                buttons.push(button("like", label, "save-toggle", 24));
            }
            let controls = json!({
                "type": "ColumnSet", "horizontalAlignment": "Center", "spacing": "Medium", "columns": buttons,
            });
            if size == Size::Small {
                let mut columns = Vec::new();
                if has_cover {
                    columns
                        .push(json!({ "type": "Column", "width": "auto", "items": [cover(44)] }));
                }
                columns.push(json!({
                    "type": "Column",
                    "width": "stretch",
                    "verticalContentAlignment": "Center",
                    "items": [text("${title}", true, "Left"), text("${artist}", false, "Left")],
                }));
                vec![json!({ "type": "ColumnSet", "columns": columns }), controls]
            } else {
                let width = if size == Size::Large { 232 } else { 116 };
                let mut body = Vec::new();
                if has_cover {
                    body.push(cover(width));
                }
                let mut title = text("${title}", true, "Center");
                title["spacing"] = "Medium".into();
                body.extend([title, text("${artist}", false, "Center"), controls]);
                body
            }
        }
    };
    json!({
        "type": "AdaptiveCard",
        "$schema": "http://adaptivecards.io/schemas/adaptive-card.json",
        "version": "1.5",
        "backgroundImage": background,
        "verticalContentAlignment": align,
        "body": body,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const REPLY: &str = "now playing\tA \"quoted\" ${title}\tArtist\tAlbum\t1000\t200000\t50\toff\toff\thttps://i.scdn.co/image/ab\tyes\tPC";

    fn song() -> Playing {
        Playing::from_reply(REPLY)
    }

    #[test]
    fn the_reply_becomes_a_song_and_its_position_does_not_change_it() {
        let Playing::Song(read) = song() else {
            panic!()
        };
        assert_eq!((read.playing, read.saved), (true, Some(true)));
        assert_eq!(read.art_url, "https://i.scdn.co/image/ab");
        assert_eq!(
            song(),
            Playing::from_reply(&REPLY.replace("\t1000\t", "\t2000\t"))
        );
        assert_ne!(
            song(),
            Playing::from_reply(&REPLY.replace("now playing", "now paused"))
        );
        assert_eq!(Playing::from_reply("now stopped"), Playing::Nothing);
        assert_eq!(Playing::from_reply("nonsense"), Playing::Nothing);
        // Spotifast before the cover, heart and device were reported.
        let Playing::Song(old) = Playing::from_reply("now paused\tT\tA\tB\t1\t2\t3\toff\toff")
        else {
            panic!()
        };
        assert_eq!((old.art_url.as_str(), old.saved), ("", None));
    }

    #[test]
    fn a_title_never_reaches_the_template() {
        for size in [Size::Small, Size::Medium, Size::Large] {
            let template = template(Kind::NowPlaying, &song(), &[], size).to_string();
            assert!(!template.contains("quoted"));
            assert!(template.contains("playpause") && template.contains("\"next\""));
            assert_eq!(template.contains("save-toggle"), size != Size::Small);
        }
        assert_eq!(data(&song(), &[], None)["title"], "A \"quoted\" ${title}");
    }

    fn devices() -> Vec<Device> {
        devices_from_reply(
            r#"devices [{"id":"a-1","name":"PC ${x}","kind":"Computer","active":true},{"id":"b","name":"Phone","kind":"Smartphone","active":false},{"name":"no id"}]"#,
        )
    }

    /// Every `${...}` in every card must name something in its data.
    #[test]
    fn every_value_a_template_names_is_in_the_data() {
        for playing in [song(), Playing::Nothing, Playing::NotRunning] {
            for kind in [
                Kind::NowPlaying,
                Kind::AlbumCover,
                Kind::Controls,
                Kind::Devices,
            ] {
                for size in [Size::Small, Size::Medium, Size::Large] {
                    let data = data(&playing, &devices(), Some([200, 30, 30]));
                    let template = template(kind, &playing, &devices(), size).to_string();
                    for named in template
                        .split("${")
                        .skip(1)
                        .map(|t| t.split('}').next().unwrap())
                    {
                        let found = if let Some((_, name)) = named.split_once("dark.") {
                            let name = name.trim_end_matches(')');
                            data["dark"][name].is_string() && data["light"][name].is_string()
                        } else if let Some(rest) = named.strip_prefix("devices[") {
                            let (at, name) = rest.split_once("].").unwrap();
                            data["devices"][at.parse::<usize>().unwrap()][name].is_string()
                        } else {
                            data[named].is_string()
                        };
                        assert!(found, "{kind:?} {size:?}: {named}");
                    }
                }
            }
        }
    }

    #[test]
    fn devices_and_presses_only_send_what_spotifast_takes() {
        let devices = devices();
        assert_eq!(devices.len(), 2);
        assert!(devices[0].active && !devices[1].active);
        assert!(devices_from_reply("devices nonsense").is_empty());
        assert_eq!(request("next", "").as_deref(), Some("next"));
        assert_eq!(
            request("transfer", r#"{"id":"a-1"}"#).as_deref(),
            Some("transfer a-1")
        );
        assert_eq!(request("transfer", "{\"id\":\"a\\nquit\"}"), None);
        assert_eq!(request("reload-themes", r#"{"id":"a"}"#), None);
    }

    #[test]
    fn the_background_carries_the_covers_colour_most_at_the_top() {
        let mut cover = std::io::Cursor::new(Vec::new());
        RgbaImage::from_fn(60, 60, |x, _| {
            if x < 25 {
                Rgba([200, 30, 30, 255])
            } else {
                Rgba([0, 0, 0, 255])
            }
        })
        .write_to(&mut cover, image::ImageFormat::Png)
        .unwrap();
        let red = accent(&cover.into_inner()).unwrap();
        assert!(red[0] > 150 && red[1] < 60, "{red:?}");
        let [top, bottom] = gradient(Some(red), true);
        assert!(top[0] > bottom[0] && bottom[0] > 0x0f);
        assert_eq!(gradient(None, true), [[0x0f, 0x11, 0x14]; 2]);
        assert_eq!(accent(b"not a picture"), None);
    }

    /// `PREVIEW=folder cargo test sheet` writes the drawn parts to look at.
    #[test]
    fn sheet() {
        let Some(folder) = std::env::var_os("PREVIEW") else {
            return;
        };
        let mut sheet = background(gradient(Some([200, 30, 30]), true));
        sheet = image::imageops::resize(&sheet, 760, 90, image::imageops::FilterType::Triangle);
        let icons = [
            Icon::Previous,
            Icon::Play,
            Icon::Pause,
            Icon::Next,
            Icon::Heart,
            Icon::HeartFilled,
            Icon::Shuffle,
            Icon::Repeat,
            Icon::RepeatOne,
            Icon::Minus,
            Icon::Plus,
        ];
        for (i, icon) in icons.into_iter().enumerate() {
            image::imageops::overlay(
                &mut sheet,
                &icon.draw([0xf2, 0xf4, 0xf6]),
                10 + i as i64 * 68,
                13,
            );
        }
        sheet.save(Path::new(&folder).join("sheet.png")).unwrap();
    }
}
